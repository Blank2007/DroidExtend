//! Minimal read-only ZIP reader for the single `AndroidManifest.xml` entry.
//!
//! Only the subset needed to read the manifest is implemented, with hard limits
//! and explicit rejection of unsupported features (ZIP64, encryption, multi-disk
//! archives and compression methods other than stored/DEFLATE). Nothing is ever
//! written to disk: the archive is read into memory and the manifest returned
//! as a byte vector, so an APK on the phone or on disk is never modified.
//!
//! Historical note: the legacy Python implementation used `zipfile`, which
//! transparently reads ZIP64 archives. The stage 2 contract deliberately rejects
//! ZIP64 instead (APKs produced by the Android toolchain are regular ZIP files);
//! this is recorded as a documented observation in the stage 2 research.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::inflate::{inflate_raw, InflateError};

/// End of central directory signature (`PK\x05\x06`).
const EOCD_SIGNATURE: u32 = 0x0605_4b50;
/// ZIP64 end of central directory locator signature (`PK\x06\x07`).
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
/// Central directory file header signature (`PK\x01\x02`).
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
/// Local file header signature (`PK\x03\x04`).
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
/// Minimum size of an end-of-central-directory record (without comment).
const EOCD_MIN_LEN: usize = 22;
/// Maximum number of bytes scanned from the end of the file for the EOCD
/// record: the fixed record plus the largest possible 16-bit comment.
const EOCD_SEARCH_LIMIT: usize = EOCD_MIN_LEN + 65_535;
/// Size of a central directory file header before its variable fields.
const CENTRAL_HEADER_LEN: usize = 46;
/// Size of a local file header before its variable fields.
const LOCAL_HEADER_LEN: usize = 30;
/// Maximum number of central directory entries accepted.
const MAX_ENTRIES: u32 = 4096;
/// Maximum size of the whole central directory in bytes.
const MAX_CENTRAL_DIRECTORY_BYTES: usize = 8 * 1024 * 1024;
/// Maximum compressed size of the manifest entry.
const MAX_COMPRESSED_BYTES: usize = 4 * 1024 * 1024;
/// Maximum decompressed size of the manifest entry.
const MAX_UNCOMPRESSED_BYTES: usize = 8 * 1024 * 1024;
/// General purpose bit flag: traditional encryption.
const FLAG_ENCRYPTED: u16 = 0x0001;
/// General purpose bit flag: strong encryption.
const FLAG_STRONG_ENCRYPTION: u16 = 0x0040;
/// Name of the only entry this reader looks for (case-sensitive).
const MANIFEST_NAME: &[u8] = b"AndroidManifest.xml";

/// Failure modes of [`read_manifest`].
#[derive(Debug)]
pub(crate) enum ZipError {
    /// The file could not be opened, read or seeked.
    Io {
        /// What was being attempted when the I/O error happened.
        context: String,
        /// Underlying I/O error (for example `NotFound`).
        source: std::io::Error,
    },
    /// The archive is structurally invalid or failed an integrity check.
    Corrupt(String),
    /// A documented size or count limit was exceeded.
    TooLarge(String),
    /// A ZIP feature outside the supported subset was used.
    Unsupported(String),
}

impl std::fmt::Display for ZipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { context, source } => write!(f, "{context}: {source}"),
            Self::Corrupt(detail) => f.write_str(detail),
            Self::TooLarge(detail) => f.write_str(detail),
            Self::Unsupported(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for ZipError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Corrupt(_) | Self::TooLarge(_) | Self::Unsupported(_) => None,
        }
    }
}

/// Compression method of the manifest entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompressionMethod {
    /// Method 0: bytes stored verbatim.
    Stored,
    /// Method 8: raw DEFLATE stream.
    Deflate,
}

/// Relevant fields of the central directory entry for `AndroidManifest.xml`.
#[derive(Debug, Clone, Copy)]
struct CentralEntry {
    flags: u16,
    method: u16,
    crc: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    disk_start: u16,
    local_header_offset: u32,
}

/// CRC-32 (IEEE 802.3) lookup table, built at compile time.
const CRC32_TABLE: [u32; 256] = build_crc32_table();

const fn build_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0u32;
        while bit < 8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

/// Compute the IEEE CRC-32 of `data` with a precomputed lookup table.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let index = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[index];
    }
    !crc
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let bytes: [u8; 2] = data.get(offset..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let bytes: [u8; 4] = data.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn need_u16(data: &[u8], offset: usize, what: &'static str) -> Result<u16, ZipError> {
    read_u16(data, offset).ok_or_else(|| ZipError::Corrupt(format!("truncated {what}")))
}

fn need_u32(data: &[u8], offset: usize, what: &'static str) -> Result<u32, ZipError> {
    read_u32(data, offset).ok_or_else(|| ZipError::Corrupt(format!("truncated {what}")))
}

fn read_at(file: &mut File, offset: usize, len: usize, context: &str) -> Result<Vec<u8>, ZipError> {
    let position = u64::try_from(offset)
        .map_err(|_| ZipError::Corrupt("file offset does not fit in 64 bits".to_string()))?;
    file.seek(SeekFrom::Start(position))
        .map_err(|source| ZipError::Io {
            context: context.to_string(),
            source,
        })?;
    let mut buffer = vec![0u8; len];
    file.read_exact(&mut buffer)
        .map_err(|source| ZipError::Io {
            context: context.to_string(),
            source,
        })?;
    Ok(buffer)
}

fn corrupted(detail: impl Into<String>) -> ZipError {
    ZipError::Corrupt(detail.into())
}

fn corrupt_manifest(detail: impl Into<String>) -> ZipError {
    ZipError::Corrupt(format!("AndroidManifest.xml: {}", detail.into()))
}

/// Read and decompress `AndroidManifest.xml` from the ZIP archive at `path`.
///
/// The archive is only read; no temporary files are created. See the module
/// documentation for the accepted subset and safety limits.
pub(crate) fn read_manifest(path: &Path) -> Result<Vec<u8>, ZipError> {
    let mut file = File::open(path).map_err(|source| ZipError::Io {
        context: format!("open APK {}", path.display()),
        source,
    })?;
    let metadata = file.metadata().map_err(|source| ZipError::Io {
        context: format!("read APK metadata {}", path.display()),
        source,
    })?;
    if !metadata.is_file() {
        return Err(corrupted(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    let file_len = usize::try_from(metadata.len()).map_err(|_| {
        ZipError::TooLarge("APK file is larger than this platform can address".to_string())
    })?;

    // Locate the end-of-central-directory record in the tail of the file.
    if file_len < EOCD_MIN_LEN {
        return Err(corrupted(
            "end of central directory not found (file is too short)",
        ));
    }
    let tail_len = file_len.min(EOCD_SEARCH_LIMIT);
    let tail = read_at(
        &mut file,
        file_len - tail_len,
        tail_len,
        "read APK end of central directory",
    )?;
    let mut eocd = None;
    for index in (0..=tail_len - EOCD_MIN_LEN).rev() {
        if read_u32(&tail, index) != Some(EOCD_SIGNATURE) {
            continue;
        }
        let comment_len = read_u16(&tail, index + 20).unwrap_or(0) as usize;
        if index + EOCD_MIN_LEN + comment_len == tail_len {
            eocd = Some(index);
            break;
        }
    }
    let eocd_index = eocd.ok_or_else(|| corrupted("end of central directory not found"))?;
    let disk_number = need_u16(&tail, eocd_index + 4, "end of central directory")?;
    let central_disk = need_u16(&tail, eocd_index + 6, "end of central directory")?;
    let entries_on_disk = need_u16(&tail, eocd_index + 8, "end of central directory")?;
    let entries_total = need_u16(&tail, eocd_index + 10, "end of central directory")?;
    let central_size = need_u32(&tail, eocd_index + 12, "end of central directory")?;
    let central_offset = need_u32(&tail, eocd_index + 16, "end of central directory")?;
    let eocd_absolute = file_len - tail_len + eocd_index;

    // ZIP64 archives place a locator directly before the EOCD record.
    let has_zip64_locator = if eocd_absolute >= 20 {
        let locator = read_at(&mut file, eocd_absolute - 20, 4, "read ZIP64 locator")?;
        read_u32(&locator, 0) == Some(ZIP64_LOCATOR_SIGNATURE)
    } else {
        false
    };
    if has_zip64_locator
        || disk_number == u16::MAX
        || central_disk == u16::MAX
        || entries_on_disk == u16::MAX
        || entries_total == u16::MAX
        || central_size == u32::MAX
        || central_offset == u32::MAX
    {
        return Err(ZipError::Unsupported("APK zip64".to_string()));
    }
    if disk_number != 0 || central_disk != 0 || entries_on_disk != entries_total {
        return Err(ZipError::Unsupported("APK multi-disk zip".to_string()));
    }
    if entries_total == 0 {
        return Err(corrupted("ZIP archive contains no entries"));
    }
    if u32::from(entries_total) > MAX_ENTRIES {
        return Err(ZipError::TooLarge(format!(
            "ZIP has {entries_total} entries (limit {MAX_ENTRIES})"
        )));
    }
    let central_size = usize::try_from(central_size)
        .map_err(|_| ZipError::TooLarge("ZIP central directory is too large".to_string()))?;
    if central_size > MAX_CENTRAL_DIRECTORY_BYTES {
        return Err(ZipError::TooLarge(format!(
            "ZIP central directory is {central_size} bytes (limit {MAX_CENTRAL_DIRECTORY_BYTES})"
        )));
    }
    let central_offset = usize::try_from(central_offset)
        .map_err(|_| ZipError::TooLarge("ZIP central directory offset is too large".to_string()))?;
    let central_end = central_offset
        .checked_add(central_size)
        .ok_or_else(|| corrupted("central directory offset overflow"))?;
    if central_end > file_len {
        return Err(corrupted(format!(
            "central directory (offset {central_offset}, size {central_size}) extends past the end of the file"
        )));
    }
    let central = read_at(
        &mut file,
        central_offset,
        central_size,
        "read APK central directory",
    )?;

    // Walk every central directory entry; the last match for the manifest wins
    // (matching Python's zipfile.NameToInfo assignment order).
    let mut position = 0usize;
    let mut manifest_entry: Option<CentralEntry> = None;
    for entry_index in 0..usize::from(entries_total) {
        let header_end = position
            .checked_add(CENTRAL_HEADER_LEN)
            .ok_or_else(|| corrupted("central directory offset overflow"))?;
        if header_end > central.len() {
            return Err(corrupted(format!(
                "truncated central directory entry {entry_index}"
            )));
        }
        if read_u32(&central, position) != Some(CENTRAL_SIGNATURE) {
            return Err(corrupted(format!(
                "bad central directory signature in entry {entry_index}"
            )));
        }
        let flags = need_u16(&central, position + 8, "central directory entry")?;
        let method = need_u16(&central, position + 10, "central directory entry")?;
        let crc = need_u32(&central, position + 16, "central directory entry")?;
        let compressed_size = need_u32(&central, position + 20, "central directory entry")?;
        let uncompressed_size = need_u32(&central, position + 24, "central directory entry")?;
        let name_len = usize::from(need_u16(
            &central,
            position + 28,
            "central directory entry",
        )?);
        let extra_len = usize::from(need_u16(
            &central,
            position + 30,
            "central directory entry",
        )?);
        let comment_len = usize::from(need_u16(
            &central,
            position + 32,
            "central directory entry",
        )?);
        let disk_start = need_u16(&central, position + 34, "central directory entry")?;
        let local_header_offset = need_u32(&central, position + 42, "central directory entry")?;
        let name_start = header_end;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| corrupted("central directory entry length overflow"))?;
        let entry_end = name_end
            .checked_add(extra_len)
            .and_then(|value| value.checked_add(comment_len))
            .ok_or_else(|| corrupted("central directory entry length overflow"))?;
        if entry_end > central.len() {
            return Err(corrupted(format!(
                "truncated central directory entry {entry_index}"
            )));
        }
        if central.get(name_start..name_end) == Some(MANIFEST_NAME) {
            manifest_entry = Some(CentralEntry {
                flags,
                method,
                crc,
                compressed_size,
                uncompressed_size,
                disk_start,
                local_header_offset,
            });
        }
        position = entry_end;
    }
    let entry =
        manifest_entry.ok_or_else(|| corrupted("missing AndroidManifest.xml in ZIP archive"))?;

    if entry.flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION) != 0 {
        return Err(ZipError::Unsupported("APK encrypted entry".to_string()));
    }
    if entry.disk_start == u16::MAX
        || entry.compressed_size == u32::MAX
        || entry.uncompressed_size == u32::MAX
        || entry.local_header_offset == u32::MAX
    {
        return Err(ZipError::Unsupported("APK zip64".to_string()));
    }
    if entry.disk_start != 0 {
        return Err(ZipError::Unsupported("APK multi-disk zip".to_string()));
    }
    let method = match entry.method {
        0 => CompressionMethod::Stored,
        8 => CompressionMethod::Deflate,
        other => {
            return Err(ZipError::Unsupported(format!(
                "APK compression method {other}"
            )));
        }
    };
    let compressed_len = usize::try_from(entry.compressed_size)
        .map_err(|_| ZipError::TooLarge("compressed size does not fit in memory".to_string()))?;
    let uncompressed_len = usize::try_from(entry.uncompressed_size)
        .map_err(|_| ZipError::TooLarge("uncompressed size does not fit in memory".to_string()))?;
    if compressed_len > MAX_COMPRESSED_BYTES {
        return Err(ZipError::TooLarge(format!(
            "AndroidManifest.xml compressed size {compressed_len} bytes exceeds the {MAX_COMPRESSED_BYTES} byte limit"
        )));
    }
    if uncompressed_len > MAX_UNCOMPRESSED_BYTES {
        return Err(ZipError::TooLarge(format!(
            "AndroidManifest.xml uncompressed size {uncompressed_len} bytes exceeds the {MAX_UNCOMPRESSED_BYTES} byte limit"
        )));
    }

    // Validate the local header; sizes come from the central directory (which
    // also makes entries written with a data descriptor work without special
    // handling).
    let local_offset = usize::try_from(entry.local_header_offset)
        .map_err(|_| corrupted("local header offset does not fit in memory"))?;
    let local_header_end = local_offset
        .checked_add(LOCAL_HEADER_LEN)
        .ok_or_else(|| corrupted("local header offset overflow"))?;
    if local_header_end > file_len {
        return Err(corrupted("local file header is out of bounds"));
    }
    let local = read_at(
        &mut file,
        local_offset,
        LOCAL_HEADER_LEN,
        "read APK local file header",
    )?;
    if read_u32(&local, 0) != Some(LOCAL_SIGNATURE) {
        return Err(corrupted("bad local file header signature"));
    }
    let local_flags = need_u16(&local, 6, "local file header")?;
    let local_method = need_u16(&local, 8, "local file header")?;
    let local_name_len = usize::from(need_u16(&local, 26, "local file header")?);
    let local_extra_len = usize::from(need_u16(&local, 28, "local file header")?);
    if local_flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION) != 0 {
        return Err(ZipError::Unsupported("APK encrypted entry".to_string()));
    }
    if local_method != entry.method {
        return Err(corrupted(format!(
            "local header method {local_method} differs from central directory method {}",
            entry.method
        )));
    }
    let data_start = local_header_end
        .checked_add(local_name_len)
        .and_then(|value| value.checked_add(local_extra_len))
        .ok_or_else(|| corrupted("local file header offset overflow"))?;
    let data_end = data_start
        .checked_add(compressed_len)
        .ok_or_else(|| corrupted("compressed entry offset overflow"))?;
    if data_end > file_len {
        return Err(corrupted(format!(
            "AndroidManifest.xml data (offset {data_start}, {compressed_len} bytes) extends past the end of the file"
        )));
    }
    let compressed = read_at(
        &mut file,
        data_start,
        compressed_len,
        "read AndroidManifest.xml payload",
    )?;

    let data = match method {
        CompressionMethod::Stored => {
            if compressed_len != uncompressed_len {
                return Err(corrupt_manifest(format!(
                    "stored entry has compressed size {compressed_len} but uncompressed size {uncompressed_len}"
                )));
            }
            compressed
        }
        CompressionMethod::Deflate => {
            let inflated =
                inflate_raw(&compressed, MAX_UNCOMPRESSED_BYTES).map_err(|error| match error {
                    InflateError::TooLarge => ZipError::TooLarge(format!(
                        "AndroidManifest.xml expands past the {MAX_UNCOMPRESSED_BYTES} byte limit"
                    )),
                    InflateError::Invalid(detail) => corrupt_manifest(detail),
                })?;
            if inflated.len() != uncompressed_len {
                return Err(corrupt_manifest(format!(
                    "inflates to {} bytes but the central directory declares {uncompressed_len}",
                    inflated.len()
                )));
            }
            inflated
        }
    };
    let actual_crc = crc32(&data);
    if actual_crc != entry.crc {
        return Err(corrupt_manifest(format!(
            "CRC mismatch: central directory has {:08x}, data has {actual_crc:08x}",
            entry.crc
        )));
    }
    Ok(data)
}
