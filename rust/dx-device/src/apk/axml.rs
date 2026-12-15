//! Parser for the binary Android XML (`AndroidManifest.xml`) format.
//!
//! Only what is needed to read `versionCode` and `versionName` from the
//! `<manifest>` element is implemented. This mirrors the legacy Python
//! implementation (`host/apkver.py`) semantics, but every read is bounds
//! checked so malformed or truncated input yields an error instead of a panic.
//!
//! Notes on semantics carried over from the Python source (authoritative over
//! prose descriptions where they disagree):
//!
//! * A `versionCode` attribute whose data type is not `INT_DEC` (0x10) or
//!   `INT_HEX` (0x11) resets the result to `None`, even if an earlier duplicate
//!   attribute had a valid value.
//! * Duplicate attributes are processed in order, so later ones override
//!   earlier ones.
//! * A `versionCode` value is taken verbatim from the attribute data field; it
//!   is not checked against the chunk's string pool.

/// Chunk type: string pool.
const CHUNK_STRING_POOL: u16 = 0x0001;
/// Chunk type: start tag.
const CHUNK_START_TAG: u16 = 0x0102;
/// Type of a string-reference attribute value.
const TYPE_STRING: u8 = 0x03;
/// Type of a decimal integer attribute value.
const TYPE_INT_DEC: u8 = 0x10;
/// Type of a hexadecimal integer attribute value.
const TYPE_INT_HEX: u8 = 0x11;
/// Sentinel string index meaning "no string".
const NO_INDEX: u32 = 0xFFFF_FFFF;

/// Failure parsing the binary manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AxmlError(String);

impl AxmlError {
    fn new(detail: impl Into<String>) -> Self {
        Self(detail.into())
    }
}

impl std::fmt::Display for AxmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AxmlError {}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, AxmlError> {
    let end = offset
        .checked_add(2)
        .ok_or_else(|| AxmlError::new("offset overflow"))?;
    let bytes: [u8; 2] = data
        .get(offset..end)
        .ok_or_else(|| AxmlError::new(format!("truncated read of 2 bytes at offset {offset}")))?
        .try_into()
        .map_err(|_| AxmlError::new("truncated read"))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, AxmlError> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| AxmlError::new("offset overflow"))?;
    let bytes: [u8; 4] = data
        .get(offset..end)
        .ok_or_else(|| AxmlError::new(format!("truncated read of 4 bytes at offset {offset}")))?
        .try_into()
        .map_err(|_| AxmlError::new("truncated read"))?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_i32(data: &[u8], offset: usize) -> Result<i32, AxmlError> {
    Ok(read_u32(data, offset)? as i32)
}

fn read_u8(data: &[u8], offset: usize) -> Result<u8, AxmlError> {
    data.get(offset)
        .copied()
        .ok_or_else(|| AxmlError::new(format!("truncated read of 1 byte at offset {offset}")))
}

/// Decode a UTF-8 string-pool length prefix (1 or 2 bytes).
fn read_u8len(data: &[u8], offset: usize) -> Result<(usize, usize), AxmlError> {
    let first = read_u8(data, offset)?;
    if first & 0x80 != 0 {
        let second = read_u8(data, offset + 1)?;
        let combined = (usize::from(first & 0x7F) << 8) | usize::from(second);
        Ok((combined, offset + 2))
    } else {
        Ok((usize::from(first), offset + 1))
    }
}

fn slice_checked<'a>(
    data: &'a [u8],
    start: usize,
    len: usize,
    what: &str,
) -> Result<&'a [u8], AxmlError> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| AxmlError::new(format!("{what}: offset overflow")))?;
    data.get(start..end)
        .ok_or_else(|| AxmlError::new(format!("{what}: string data out of bounds")))
}

/// Parse a `RES_STRING_POOL_TYPE` chunk into its list of strings.
fn parse_string_pool(data: &[u8], chunk_offset: usize) -> Result<Vec<String>, AxmlError> {
    let header_size = usize::from(read_u16(data, chunk_offset + 2)?);
    let count = read_u32(data, chunk_offset + 8)? as usize;
    let flags = read_u32(data, chunk_offset + 16)?;
    let strings_start = read_u32(data, chunk_offset + 20)? as usize;
    let utf8 = flags & (1 << 8) != 0;
    let offsets_start = chunk_offset
        .checked_add(header_size)
        .ok_or_else(|| AxmlError::new("string pool offset overflow"))?;
    let table_len = count
        .checked_mul(4)
        .ok_or_else(|| AxmlError::new("string pool offset table size overflow"))?;
    let table_end = offsets_start
        .checked_add(table_len)
        .ok_or_else(|| AxmlError::new("string pool offset table overflow"))?;
    if table_end > data.len() {
        return Err(AxmlError::new(format!(
            "string pool offset table ({count} entries) extends past the end of the manifest"
        )));
    }
    let base = chunk_offset
        .checked_add(strings_start)
        .ok_or_else(|| AxmlError::new("string pool data offset overflow"))?;
    let mut strings = Vec::with_capacity(count);
    for index in 0..count {
        let offset = read_u32(data, offsets_start + index * 4)? as usize;
        let mut cursor = base
            .checked_add(offset)
            .ok_or_else(|| AxmlError::new("string offset overflow"))?;
        let text = if utf8 {
            let (_char_len, next) = read_u8len(data, cursor)?;
            let (byte_len, payload_start) = read_u8len(data, next)?;
            cursor = payload_start;
            let bytes = slice_checked(data, cursor, byte_len, "UTF-8 string")?;
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            let mut units = usize::from(read_u16(data, cursor)?);
            cursor += 2;
            if units & 0x8000 != 0 {
                let low = usize::from(read_u16(data, cursor)?);
                cursor += 2;
                units = ((units & 0x7FFF) << 16) | low;
            }
            let byte_len = units
                .checked_mul(2)
                .ok_or_else(|| AxmlError::new("UTF-16 string length overflow"))?;
            let bytes = slice_checked(data, cursor, byte_len, "UTF-16 string")?;
            let mut code_units = Vec::with_capacity(units);
            let mut chunks = bytes.chunks_exact(2);
            for chunk in &mut chunks {
                code_units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
            }
            let mut decoded = String::from_utf16_lossy(&code_units);
            if !chunks.remainder().is_empty() {
                decoded.push('\u{FFFD}');
            }
            decoded
        };
        strings.push(text);
    }
    Ok(strings)
}

/// Resolve a string index against the pool (with the `NO_INDEX` sentinel).
fn string_at(strings: &[String], index: u32) -> Option<&str> {
    if index == NO_INDEX {
        return None;
    }
    strings.get(index as usize).map(String::as_str)
}

/// Read `versionCode` and `versionName` from a `<manifest>` start tag chunk.
fn parse_manifest_attrs(
    data: &[u8],
    tag_offset: usize,
    strings: &[String],
) -> Result<(Option<u32>, Option<String>), AxmlError> {
    let attr_start = usize::from(read_u16(data, tag_offset + 24)?);
    let attr_size = usize::from(read_u16(data, tag_offset + 26)?);
    let attr_count = usize::from(read_u16(data, tag_offset + 28)?);
    let base = tag_offset
        .checked_add(16)
        .and_then(|value| value.checked_add(attr_start))
        .ok_or_else(|| AxmlError::new("attribute offset overflow"))?;
    let mut code: Option<u32> = None;
    let mut name: Option<String> = None;
    for index in 0..attr_count {
        let offset = index
            .checked_mul(attr_size)
            .and_then(|value| base.checked_add(value))
            .ok_or_else(|| AxmlError::new("attribute offset overflow"))?;
        let attr_end = offset
            .checked_add(20)
            .ok_or_else(|| AxmlError::new("attribute offset overflow"))?;
        if attr_end > data.len() {
            return Err(AxmlError::new(format!(
                "attribute {index} of <manifest> extends past the end of the manifest"
            )));
        }
        let name_index = read_u32(data, offset + 4)?;
        let raw_value = read_i32(data, offset + 8)?;
        let data_type = read_u8(data, offset + 15)?;
        let data_value = read_u32(data, offset + 16)?;
        let attr_name = string_at(strings, name_index);
        if attr_name == Some("versionCode") {
            code = if data_type == TYPE_INT_DEC || data_type == TYPE_INT_HEX {
                Some(data_value)
            } else {
                None
            };
        } else if attr_name == Some("versionName") {
            if raw_value >= 0 {
                name = string_at(strings, raw_value as u32).map(str::to_owned);
            } else if data_type == TYPE_STRING {
                name = string_at(strings, data_value).map(str::to_owned);
            }
        }
    }
    Ok((code, name))
}

/// Extract `versionCode` and `versionName` from binary XML manifest bytes.
///
/// Returns an error when the bytes are not a well-formed binary XML document
/// with a `<manifest>` start tag. A manifest that simply lacks either attribute
/// is valid and yields `None` for that field.
pub(crate) fn parse_manifest(data: &[u8]) -> Result<(Option<u32>, Option<String>), AxmlError> {
    if data.len() < 8 {
        return Err(AxmlError::new(
            "binary XML is too short to contain a header",
        ));
    }
    let mut strings: Vec<String> = Vec::new();
    let mut position = 8usize;
    while position
        .checked_add(16)
        .is_some_and(|end| end <= data.len())
    {
        let chunk_type = read_u16(data, position)?;
        let chunk_size = read_u32(data, position + 4)? as usize;
        if chunk_size < 8 {
            break;
        }
        let chunk_end = position
            .checked_add(chunk_size)
            .ok_or_else(|| AxmlError::new("chunk size overflow"))?;
        if chunk_end > data.len() {
            return Err(AxmlError::new(format!(
                "chunk at offset {position} (type 0x{chunk_type:04x}) extends past the end of the manifest"
            )));
        }
        if chunk_type == CHUNK_STRING_POOL {
            strings = parse_string_pool(data, position)?;
        } else if chunk_type == CHUNK_START_TAG {
            let name_index = read_u32(data, position + 20)?;
            if string_at(&strings, name_index) == Some("manifest") {
                return parse_manifest_attrs(data, position, &strings);
            }
        }
        position = chunk_end;
    }
    Err(AxmlError::new("<manifest> start tag not found"))
}
