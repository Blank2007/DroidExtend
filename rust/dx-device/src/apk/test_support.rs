//! Test-only helpers: in-memory ZIP and binary Android XML builders, temporary
//! APK files/directories and adb test doubles.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use miniz_oxide::deflate::compress_to_vec;

use crate::adb::{Adb, AdbConfig};
use crate::transport::{FakeReply, FakeTransport};

/// Binary XML attribute type: string reference.
pub(crate) const TYPE_STRING: u8 = 0x03;
/// Binary XML attribute type: decimal integer.
pub(crate) const TYPE_INT_DEC: u8 = 0x10;
/// Binary XML attribute type: hexadecimal integer.
pub(crate) const TYPE_INT_HEX: u8 = 0x11;
/// Sentinel string index meaning "no string".
pub(crate) const NO_INDEX: u32 = 0xFFFF_FFFF;
/// Name of the manifest entry inside an APK.
pub(crate) const MANIFEST_NAME: &str = "AndroidManifest.xml";

/// Raw DEFLATE compression used by the ZIP builder.
pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    compress_to_vec(data, 6)
}

/// CRC32 helper shared with the implementation under test.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    super::zip::crc32(data)
}

fn write_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Build an adb facade backed by a scripted [`FakeTransport`] with a fake root.
pub(crate) fn test_adb(replies: Vec<FakeReply>, root: &Path) -> (Adb, FakeTransport) {
    let fake = FakeTransport::new(replies);
    let exe = PathBuf::from("C:/fake-tools/adb.exe");
    let config = AdbConfig::from_root(root).with_adb_path(exe.clone());
    let adb = Adb::with_transport(Arc::new(fake.clone()), exe, config);
    (adb, fake)
}

// ---------------------------------------------------------------------------
// In-memory ZIP builder
// ---------------------------------------------------------------------------

/// One entry written by [`ZipBuilder`].
#[derive(Debug, Clone)]
pub(crate) struct ZipEntry {
    pub(crate) name: Vec<u8>,
    pub(crate) payload: Vec<u8>,
    pub(crate) crc: u32,
    pub(crate) method: u16,
    pub(crate) flags: u16,
    pub(crate) compressed_size: u32,
    pub(crate) uncompressed_size: u32,
    pub(crate) central_method: Option<u16>,
    pub(crate) local_method: Option<u16>,
    pub(crate) local_flags: Option<u16>,
    pub(crate) local_name: Option<Vec<u8>>,
    pub(crate) local_crc: Option<u32>,
    pub(crate) local_compressed_size: Option<u32>,
    pub(crate) local_uncompressed_size: Option<u32>,
    pub(crate) local_offset: Option<u32>,
    pub(crate) disk_start: u16,
    pub(crate) extra: Vec<u8>,
    pub(crate) local_extra: Vec<u8>,
    pub(crate) data_descriptor: bool,
    pub(crate) bad_central_signature: bool,
}

impl ZipEntry {
    /// Stored (method 0) entry.
    pub(crate) fn stored(name: &str, data: &[u8]) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            payload: data.to_vec(),
            crc: crc32(data),
            method: 0,
            flags: 0,
            compressed_size: data.len() as u32,
            uncompressed_size: data.len() as u32,
            central_method: None,
            local_method: None,
            local_flags: None,
            local_name: None,
            local_crc: None,
            local_compressed_size: None,
            local_uncompressed_size: None,
            local_offset: None,
            disk_start: 0,
            extra: Vec::new(),
            local_extra: Vec::new(),
            data_descriptor: false,
            bad_central_signature: false,
        }
    }

    /// Deflated (method 8) entry.
    pub(crate) fn deflated(name: &str, data: &[u8]) -> Self {
        let payload = deflate(data);
        Self {
            name: name.as_bytes().to_vec(),
            payload,
            crc: crc32(data),
            method: 8,
            flags: 0,
            compressed_size: 0,
            uncompressed_size: data.len() as u32,
            central_method: None,
            local_method: None,
            local_flags: None,
            local_name: None,
            local_crc: None,
            local_compressed_size: None,
            local_uncompressed_size: None,
            local_offset: None,
            disk_start: 0,
            extra: Vec::new(),
            local_extra: Vec::new(),
            data_descriptor: false,
            bad_central_signature: false,
        }
        .with_payload_sizes()
    }

    fn with_payload_sizes(mut self) -> Self {
        self.compressed_size = self.payload.len() as u32;
        self
    }

    /// Entry with a verbatim payload (already compressed or intentionally bogus).
    pub(crate) fn raw(
        name: &str,
        payload: Vec<u8>,
        method: u16,
        crc: u32,
        compressed_size: u32,
        uncompressed_size: u32,
    ) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            payload,
            crc,
            method,
            flags: 0,
            compressed_size,
            uncompressed_size,
            central_method: None,
            local_method: None,
            local_flags: None,
            local_name: None,
            local_crc: None,
            local_compressed_size: None,
            local_uncompressed_size: None,
            local_offset: None,
            disk_start: 0,
            extra: Vec::new(),
            local_extra: Vec::new(),
            data_descriptor: false,
            bad_central_signature: false,
        }
    }

    /// Set the general purpose flags written in both headers.
    pub(crate) fn with_flags(mut self, flags: u16) -> Self {
        self.flags = flags;
        self
    }

    /// Override the compression method written in the central directory.
    pub(crate) fn with_central_method(mut self, method: u16) -> Self {
        self.central_method = Some(method);
        self
    }

    /// Override the compression method written in the local header.
    pub(crate) fn with_local_method(mut self, method: u16) -> Self {
        self.local_method = Some(method);
        self
    }

    /// Override the flags written in the local header.
    pub(crate) fn with_local_flags(mut self, flags: u16) -> Self {
        self.local_flags = Some(flags);
        self
    }

    /// Override the file name written in the local header.
    pub(crate) fn with_local_name(mut self, name: &str) -> Self {
        self.local_name = Some(name.as_bytes().to_vec());
        self
    }

    /// Override the CRC written in the central directory.
    pub(crate) fn with_crc(mut self, crc: u32) -> Self {
        self.crc = crc;
        self
    }

    /// Override the sizes declared in the central directory.
    pub(crate) fn with_declared_sizes(mut self, compressed: u32, uncompressed: u32) -> Self {
        self.compressed_size = compressed;
        self.uncompressed_size = uncompressed;
        self
    }

    /// Override the sizes written in the local header.
    pub(crate) fn with_local_sizes(mut self, compressed: u32, uncompressed: u32) -> Self {
        self.local_compressed_size = Some(compressed);
        self.local_uncompressed_size = Some(uncompressed);
        self
    }

    /// Override the local header offset written in the central directory.
    pub(crate) fn with_local_offset(mut self, offset: u32) -> Self {
        self.local_offset = Some(offset);
        self
    }

    /// Set the disk number where the entry starts (central directory).
    pub(crate) fn with_disk_start(mut self, disk: u16) -> Self {
        self.disk_start = disk;
        self
    }

    /// Write a data descriptor after the payload (flag bit 3, zero local sizes).
    pub(crate) fn with_data_descriptor(mut self) -> Self {
        self.data_descriptor = true;
        self.flags |= 0x0008;
        self
    }

    /// Write a wrong central directory signature for this entry.
    pub(crate) fn with_bad_central_signature(mut self) -> Self {
        self.bad_central_signature = true;
        self
    }
}

/// Overrides applied to the end-of-central-directory record.
#[derive(Debug, Clone, Default)]
pub(crate) struct ZipOverrides {
    pub(crate) comment: Vec<u8>,
    pub(crate) eocd_disk: Option<u16>,
    pub(crate) eocd_central_disk: Option<u16>,
    pub(crate) eocd_entries_on_disk: Option<u16>,
    pub(crate) eocd_entries_total: Option<u16>,
    pub(crate) eocd_central_size: Option<u32>,
    pub(crate) eocd_central_offset: Option<u32>,
    pub(crate) zip64_locator: bool,
}

/// In-memory single-file/multi-file ZIP writer with corruption knobs.
#[derive(Debug, Clone)]
pub(crate) struct ZipBuilder {
    entries: Vec<ZipEntry>,
    overrides: ZipOverrides,
}

impl ZipBuilder {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            overrides: ZipOverrides::default(),
        }
    }

    pub(crate) fn entry(mut self, entry: ZipEntry) -> Self {
        self.entries.push(entry);
        self
    }

    pub(crate) fn comment(mut self, comment: &[u8]) -> Self {
        self.overrides.comment = comment.to_vec();
        self
    }

    pub(crate) fn zip64_locator(mut self) -> Self {
        self.overrides.zip64_locator = true;
        self
    }

    pub(crate) fn overrides(mut self, overrides: ZipOverrides) -> Self {
        self.overrides = overrides;
        self
    }

    pub(crate) fn build(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut actual_offsets = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            actual_offsets.push(out.len() as u32);
            let local_flags = entry.local_flags.unwrap_or(entry.flags);
            let local_method = entry.local_method.unwrap_or(entry.method);
            let local_name = entry.local_name.as_deref().unwrap_or(&entry.name);
            let (local_crc, local_compressed, local_uncompressed) = if entry.data_descriptor {
                (
                    entry.local_crc.unwrap_or(0),
                    entry.local_compressed_size.unwrap_or(0),
                    entry.local_uncompressed_size.unwrap_or(0),
                )
            } else {
                (
                    entry.local_crc.unwrap_or(entry.crc),
                    entry.local_compressed_size.unwrap_or(entry.compressed_size),
                    entry
                        .local_uncompressed_size
                        .unwrap_or(entry.uncompressed_size),
                )
            };
            write_u32(&mut out, 0x0403_4b50);
            write_u16(&mut out, 20);
            write_u16(&mut out, local_flags);
            write_u16(&mut out, local_method);
            write_u16(&mut out, 0);
            write_u16(&mut out, 0);
            write_u32(&mut out, local_crc);
            write_u32(&mut out, local_compressed);
            write_u32(&mut out, local_uncompressed);
            write_u16(&mut out, local_name.len() as u16);
            write_u16(&mut out, entry.local_extra.len() as u16);
            out.extend_from_slice(local_name);
            out.extend_from_slice(&entry.local_extra);
            out.extend_from_slice(&entry.payload);
            if entry.data_descriptor {
                write_u32(&mut out, 0x0807_4b50);
                write_u32(&mut out, entry.local_crc.unwrap_or(entry.crc));
                write_u32(
                    &mut out,
                    entry.local_compressed_size.unwrap_or(entry.compressed_size),
                );
                write_u32(
                    &mut out,
                    entry
                        .local_uncompressed_size
                        .unwrap_or(entry.uncompressed_size),
                );
            }
        }
        let central_offset = out.len() as u32;
        let mut central = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let central_method = entry.central_method.unwrap_or(entry.method);
            write_u32(
                &mut central,
                if entry.bad_central_signature {
                    0x0201_4b51
                } else {
                    0x0201_4b50
                },
            );
            write_u16(&mut central, 20);
            write_u16(&mut central, 20);
            write_u16(&mut central, entry.flags);
            write_u16(&mut central, central_method);
            write_u16(&mut central, 0);
            write_u16(&mut central, 0);
            write_u32(&mut central, entry.crc);
            write_u32(&mut central, entry.compressed_size);
            write_u32(&mut central, entry.uncompressed_size);
            write_u16(&mut central, entry.name.len() as u16);
            write_u16(&mut central, entry.extra.len() as u16);
            write_u16(&mut central, 0);
            write_u16(&mut central, entry.disk_start);
            write_u16(&mut central, 0);
            write_u32(&mut central, 0);
            write_u32(
                &mut central,
                entry.local_offset.unwrap_or(actual_offsets[index]),
            );
            central.extend_from_slice(&entry.name);
            central.extend_from_slice(&entry.extra);
        }
        let central_size = central.len() as u32;
        out.extend_from_slice(&central);
        if self.overrides.zip64_locator {
            write_u32(&mut out, 0x0706_4b50);
            write_u32(&mut out, 0);
            out.extend_from_slice(&0u64.to_le_bytes());
            write_u32(&mut out, 1);
        }
        let total = self.entries.len() as u32;
        write_u32(&mut out, 0x0605_4b50);
        write_u16(&mut out, self.overrides.eocd_disk.unwrap_or(0));
        write_u16(&mut out, self.overrides.eocd_central_disk.unwrap_or(0));
        write_u16(
            &mut out,
            self.overrides.eocd_entries_on_disk.unwrap_or(total as u16),
        );
        write_u16(
            &mut out,
            self.overrides.eocd_entries_total.unwrap_or(total as u16),
        );
        write_u32(
            &mut out,
            self.overrides.eocd_central_size.unwrap_or(central_size),
        );
        write_u32(
            &mut out,
            self.overrides.eocd_central_offset.unwrap_or(central_offset),
        );
        write_u16(&mut out, self.overrides.comment.len() as u16);
        out.extend_from_slice(&self.overrides.comment);
        out
    }
}

impl Default for ZipBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// ZIP containing a stored `AndroidManifest.xml` entry.
pub(crate) fn manifest_zip(manifest: &[u8]) -> Vec<u8> {
    ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, manifest))
        .build()
}

/// ZIP containing a deflated `AndroidManifest.xml` entry.
pub(crate) fn manifest_zip_deflated(manifest: &[u8]) -> Vec<u8> {
    ZipBuilder::new()
        .entry(ZipEntry::deflated(MANIFEST_NAME, manifest))
        .build()
}

// ---------------------------------------------------------------------------
// In-memory binary Android XML builder
// ---------------------------------------------------------------------------

/// One attribute of a binary XML start tag.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AxmlAttr {
    pub(crate) name_index: u32,
    pub(crate) raw_value: i32,
    pub(crate) data_type: u8,
    pub(crate) data_value: u32,
}

/// Build an [`AxmlAttr`].
pub(crate) fn attr(name_index: u32, raw_value: i32, data_type: u8, data_value: u32) -> AxmlAttr {
    AxmlAttr {
        name_index,
        raw_value,
        data_type,
        data_value,
    }
}

/// Binary XML document builder: a string pool followed by caller-supplied chunks.
#[derive(Debug, Clone)]
pub(crate) struct AxmlBuilder {
    pub(crate) utf8: bool,
    strings: Vec<String>,
    chunks: Vec<Vec<u8>>,
}

impl AxmlBuilder {
    pub(crate) fn new(utf8: bool) -> Self {
        Self {
            utf8,
            strings: Vec::new(),
            chunks: Vec::new(),
        }
    }

    /// Intern a string and return its index in the pool.
    pub(crate) fn string(&mut self, value: &str) -> u32 {
        let index = self.strings.len() as u32;
        self.strings.push(value.to_string());
        index
    }

    /// Append a raw chunk after the string pool.
    pub(crate) fn push_chunk(&mut self, chunk: Vec<u8>) {
        self.chunks.push(chunk);
    }

    /// Serialize the document (XML header, string pool, chunks).
    pub(crate) fn build(&self) -> Vec<u8> {
        let pool = string_pool_chunk(self.utf8, &self.strings);
        let mut body = Vec::new();
        body.extend_from_slice(&pool);
        for chunk in &self.chunks {
            body.extend_from_slice(chunk);
        }
        let total = 8 + body.len();
        let mut out = Vec::with_capacity(total);
        write_u16(&mut out, 0x0003);
        write_u16(&mut out, 8);
        write_u32(&mut out, total as u32);
        out.extend_from_slice(&body);
        out
    }
}

fn write_u8len(out: &mut Vec<u8>, value: usize) {
    assert!(value <= 0x7FFF, "test helper supports up to 32767");
    if value > 0x7F {
        out.push(0x80 | ((value >> 8) & 0x7F) as u8);
        out.push((value & 0xFF) as u8);
    } else {
        out.push(value as u8);
    }
}

fn string_pool_chunk(utf8: bool, strings: &[String]) -> Vec<u8> {
    let count = strings.len();
    let strings_start = 28 + 4 * count;
    let mut data = Vec::new();
    let mut offsets = Vec::with_capacity(count);
    for text in strings {
        offsets.push(data.len() as u32);
        if utf8 {
            write_u8len(&mut data, text.chars().count());
            write_u8len(&mut data, text.len());
            data.extend_from_slice(text.as_bytes());
            data.push(0);
        } else {
            let units: Vec<u16> = text.encode_utf16().collect();
            let len = units.len();
            if len >= 0x8000 {
                write_u16(&mut data, 0x8000 | ((len >> 16) as u16));
                write_u16(&mut data, (len & 0xFFFF) as u16);
            } else {
                write_u16(&mut data, len as u16);
            }
            for unit in units {
                write_u16(&mut data, unit);
            }
            write_u16(&mut data, 0);
        }
    }
    let chunk_size = strings_start + data.len();
    let mut out = Vec::with_capacity(chunk_size);
    write_u16(&mut out, 0x0001);
    write_u16(&mut out, 28);
    write_u32(&mut out, chunk_size as u32);
    write_u32(&mut out, count as u32);
    write_u32(&mut out, 0);
    write_u32(&mut out, if utf8 { 0x100 } else { 0 });
    write_u32(&mut out, strings_start as u32);
    write_u32(&mut out, 0);
    for offset in offsets {
        write_u32(&mut out, offset);
    }
    out.extend_from_slice(&data);
    out
}

/// Build a `RES_XML_START_ELEMENT_TYPE` chunk with 20-byte attributes.
pub(crate) fn start_tag_chunk(name_index: u32, attrs: &[AxmlAttr]) -> Vec<u8> {
    let chunk_size = 16 + 20 + attrs.len() * 20;
    let mut out = Vec::with_capacity(chunk_size);
    write_u16(&mut out, 0x0102);
    write_u16(&mut out, 16);
    write_u32(&mut out, chunk_size as u32);
    write_u32(&mut out, 1);
    write_u32(&mut out, NO_INDEX);
    write_u32(&mut out, NO_INDEX);
    write_u32(&mut out, name_index);
    write_u16(&mut out, 20);
    write_u16(&mut out, 20);
    write_u16(&mut out, attrs.len() as u16);
    write_u16(&mut out, 0);
    write_u16(&mut out, 0);
    write_u16(&mut out, 0);
    for a in attrs {
        write_u32(&mut out, NO_INDEX);
        write_u32(&mut out, a.name_index);
        out.extend_from_slice(&a.raw_value.to_le_bytes());
        write_u16(&mut out, 8);
        out.push(0);
        out.push(a.data_type);
        write_u32(&mut out, a.data_value);
    }
    out
}

/// Build a `<manifest>` document from versionCode (value, type) and versionName.
pub(crate) fn simple_manifest(utf8: bool, code: Option<(u32, u8)>, name: Option<&str>) -> Vec<u8> {
    let mut builder = AxmlBuilder::new(utf8);
    let manifest_index = builder.string("manifest");
    let code_index = builder.string("versionCode");
    let name_index = builder.string("versionName");
    let name_string = name.map(|value| builder.string(value));
    let mut attrs = Vec::new();
    if let Some((value, data_type)) = code {
        attrs.push(attr(code_index, -1, data_type, value));
    }
    if let Some(index) = name_string {
        attrs.push(attr(name_index, index as i32, TYPE_STRING, index));
    }
    let chunk = start_tag_chunk(manifest_index, &attrs);
    builder.push_chunk(chunk);
    builder.build()
}

// ---------------------------------------------------------------------------
// Temporary files and directories
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_suffix(tag: &str) -> String {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("dx-apk-test-{}-{tag}-{n}", std::process::id())
}

/// APK file in the system temp directory, deleted on drop.
pub(crate) struct TempApk {
    path: PathBuf,
}

impl TempApk {
    pub(crate) fn new(bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("{}.apk", unique_suffix("apk")));
        fs::write(&path, bytes).expect("write temp apk");
        Self { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempApk {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Temporary directory tree, deleted on drop.
pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(unique_suffix(tag));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Write a file relative to the directory root, creating parents.
    pub(crate) fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let mut path = self.path.clone();
        for part in relative.split('/').filter(|part| !part.is_empty()) {
            path.push(part);
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, bytes).expect("write temp file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
