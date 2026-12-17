//! VDD settings XML editing: a Rust port of the XML helpers in `host/vdd.py`.
//!
//! The virtual display driver builds its mode table from a small XML file
//! (`C:\VirtualDisplayDriver\vdd_settings.xml` by default). These helpers inspect
//! and edit that file exactly like the Python application does:
//!
//! * [`declared_modes`] / [`declared_count`] report what the driver will build.
//! * [`target_mode_count`] / [`mode_room`] enforce the 90 target-mode ceiling.
//! * [`add_resolution`] appends an `auto="1"` row, evicting older auto rows when full.
//! * [`set_count`] rewrites `<monitors><count>N</count>`.
//!
//! Every file-based function has a pure `*_text` counterpart that operates on the
//! text exactly as Python sees it. The Python regexes are reimplemented by hand
//! (this crate has no `regex` dependency) with the same leftmost, lazy and
//! non-overlapping matching rules.
//!
//! # Faithfulness notes
//!
//! * Python `\s` on `str` is Unicode whitespace plus U+001C..=U+001F; both are
//!   treated as whitespace here.
//! * Python `\d` accepts every Unicode decimal digit; only ASCII digits are
//!   accepted here. A number that does not fit in `u32` saturates to `u32::MAX`.
//! * The file layer behaves like Python text mode on Windows: reading decodes
//!   UTF-8 with replacement and normalises `\r\n` / `\r` to `\n`; writing
//!   translates every `\n` to `\r\n` on Windows. The `*_text` functions never
//!   translate newlines, so a raw CRLF string behaves the way the Python regexes
//!   do on that raw string (an `auto="1"` row is not evictable because Python
//!   ends the pattern with `[ \t]*\n`).
//! * [`declared_modes`] returns sorted unique sizes and sorted unique rates, and
//!   `(None, None)` when the file is missing/unreadable or declares no size.
//! * [`mode_room`] follows Python: it never returns an `Option` and does not
//!   inspect `</resolutions>`. Its path version reports `(0, 1)` when the file
//!   cannot be read, because a table that cannot be read has no room.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum number of target modes the virtual display driver accepts.
pub const MAX_TARGET_MODES: usize = 90;

/// Default location of the virtual display driver settings file.
pub const DEFAULT_SETTINGS_PATH: &str = r"C:\VirtualDisplayDriver\vdd_settings.xml";

/// Refresh rate used when adding a resolution without an explicit rate.
pub const DEFAULT_HZ: u32 = 60;

/// The default settings file location as a [`Path`].
pub fn default_settings_path() -> &'static Path {
    Path::new(DEFAULT_SETTINGS_PATH)
}

const RESOLUTION_OPEN: &str = "<resolution";
const RESOLUTION_CLOSE: &str = "</resolution>";
const RESOLUTIONS_CLOSE: &str = "</resolutions>";
const RATE_OPEN: &str = "<g_refresh_rate>";
const RATE_CLOSE: &str = "</g_refresh_rate>";
const MONITORS_OPEN: &str = "<monitors";
const MONITORS_CLOSE: &str = "</monitors>";
const AUTO_ATTRIBUTE: &str = "auto=\"1\"";

/// Result of editing a settings text with [`add_resolution_text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddResolution {
    /// The row was inserted; this is the new document text.
    Added(String),
    /// A `<width>W</width>` / `<height>H</height>` pair for the same size exists.
    AlreadyPresent,
    /// The table is full and no auto-added row could be evicted.
    NoRoom,
    /// The text has no `</resolutions>` marker (not a usable settings document).
    BadXml,
}

/// Outcome of [`add_resolution_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddFileOutcome {
    /// A new `auto="1"` row was written to the settings file.
    Added,
    /// The size was already listed; the file was not touched.
    AlreadyPresent,
    /// The table is full and no auto-added row could be evicted.
    NoRoom,
    /// The path does not exist (or is not a regular file).
    Missing,
    /// The text has no `</resolutions>` marker.
    BadXml,
    /// Reading or writing failed; the message is the underlying I/O error.
    Io(String),
}

/// Result of editing a settings text with [`set_count_text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetCountEdit {
    /// The first `<count>` inside `<monitors>` was rewritten; this is the new text.
    Changed(String),
    /// The first `<count>` inside `<monitors>` already had the requested value.
    Unchanged,
    /// There is no `<monitors ...>...</monitors>` block with a count to rewrite.
    NoMonitors,
}

/// Outcome of [`set_count_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetCountOutcome {
    /// The count in the settings file was rewritten.
    Changed,
    /// The count already had the requested value; the file was not touched.
    Unchanged,
    /// The path does not exist (or is not a regular file).
    Missing,
    /// There is no `<monitors ...>...</monitors>` block with a count to rewrite.
    BadXml,
    /// Reading or writing failed; the message is the underlying I/O error.
    Io(String),
}

/// Whether `c` is whitespace for Python `str` regular expressions.
///
/// CPython `\s` matches Unicode whitespace plus the four ASCII separator
/// controls U+001C..=U+001F, which `char::is_whitespace` does not include.
fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// The character starting at byte `index`, when `index` is a char boundary.
fn char_at(text: &str, index: usize) -> Option<char> {
    text.get(index..)?.chars().next()
}

/// Skip Python-whitespace characters starting at byte `index`.
fn skip_py_space(text: &str, mut index: usize) -> usize {
    while let Some(c) = char_at(text, index) {
        if is_py_space(c) {
            index += c.len_utf8();
        } else {
            break;
        }
    }
    index
}

/// Skip ASCII digits starting at byte `index`.
fn skip_digits(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    index
}

/// Parse a run of ASCII digits, saturating at `u32::MAX`.
fn parse_digits(digits: &str) -> u32 {
    let mut value: u32 = 0;
    for byte in digits.bytes() {
        value = value
            .saturating_mul(10)
            .saturating_add(u32::from(byte - b'0'));
    }
    value
}

/// Match `literal` at byte `index`, returning the index just past it.
fn expect_literal(text: &str, index: usize, literal: &str) -> Option<usize> {
    text.get(index..)?
        .starts_with(literal)
        .then_some(index + literal.len())
}

/// Byte spans of one `<resolution ...>...</resolution>` match.
#[derive(Debug, Clone, Copy)]
struct RowSpan {
    content_start: usize,
    content_end: usize,
    end: usize,
}

/// Match the row regex `<resolution(?:\s[^>]*)?>.*?</resolution>` at `start`.
fn row_at(text: &str, start: usize) -> Option<RowSpan> {
    let after = start + RESOLUTION_OPEN.len();
    let rest = text.get(after..)?;
    let content_start = if rest.starts_with('>') {
        after + 1
    } else {
        let first = rest.chars().next()?;
        if !is_py_space(first) {
            return None;
        }
        let tail = &rest[first.len_utf8()..];
        let close = tail.find('>')?;
        after + first.len_utf8() + close + 1
    };
    let closing = text.get(content_start..)?.find(RESOLUTION_CLOSE)?;
    let content_end = content_start + closing;
    Some(RowSpan {
        content_start,
        content_end,
        end: content_end + RESOLUTION_CLOSE.len(),
    })
}

/// All non-overlapping `<resolution ...>...</resolution>` matches, left to right.
fn resolution_rows(text: &str) -> Vec<RowSpan> {
    let mut rows = Vec::new();
    let mut search = 0;
    while let Some(found) = text
        .get(search..)
        .and_then(|tail| tail.find(RESOLUTION_OPEN))
    {
        let start = search + found;
        match row_at(text, start) {
            Some(row) => {
                rows.push(row);
                search = row.end;
            }
            None => search = start + 1,
        }
    }
    rows
}

/// End of a `<g_refresh_rate>\s*(\d+)\s*</g_refresh_rate>` match at `start`.
fn rate_block_end(text: &str, start: usize) -> Option<usize> {
    let digits_start = skip_py_space(text, start + RATE_OPEN.len());
    let digits_end = skip_digits(text, digits_start);
    if digits_end == digits_start {
        return None;
    }
    let closing = skip_py_space(text, digits_end);
    expect_literal(text, closing, RATE_CLOSE)
}

/// Count complete `<g_refresh_rate>N</g_refresh_rate>` blocks.
fn count_rate_blocks(text: &str) -> usize {
    let mut count = 0;
    let mut search = 0;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find(RATE_OPEN)) {
        let start = search + found;
        match rate_block_end(text, start) {
            Some(end) => {
                count += 1;
                search = end;
            }
            None => search = start + 1,
        }
    }
    count
}

/// Collect rate values from `<g_refresh_rate>\s*(\d+)` matches, sorted and unique.
fn collect_rate_values(text: &str) -> BTreeSet<u32> {
    let mut values = BTreeSet::new();
    let mut search = 0;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find(RATE_OPEN)) {
        let start = search + found;
        let digits_start = skip_py_space(text, start + RATE_OPEN.len());
        let digits_end = skip_digits(text, digits_start);
        if digits_end > digits_start {
            values.insert(parse_digits(&text[digits_start..digits_end]));
            search = digits_end;
        } else {
            search = start + 1;
        }
    }
    values
}

/// First `<width>`/`<height>`-style tag number: `<open>\s*(\d+)`.
fn first_tag_number(text: &str, open_tag: &str) -> Option<u32> {
    let mut search = 0;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find(open_tag)) {
        let start = search + found;
        let digits_start = skip_py_space(text, start + open_tag.len());
        let digits_end = skip_digits(text, digits_start);
        if digits_end > digits_start {
            return Some(parse_digits(&text[digits_start..digits_end]));
        }
        search = start + 1;
    }
    None
}

/// Modes declared by a settings text.
///
/// Returns `(sizes, rates)` where `sizes` is the sorted, de-duplicated list of
/// `(width, height)` pairs from `<resolution>` rows that carry both numbers and
/// `rates` is the sorted, de-duplicated list of `<g_refresh_rate>` values found
/// anywhere in the text (it can be empty). Returns `(None, None)` when no row
/// yields a complete size, mirroring Python `declared_modes()`.
#[allow(clippy::type_complexity)] // Signature mirrors the Python reference API.
pub fn declared_modes_text(text: &str) -> (Option<Vec<(u32, u32)>>, Option<Vec<u32>>) {
    let mut sizes = BTreeSet::new();
    for row in resolution_rows(text) {
        let content = &text[row.content_start..row.content_end];
        let width = first_tag_number(content, "<width>");
        let height = first_tag_number(content, "<height>");
        if let (Some(width), Some(height)) = (width, height) {
            sizes.insert((width, height));
        }
    }
    if sizes.is_empty() {
        return (None, None);
    }
    let rates: Vec<u32> = collect_rate_values(text).into_iter().collect();
    (Some(sizes.into_iter().collect()), Some(rates))
}

/// Number of target modes the driver builds from a settings text.
///
/// Every `<resolution>` row is crossed with every `<g_refresh_rate>` block, so
/// the count is `rows * max(1, rates)`. Returns `None` when the text has no
/// `</resolutions>` marker.
pub fn target_mode_count_text(text: &str) -> Option<usize> {
    let rows = resolution_rows(text).len();
    if !text.contains(RESOLUTIONS_CLOSE) {
        return None;
    }
    let rates = count_rate_blocks(text).max(1);
    Some(rows.saturating_mul(rates))
}

/// `(rows that may still be added, modes per row)` for a settings text.
///
/// Like Python this never returns `None` and does not check for
/// `</resolutions>`: the ceiling is `MAX_TARGET_MODES / per` rows. When
/// `per > MAX_TARGET_MODES` the room is zero.
pub fn mode_room_text(text: &str) -> (usize, usize) {
    let per = count_rate_blocks(text).max(1);
    let rows = resolution_rows(text).len();
    ((MAX_TARGET_MODES / per).saturating_sub(rows), per)
}

/// Whether the duplicate-check pattern starts at `start`.
///
/// The pattern is `<width>\s*W\s*</width>\s*<height>\s*H\s*</height>`.
fn duplicate_pair_at(text: &str, start: usize, width: &str, height: &str) -> bool {
    let Some(mut index) = expect_literal(text, start, "<width>") else {
        return false;
    };
    index = skip_py_space(text, index);
    if !text
        .get(index..)
        .is_some_and(|rest| rest.starts_with(width))
    {
        return false;
    }
    index += width.len();
    index = skip_py_space(text, index);
    let Some(after) = expect_literal(text, index, "</width>") else {
        return false;
    };
    index = skip_py_space(text, after);
    let Some(after) = expect_literal(text, index, "<height>") else {
        return false;
    };
    index = skip_py_space(text, after);
    if !text
        .get(index..)
        .is_some_and(|rest| rest.starts_with(height))
    {
        return false;
    }
    index += height.len();
    index = skip_py_space(text, index);
    expect_literal(text, index, "</height>").is_some()
}

/// Whether a `<width>W</width> ... <height>H</height>` pair exists in `text`.
fn has_resolution_pair(text: &str, width: u32, height: u32) -> bool {
    let width = width.to_string();
    let height = height.to_string();
    let mut search = 0;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find("<width>")) {
        let start = search + found;
        if duplicate_pair_at(text, start, &width, &height) {
            return true;
        }
        search = start + 1;
    }
    false
}

/// Leftmost match of `[ \t]*<resolution\s+auto="1"[^>]*>.*?</resolution>[ \t]*\n`.
///
/// Returns the byte range to delete: from the start of the whitespace run before
/// the tag through the newline that ends the row.
fn find_auto_row(text: &str) -> Option<(usize, usize)> {
    let mut search = 0;
    while let Some(found) = text
        .get(search..)
        .and_then(|tail| tail.find(RESOLUTION_OPEN))
    {
        let start = search + found;
        if let Some(span) = auto_row_at(text, start) {
            return Some(span);
        }
        search = start + 1;
    }
    None
}

/// Try to match the auto-row pattern with the tag at byte `start`.
fn auto_row_at(text: &str, start: usize) -> Option<(usize, usize)> {
    let mut index = start + RESOLUTION_OPEN.len();
    let mut saw_space = false;
    while let Some(c) = char_at(text, index) {
        if is_py_space(c) {
            index += c.len_utf8();
            saw_space = true;
        } else {
            break;
        }
    }
    if !saw_space {
        return None;
    }
    let after_attribute = expect_literal(text, index, AUTO_ATTRIBUTE)?;
    let head_end = after_attribute + text.get(after_attribute..)?.find('>')? + 1;
    let bytes = text.as_bytes();
    let mut search = head_end;
    loop {
        let closing = search + text.get(search..)?.find(RESOLUTION_CLOSE)?;
        let mut tail = closing + RESOLUTION_CLOSE.len();
        while tail < bytes.len() && (bytes[tail] == b' ' || bytes[tail] == b'\t') {
            tail += 1;
        }
        if bytes.get(tail) == Some(&b'\n') {
            let mut line_start = start;
            while line_start > 0
                && (bytes[line_start - 1] == b' ' || bytes[line_start - 1] == b'\t')
            {
                line_start -= 1;
            }
            return Some((line_start, tail + 1));
        }
        search = closing + 1;
    }
}

/// Add a resolution row to a settings text, mirroring Python `add_resolution`.
///
/// Order of checks is the Python order: an existing `(width, height)` pair is
/// `AlreadyPresent` even when the text has no `</resolutions>`; a new size in
/// such a text is `BadXml`. When the table is full (`mode_room == 0`) whole
/// `auto="1"` rows, including their leading blanks and trailing newline, are
/// removed one at a time from the top until there is room or none is left
/// (`NoRoom`). The new `auto="1"` row is inserted immediately before the first
/// `</resolutions>` followed by four spaces, exactly like Python text replace:
/// the whitespace already in front of the closing tag stays in front of the new
/// row, so a normally indented file gives the row twelve leading spaces.
///
/// This pure function does not translate newlines. The Python pattern that
/// finds auto rows needs a bare `\n` after the row, so a raw CRLF text with the
/// table full yields `NoRoom`; the file wrapper normalises newlines first.
pub fn add_resolution_text(text: &str, width: u32, height: u32, hz: u32) -> AddResolution {
    if has_resolution_pair(text, width, height) {
        return AddResolution::AlreadyPresent;
    }
    if !text.contains(RESOLUTIONS_CLOSE) {
        return AddResolution::BadXml;
    }
    let mut working = text.to_owned();
    let (mut room, _) = mode_room_text(&working);
    while room == 0 {
        let Some((start, end)) = find_auto_row(&working) else {
            return AddResolution::NoRoom;
        };
        working.replace_range(start..end, "");
        room = mode_room_text(&working).0;
    }
    let row = format!(
        "        <resolution auto=\"1\"><width>{width}</width><height>{height}</height><refresh_rate>{hz}</refresh_rate></resolution>\n"
    );
    let replacement = format!("{row}    </resolutions>");
    let updated = working.replacen(RESOLUTIONS_CLOSE, &replacement, 1);
    if target_mode_count_text(&updated).unwrap_or(0) > MAX_TARGET_MODES {
        return AddResolution::NoRoom;
    }
    AddResolution::Added(updated)
}

/// End of the `<monitors ...>` start tag at `start`, after the word boundary.
fn monitors_head_end(text: &str, start: usize) -> Option<usize> {
    let after = start + MONITORS_OPEN.len();
    if let Some(c) = char_at(text, after) {
        if c.is_alphanumeric() || c == '_' {
            return None;
        }
    }
    let close = text.get(after..)?.find('>')?;
    Some(after + close + 1)
}

/// First `<count>\s*(\d+)\s*</count>` match at or after `from`, as digit bounds.
fn first_count_digits(text: &str, from: usize) -> Option<(usize, usize)> {
    let mut search = from;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find("<count>")) {
        let start = search + found;
        let digits_start = skip_py_space(text, start + "<count>".len());
        let digits_end = skip_digits(text, digits_start);
        if digits_end > digits_start {
            let closing = skip_py_space(text, digits_end);
            if expect_literal(text, closing, "</count>").is_some() {
                return Some((digits_start, digits_end));
            }
        }
        search = start + 1;
    }
    None
}

/// Number of monitors declared in a settings text.
///
/// Matches Python `re.search(r"<monitors\b[^>]*>.*?<count>\s*(\d+)\s*</count>",
/// text, re.S)`: the `<count>` does not have to be closed before `</monitors>`
/// (Python never checks for that tag here); the first `<count>` after the first
/// usable `<monitors ...>` start tag whose number is well formed wins, searching
/// through the rest of the text, and when a `<monitors` candidate yields none
/// the next candidate is tried.
pub fn declared_count_text(text: &str) -> Option<u32> {
    let mut search = 0;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find(MONITORS_OPEN)) {
        let start = search + found;
        if let Some(head_end) = monitors_head_end(text, start) {
            if let Some((digits_start, digits_end)) = first_count_digits(text, head_end) {
                return Some(parse_digits(&text[digits_start..digits_end]));
            }
        }
        search = start + 1;
    }
    None
}

/// Byte range of the first `<monitors\b[^>]*>.*?</monitors>` block.
fn find_monitors_block(text: &str) -> Option<(usize, usize)> {
    let mut search = 0;
    while let Some(found) = text.get(search..).and_then(|tail| tail.find(MONITORS_OPEN)) {
        let start = search + found;
        if let Some(head_end) = monitors_head_end(text, start) {
            if let Some(closing) = text
                .get(head_end..)
                .and_then(|tail| tail.find(MONITORS_CLOSE))
            {
                return Some((start, head_end + closing + MONITORS_CLOSE.len()));
            }
        }
        search = start + 1;
    }
    None
}

/// Rewrite the first `<count>` inside `<monitors>` in a settings text.
///
/// Mirrors Python `set_count`: the first `<monitors\b[^>]*>...</monitors>` block
/// is located, then the first `<count>\s*(\d+)\s*</count>` inside it has its
/// digits replaced. Only the digits change; the surrounding whitespace stays.
/// Returns `Unchanged` when those digits already equal `n` (including when the
/// count is padded with spaces) and `NoMonitors` when there is no block or no
/// well-formed count inside it. Leading zeros are not preserved: `05` with
/// `n = 5` becomes `5` and counts as a change, like Python.
pub fn set_count_text(text: &str, n: u32) -> SetCountEdit {
    let Some((block_start, block_end)) = find_monitors_block(text) else {
        return SetCountEdit::NoMonitors;
    };
    let block = &text[block_start..block_end];
    let Some((digits_start, digits_end)) = first_count_digits(block, 0) else {
        return SetCountEdit::NoMonitors;
    };
    let replacement = n.to_string();
    if block[digits_start..digits_end] == replacement {
        return SetCountEdit::Unchanged;
    }
    let mut updated = String::with_capacity(text.len() + replacement.len());
    updated.push_str(&text[..block_start]);
    updated.push_str(&block[..digits_start]);
    updated.push_str(&replacement);
    updated.push_str(&block[digits_end..]);
    updated.push_str(&text[block_end..]);
    SetCountEdit::Changed(updated)
}

/// Result of reading a settings file the way Python text mode reads it.
enum ReadText {
    Ok(String),
    Missing,
    Io(String),
}

/// Translate `\r\n` and lone `\r` to `\n`, like Python universal newlines.
fn normalize_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// Read a settings file like Python: missing, lossy UTF-8, universal newlines.
fn read_text_file(path: &Path) -> ReadText {
    if !path.is_file() {
        return ReadText::Missing;
    }
    match fs::read(path) {
        Ok(bytes) => {
            let decoded = String::from_utf8_lossy(&bytes);
            ReadText::Ok(normalize_newlines(&decoded))
        }
        Err(error) => ReadText::Io(error.to_string()),
    }
}

/// Translate `\n` to `\r\n` on Windows, the way Python text mode writes.
///
/// `text` is expected to be normalised (no `\r`) as produced by
/// [`normalize_newlines`]; only the `\n` produced by the editor functions is
/// translated.
fn encode_newlines(text: &str) -> Cow<'_, str> {
    #[cfg(windows)]
    {
        if text.contains('\n') {
            let mut out = String::with_capacity(text.len() + text.len() / 16 + 16);
            for c in text.chars() {
                if c == '\n' {
                    out.push('\r');
                }
                out.push(c);
            }
            Cow::Owned(out)
        } else {
            Cow::Borrowed(text)
        }
    }
    #[cfg(not(windows))]
    {
        Cow::Borrowed(text)
    }
}

/// `path + ".new"`: the temporary file Python writes before `os.replace`.
fn temp_path_for(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".new");
    PathBuf::from(name)
}

/// Write through `path + ".new"` and atomically replace `path` (like `os.replace`).
fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    let tmp = temp_path_for(path);
    let payload = encode_newlines(text);
    fs::write(&tmp, payload.as_bytes()).map_err(|error| error.to_string())?;
    fs::rename(&tmp, path).map_err(|error| error.to_string())
}

/// Modes declared by the settings file at `path`.
///
/// Reads the file exactly like Python `declared_modes()`: missing, unreadable or
/// size-less files give `(None, None)`. Otherwise the first value is the sorted,
/// de-duplicated list of `(width, height)` pairs from `<resolution>` rows and
/// the second is the sorted, de-duplicated list of `<g_refresh_rate>` values
/// (possibly an empty vector; there is no implicit 60 Hz fallback).
#[allow(clippy::type_complexity)] // Signature mirrors the Python reference API.
pub fn declared_modes(path: &Path) -> (Option<Vec<(u32, u32)>>, Option<Vec<u32>>) {
    match read_text_file(path) {
        ReadText::Ok(text) => declared_modes_text(&text),
        ReadText::Missing | ReadText::Io(_) => (None, None),
    }
}

/// Target modes the driver builds from the settings file at `path`.
///
/// `None` when the file is missing/unreadable or the text has no
/// `</resolutions>` marker.
pub fn target_mode_count(path: &Path) -> Option<usize> {
    match read_text_file(path) {
        ReadText::Ok(text) => target_mode_count_text(&text),
        ReadText::Missing | ReadText::Io(_) => None,
    }
}

/// `(rows that may still be added, modes per row)` for the settings file at `path`.
///
/// Equals Python `mode_room(text)` for every readable file. Python has no file
/// variant of this function; when the file cannot be read this port reports
/// `(0, 1)` (no room), matching the other helpers that treat such a file as
/// unusable.
pub fn mode_room(path: &Path) -> (usize, usize) {
    match read_text_file(path) {
        ReadText::Ok(text) => mode_room_text(&text),
        ReadText::Missing | ReadText::Io(_) => (0, 1),
    }
}

/// Number of monitors declared by the settings file at `path`.
///
/// `None` when the file is missing/unreadable or has no usable
/// `<monitors ...>` / `<count>N</count>` pair.
pub fn declared_count(path: &Path) -> Option<u32> {
    match read_text_file(path) {
        ReadText::Ok(text) => declared_count_text(&text),
        ReadText::Missing | ReadText::Io(_) => None,
    }
}

/// Add a resolution row to the settings file at `path` and report the full outcome.
///
/// Reads the file like Python text mode, applies [`add_resolution_text`], then
/// writes the new text to `path + ".new"` and replaces `path` with it
/// (`std::fs::rename` replaces an existing file on Windows and Unix). The
/// original file is left untouched for `AlreadyPresent`, `NoRoom`, `BadXml`,
/// `Missing` and read errors. Writing uses CRLF line endings on Windows.
pub fn add_resolution_file(path: &Path, width: u32, height: u32, hz: u32) -> AddFileOutcome {
    let text = match read_text_file(path) {
        ReadText::Ok(text) => text,
        ReadText::Missing => return AddFileOutcome::Missing,
        ReadText::Io(message) => return AddFileOutcome::Io(message),
    };
    match add_resolution_text(&text, width, height, hz) {
        AddResolution::Added(updated) => match write_text_file(path, &updated) {
            Ok(()) => AddFileOutcome::Added,
            Err(message) => AddFileOutcome::Io(message),
        },
        AddResolution::AlreadyPresent => AddFileOutcome::AlreadyPresent,
        AddResolution::NoRoom => AddFileOutcome::NoRoom,
        AddResolution::BadXml => AddFileOutcome::BadXml,
    }
}

/// Add a resolution row to the settings file at `path` (Python `add_resolution`).
///
/// `Some(true)` = the file changed, `Some(false)` = the size was already listed,
/// `None` = it could not be touched (missing file, I/O error, no
/// `</resolutions>`, or no room left).
pub fn add_resolution(path: &Path, width: u32, height: u32, hz: u32) -> Option<bool> {
    match add_resolution_file(path, width, height, hz) {
        AddFileOutcome::Added => Some(true),
        AddFileOutcome::AlreadyPresent => Some(false),
        AddFileOutcome::NoRoom
        | AddFileOutcome::Missing
        | AddFileOutcome::BadXml
        | AddFileOutcome::Io(_) => None,
    }
}

/// Rewrite the monitor count in the settings file at `path` and report the outcome.
///
/// Reads like Python text mode, applies [`set_count_text`], and on `Changed`
/// writes `path + ".new"` then replaces `path`. `Unchanged`, `Missing`, `BadXml`
/// and read errors leave the file untouched. Writing uses CRLF on Windows.
pub fn set_count_file(path: &Path, n: u32) -> SetCountOutcome {
    let text = match read_text_file(path) {
        ReadText::Ok(text) => text,
        ReadText::Missing => return SetCountOutcome::Missing,
        ReadText::Io(message) => return SetCountOutcome::Io(message),
    };
    match set_count_text(&text, n) {
        SetCountEdit::Changed(updated) => match write_text_file(path, &updated) {
            Ok(()) => SetCountOutcome::Changed,
            Err(message) => SetCountOutcome::Io(message),
        },
        SetCountEdit::Unchanged => SetCountOutcome::Unchanged,
        SetCountEdit::NoMonitors => SetCountOutcome::BadXml,
    }
}

/// Rewrite the monitor count in the settings file at `path` (Python `set_count`).
///
/// `Some(true)` = the file changed, `Some(false)` = it already said that,
/// `None` = it cannot be written or has no usable `<monitors>` count.
pub fn set_count(path: &Path, n: u32) -> Option<bool> {
    match set_count_file(path, n) {
        SetCountOutcome::Changed => Some(true),
        SetCountOutcome::Unchanged => Some(false),
        SetCountOutcome::Missing | SetCountOutcome::BadXml | SetCountOutcome::Io(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    /// Self-cleaning unique temporary directory (no external crates needed).
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let serial = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
            let name = format!(
                "dx_display_xml_{label}_{}_{nanos}_{serial}",
                std::process::id()
            );
            // Prefer the OS temp directory. Some sandboxed build environments deny
            // temp-directory writes to binaries that live under `target/`, so fall
            // back to a scratch directory inside the workspace `target/` tree.
            let mut candidates = vec![std::env::temp_dir().join(&name)];
            if let Some(workspace) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
                candidates.push(
                    workspace
                        .join("target")
                        .join("dx-display-xml-test-tmp")
                        .join(&name),
                );
            }
            for path in candidates {
                if fs::create_dir_all(&path).is_ok() {
                    return Self { path };
                }
            }
            panic!("could not create a temporary directory for the xml tests");
        }

        fn file(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_bytes(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).expect("write fixture");
    }

    fn read_bytes(path: &Path) -> Vec<u8> {
        fs::read(path).expect("read fixture")
    }

    fn read_string(path: &Path) -> String {
        String::from_utf8(read_bytes(path)).expect("fixture is utf-8")
    }

    /// The temporary sibling the writers use (`path + ".new"`).
    fn temp_path(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_os_string();
        name.push(".new");
        PathBuf::from(name)
    }

    fn count_lf(bytes: &[u8]) -> usize {
        bytes.iter().filter(|&&byte| byte == b'\n').count()
    }

    fn count_crlf(bytes: &[u8]) -> usize {
        bytes.windows(2).filter(|pair| *pair == b"\r\n").count()
    }

    fn rate_line(rate: u32) -> String {
        format!("        <g_refresh_rate>{rate}</g_refresh_rate>\n")
    }

    fn base_row(width: u32, height: u32) -> String {
        format!("        <resolution><width>{width}</width><height>{height}</height><refresh_rate>60</refresh_rate></resolution>\n")
    }

    fn auto_row(width: u32, height: u32) -> String {
        format!("        <resolution auto=\"1\"><width>{width}</width><height>{height}</height><refresh_rate>60</refresh_rate></resolution>\n")
    }

    /// Settings document with the given rates and already formatted row text.
    fn table(rates: &[u32], rows: &str) -> String {
        let mut text = String::from(
            "<?xml version='1.0' encoding='utf-8'?>\n<vdd_settings>\n    <monitors>\n        <count>1</count>\n    </monitors>\n    <global>\n",
        );
        for rate in rates {
            text.push_str(&rate_line(*rate));
        }
        text.push_str("    </global>\n    <resolutions>\n");
        text.push_str(rows);
        text.push_str("    </resolutions>\n</vdd_settings>\n");
        text
    }

    const RATES5: [u32; 5] = [30, 60, 90, 120, 144];

    fn rates5_table(rows: &str) -> String {
        table(&RATES5, rows)
    }

    fn seventeen_base_rows() -> String {
        (0..17)
            .map(|index| base_row(1000 + index, 500 + index))
            .collect::<Vec<_>>()
            .join("")
    }

    fn eighteen_base_rows() -> String {
        (0..18)
            .map(|index| base_row(1000 + index, 500 + index))
            .collect::<Vec<_>>()
            .join("")
    }

    /// The short document used by the Python oracle as T1.
    fn t1() -> String {
        table(
            &[60, 120],
            "        <resolution><width>1920</width><height>1080</height><refresh_rate>60</refresh_rate></resolution>\n",
        )
    }

    /// The 12-row, 5-rate table of the real settings file (11 user rows + one auto row).
    fn real_world_table() -> String {
        let sizes = [
            (1280, 720),
            (1600, 900),
            (1920, 1080),
            (1920, 1200),
            (2160, 1080),
            (2400, 1080),
            (2560, 1440),
            (2560, 1600),
            (3200, 1440),
            (3200, 2136),
            (3840, 2160),
        ];
        let mut rows: String = sizes
            .iter()
            .map(|&(width, height)| base_row(width, height))
            .collect();
        rows.push_str(&auto_row(2560, 1700));
        rates5_table(&rows)
    }

    fn changed(text: &str) -> SetCountEdit {
        SetCountEdit::Changed(text.to_owned())
    }

    #[test]
    fn constants_match_the_python_reference() {
        assert_eq!(MAX_TARGET_MODES, 90);
        assert_eq!(DEFAULT_HZ, 60);
        assert_eq!(
            DEFAULT_SETTINGS_PATH,
            r"C:\VirtualDisplayDriver\vdd_settings.xml"
        );
        assert_eq!(default_settings_path(), Path::new(DEFAULT_SETTINGS_PATH));
        assert_eq!(
            default_settings_path().to_string_lossy(),
            DEFAULT_SETTINGS_PATH
        );
    }

    #[test]
    fn declared_modes_text_dedups_and_sorts() {
        let text = "<resolution><width>1920</width><height>1080</height></resolution><resolution><width>1920</width><height>1080</height></resolution>";
        assert_eq!(
            declared_modes_text(text),
            (Some(vec![(1920, 1080)]), Some(vec![]))
        );
    }

    #[test]
    fn declared_modes_text_reads_whitespace_and_sorts_rates() {
        let text = "<resolution><width> 1920 </width><height>\n1080\n</height></resolution><resolution><width>800</width><height>600</height></resolution><g_refresh_rate>75</g_refresh_rate><g_refresh_rate> 60 </g_refresh_rate><g_refresh_rate>75</g_refresh_rate>";
        assert_eq!(
            declared_modes_text(text),
            (Some(vec![(800, 600), (1920, 1080)]), Some(vec![60, 75]))
        );
    }

    #[test]
    fn declared_modes_text_requires_complete_rows() {
        let height_only =
            "<resolution><height>1080</height></resolution><g_refresh_rate>75</g_refresh_rate>";
        let width_only = "<resolution><width>1920</width></resolution>";
        let rates_only = "<g_refresh_rate>60</g_refresh_rate>";
        assert_eq!(declared_modes_text(height_only), (None, None));
        assert_eq!(declared_modes_text(width_only), (None, None));
        assert_eq!(declared_modes_text(rates_only), (None, None));
        assert_eq!(declared_modes_text(""), (None, None));

        // The rate value pattern does not need its closing tag.
        let partial_rate =
            "<resolution><width>1024</width><height>768</height></resolution><g_refresh_rate>75";
        assert_eq!(
            declared_modes_text(partial_rate),
            (Some(vec![(1024, 768)]), Some(vec![75]))
        );

        // An attributed rate tag is neither a value match nor a block match.
        let attributed = r#"<resolution><width>1024</width><height>768</height></resolution><g_refresh_rate a='1'>75</g_refresh_rate>"#;
        assert_eq!(
            declared_modes_text(attributed),
            (Some(vec![(1024, 768)]), Some(vec![]))
        );
    }

    #[test]
    fn real_world_table_is_reported_like_python() {
        let text = real_world_table();
        let expected_sizes = vec![
            (1280, 720),
            (1600, 900),
            (1920, 1080),
            (1920, 1200),
            (2160, 1080),
            (2400, 1080),
            (2560, 1440),
            (2560, 1600),
            (2560, 1700),
            (3200, 1440),
            (3200, 2136),
            (3840, 2160),
        ];
        assert_eq!(
            declared_modes_text(&text),
            (Some(expected_sizes), Some(vec![30, 60, 90, 120, 144]))
        );
        assert_eq!(target_mode_count_text(&text), Some(60));
        assert_eq!(mode_room_text(&text), (6, 5));
        assert_eq!(declared_count_text(&text), Some(1));

        let AddResolution::Added(updated) = add_resolution_text(&text, 1920, 1440, 60) else {
            panic!("expected the row to be added");
        };
        assert_eq!(target_mode_count_text(&updated), Some(65));
        assert_eq!(mode_room_text(&updated), (5, 5));
        assert!(updated.contains("            <resolution auto=\"1\"><width>1920</width><height>1440</height><refresh_rate>60</refresh_rate></resolution>\n    </resolutions>\n"));
        assert_eq!(
            declared_modes_text(&updated).0.map(|sizes| sizes.len()),
            Some(13)
        );
        assert_eq!(
            add_resolution_text(&updated, 1920, 1440, 60),
            AddResolution::AlreadyPresent
        );
        // A higher refresh rate in the request does not dodge the duplicate check.
        assert_eq!(
            add_resolution_text(&updated, 1920, 1440, 120),
            AddResolution::AlreadyPresent
        );
    }

    #[test]
    fn target_mode_count_and_mode_room_match_python_edge_cases() {
        let cases: [(&str, Option<usize>, (usize, usize)); 16] = [
            (
                "<resolutions>\n<resolution><width>1</width><height>2</height></resolution>\n</resolutions>",
                Some(1),
                (89, 1),
            ),
            ("<resolution>A</resolution></resolution>", None, (89, 1)),
            (
                "<resolution><resolution></resolution>\n</resolutions>",
                Some(1),
                (89, 1),
            ),
            (
                "<resolution ><width>1</width></resolution>\n<resolutions/>",
                None,
                (89, 1),
            ),
            (
                "<resolution\n x='1'><width>1</width></resolution></resolutions>",
                Some(1),
                (89, 1),
            ),
            (
                "<resolutionx><width>1</width></resolution></resolutions>",
                Some(0),
                (90, 1),
            ),
            ("<resolutions></resolutions>", Some(0), (90, 1)),
            (
                "<resolutions></resolutions><g_refresh_rate> 60 </g_refresh_rate><g_refresh_rate>120</g_refresh_rate>",
                Some(0),
                (45, 2),
            ),
            (
                "<resolutions></resolutions><g_refresh_rate >60</g_refresh_rate>",
                Some(0),
                (90, 1),
            ),
            (
                "<resolutions></resolutions><g_refresh_rate>60<g_refresh_rate>120</g_refresh_rate>",
                Some(0),
                (90, 1),
            ),
            (
                "<resolutions></resolutions><g_refresh_rate>abc</g_refresh_rate>",
                Some(0),
                (90, 1),
            ),
            (
                "<resolutions></resolutions><g_refresh_rate>\n 60 \n</g_refresh_rate>",
                Some(0),
                (90, 1),
            ),
            (
                r#"<resolutions></resolutions><g_refresh_rate a='1'>60</g_refresh_rate>"#,
                Some(0),
                (90, 1),
            ),
            (
                "<resolutions></resolutions><g_refresh_rate>-60</g_refresh_rate>",
                Some(0),
                (90, 1),
            ),
            (
                "<resolutions></resolutions><g_refresh_rate>60</g_refresh_rate><g_refresh_rate>60</g_refresh_rate>",
                Some(0),
                (45, 2),
            ),
            (
                "<resolutions><resolution><width>1</width></resolution><g_refresh_rate>60</g_refresh_rate>",
                None,
                (89, 1),
            ),
        ];
        for (text, count, room) in cases {
            assert_eq!(target_mode_count_text(text), count, "count of {text:?}");
            assert_eq!(mode_room_text(text), room, "room of {text:?}");
        }
    }

    #[test]
    fn declared_count_text_matches_python_search_semantics() {
        let cases: [(&str, Option<u32>); 18] = [
            ("<monitors><count>2</count></monitors>", Some(2)),
            (
                r#"<monitors version='1'><count> 7 </count></monitors>"#,
                Some(7),
            ),
            ("<monitors><x><count>4</count></x></monitors>", Some(4)),
            ("<monitors></monitors><count>9</count>", Some(9)),
            (
                "<monitors><count>bad</count></monitors><count>5</count>",
                Some(5),
            ),
            ("<monitorss><count>5</count></monitorss>", None),
            ("<monitors_x><count>5</count></monitors_x>", None),
            ("<monitors-1><count>5</count></monitors-1>", Some(5)),
            (
                "<monitors\n  a='b'>\n<count>\n 12 \n</count>\n</monitors>",
                Some(12),
            ),
            (
                "<monitors><count >5</count></monitors><count>6</count>",
                Some(6),
            ),
            (
                "<monitors><count>5</count ></monitors><count>6</count>",
                Some(6),
            ),
            ("<monitors><count>05</count></monitors>", Some(5)),
            ("<monitors><count></count></monitors>", None),
            ("<count>5</count><monitors></monitors>", None),
            ("<monitors/> <count>8</count>", Some(8)),
            ("<monitors", None),
            ("<monitors>", None),
            ("<count>5</count>", None),
        ];
        for (text, expected) in cases {
            assert_eq!(
                declared_count_text(text),
                expected,
                "declared_count_text({text:?})"
            );
        }
    }

    #[test]
    fn set_count_text_matches_python_for_the_same_documents() {
        let cases: [(&str, Option<&str>); 18] = [
            (
                "<monitors><count>2</count></monitors>",
                Some("<monitors><count>9</count></monitors>"),
            ),
            (
                r#"<monitors version='1'><count> 7 </count></monitors>"#,
                Some(r#"<monitors version='1'><count> 9 </count></monitors>"#),
            ),
            (
                "<monitors><x><count>4</count></x></monitors>",
                Some("<monitors><x><count>9</count></x></monitors>"),
            ),
            ("<monitors></monitors><count>9</count>", None),
            (
                "<monitors><count>bad</count></monitors><count>5</count>",
                None,
            ),
            ("<monitorss><count>5</count></monitorss>", None),
            ("<monitors_x><count>5</count></monitors_x>", None),
            ("<monitors-1><count>5</count></monitors-1>", None),
            (
                "<monitors\n  a='b'>\n<count>\n 12 \n</count>\n</monitors>",
                Some("<monitors\n  a='b'>\n<count>\n 9 \n</count>\n</monitors>"),
            ),
            (
                "<monitors><count >5</count></monitors><count>6</count>",
                None,
            ),
            (
                "<monitors><count>5</count ></monitors><count>6</count>",
                None,
            ),
            (
                "<monitors><count>05</count></monitors>",
                Some("<monitors><count>9</count></monitors>"),
            ),
            ("<monitors><count></count></monitors>", None),
            ("<count>5</count><monitors></monitors>", None),
            ("<monitors/> <count>8</count>", None),
            ("<monitors", None),
            ("<monitors>", None),
            ("<count>5</count>", None),
        ];
        for (text, expected) in cases {
            let actual = set_count_text(text, 9);
            match expected {
                Some(updated) => assert_eq!(actual, changed(updated), "set_count_text({text:?})"),
                None => assert_eq!(actual, SetCountEdit::NoMonitors, "set_count_text({text:?})"),
            }
        }
    }

    #[test]
    fn set_count_text_matches_python_special_cases() {
        let cases: [(&str, u32, SetCountEdit); 11] = [
            (
                "<monitors><count>05</count></monitors>",
                5,
                changed("<monitors><count>5</count></monitors>"),
            ),
            (
                "<monitors><count> 05 </count></monitors>",
                5,
                changed("<monitors><count> 5 </count></monitors>"),
            ),
            (
                "<monitors><count>1</count></monitors><monitors><count>2</count></monitors>",
                7,
                changed(
                    "<monitors><count>7</count></monitors><monitors><count>2</count></monitors>",
                ),
            ),
            (
                "<monitors><count>bad</count><count>3</count></monitors>",
                4,
                changed("<monitors><count>bad</count><count>4</count></monitors>"),
            ),
            (
                "<monitors><count>3</count><count>4</count></monitors>",
                4,
                changed("<monitors><count>4</count><count>4</count></monitors>"),
            ),
            (
                "<monitors><count>4</count></monitors>",
                4,
                SetCountEdit::Unchanged,
            ),
            (
                "<monitors><count> 4 </count></monitors>",
                4,
                SetCountEdit::Unchanged,
            ),
            (
                "<monitors><count>4</count></monitors>",
                0,
                changed("<monitors><count>0</count></monitors>"),
            ),
            (
                "<monitors><count>4294967296</count></monitors>",
                1,
                changed("<monitors><count>1</count></monitors>"),
            ),
            ("<monitors><count>4</count>", 3, SetCountEdit::NoMonitors),
            (
                "<monitorsx><count>4</count></monitorsx>",
                3,
                SetCountEdit::NoMonitors,
            ),
        ];
        for (text, n, expected) in cases {
            assert_eq!(
                set_count_text(text, n),
                expected,
                "set_count_text({text:?}, {n})"
            );
        }
    }

    #[test]
    fn duplicate_detection_matches_python() {
        let wrap = |inner: &str| format!("<resolutions>{inner}</resolutions>");
        let present = [
            "<width>1920</width><height>1080</height>",
            "<width> 1920 </width>\n<height>\t1080\n</height>",
            "<width>1920</width> <height>1080</height>",
        ];
        for inner in present {
            assert_eq!(
                add_resolution_text(&wrap(inner), 1920, 1080, 60),
                AddResolution::AlreadyPresent,
                "{inner:?}"
            );
        }
        let absent = [
            "<width>19200</width><height>1080</height>",
            "<width>1920</width><height>10800</height>",
        ];
        for inner in absent {
            let result = add_resolution_text(&wrap(inner), 1920, 1080, 60);
            assert!(
                matches!(result, AddResolution::Added(_)),
                "{inner:?} gave {result:?}"
            );
        }
        // The width and height need not be adjacent when they are separate tags.
        let separated = "<resolutions><width>1920</width><height>1080</height></resolutions>";
        assert_eq!(
            add_resolution_text(separated, 1920, 1080, 60),
            AddResolution::AlreadyPresent
        );
    }

    #[test]
    fn add_resolution_text_inserts_with_python_indentation() {
        let text = t1();
        assert_eq!(mode_room_text(&text), (44, 2));
        assert_eq!(target_mode_count_text(&text), Some(2));
        assert_eq!(declared_count_text(&text), Some(1));

        let AddResolution::Added(updated) = add_resolution_text(&text, 2560, 1440, 60) else {
            panic!("expected Added");
        };
        let expected_tail = "            <resolution auto=\"1\"><width>2560</width><height>1440</height><refresh_rate>60</refresh_rate></resolution>\n    </resolutions>\n</vdd_settings>\n";
        assert!(
            updated.ends_with(expected_tail),
            "unexpected tail in {updated:?}"
        );
        assert_eq!(
            updated.len(),
            text.len() + expected_tail.len() - "    </resolutions>\n</vdd_settings>\n".len()
        );
        // Two rows x two rates.
        assert_eq!(target_mode_count_text(&updated), Some(4));
        assert_eq!(mode_room_text(&updated), (43, 2));
        assert_eq!(
            declared_modes_text(&updated).0,
            Some(vec![(1920, 1080), (2560, 1440)])
        );
        assert_eq!(declared_modes_text(&updated).1, Some(vec![60, 120]));
        assert_eq!(
            add_resolution_text(&updated, 2560, 1440, 60),
            AddResolution::AlreadyPresent
        );
    }

    #[test]
    fn add_resolution_text_evicts_oldest_auto_row_at_the_ceiling() {
        let text = rates5_table(&format!(
            "{}{}",
            seventeen_base_rows(),
            auto_row(1111, 2222)
        ));
        assert_eq!(target_mode_count_text(&text), Some(90));
        assert_eq!(mode_room_text(&text), (0, 5));

        let AddResolution::Added(updated) = add_resolution_text(&text, 3333, 4444, 77) else {
            panic!("expected Added after evicting the auto row");
        };
        assert!(!updated.contains("1111"));
        assert!(!updated.contains("2222"));
        assert!(updated.contains("            <resolution auto=\"1\"><width>3333</width><height>4444</height><refresh_rate>77</refresh_rate></resolution>\n    </resolutions>\n"));
        assert_eq!(target_mode_count_text(&updated), Some(90));
        assert_eq!(mode_room_text(&updated), (0, 5));
        for index in 0..17 {
            assert!(updated.contains(&format!(
                "<width>{}</width><height>{}</height>",
                1000 + index,
                500 + index
            )));
        }
        assert!(
            updated.rfind("<resolution auto=\"1\"><width>3333").unwrap()
                > updated.rfind("<width>1016</width>").unwrap()
        );
    }

    #[test]
    fn add_resolution_text_evicts_auto_rows_one_at_a_time() {
        let text = rates5_table(&format!(
            "{}{}{}",
            seventeen_base_rows(),
            auto_row(1111, 2222),
            auto_row(5555, 6666)
        ));
        assert_eq!(target_mode_count_text(&text), Some(95));
        assert_eq!(mode_room_text(&text), (0, 5));

        let AddResolution::Added(updated) = add_resolution_text(&text, 3333, 4444, 77) else {
            panic!("expected Added after evicting both auto rows");
        };
        assert!(!updated.contains("1111"));
        assert!(!updated.contains("5555"));
        assert!(updated.contains("<width>3333</width><height>4444</height>"));
        assert_eq!(updated.matches("        <resolution><width>").count(), 17);
        assert_eq!(target_mode_count_text(&updated), Some(90));
        assert_eq!(mode_room_text(&updated), (0, 5));
        assert!(updated.contains("            <resolution auto=\"1\"><width>3333</width><height>4444</height><refresh_rate>77</refresh_rate></resolution>\n    </resolutions>\n"));
    }

    #[test]
    fn add_resolution_text_reports_no_room_without_evictable_rows() {
        let full = rates5_table(&eighteen_base_rows());
        assert_eq!(target_mode_count_text(&full), Some(90));
        assert_eq!(mode_room_text(&full), (0, 5));
        assert_eq!(
            add_resolution_text(&full, 3333, 4444, 60),
            AddResolution::NoRoom
        );
        // AlreadyPresent still takes precedence over the full table.
        assert_eq!(
            add_resolution_text(&full, 1000, 500, 60),
            AddResolution::AlreadyPresent
        );

        // 18 user rows plus two auto rows: evicting both still leaves no room.
        let crowded = rates5_table(&format!(
            "{}{}{}",
            eighteen_base_rows(),
            auto_row(1111, 2222),
            auto_row(3333, 4444)
        ));
        assert_eq!(target_mode_count_text(&crowded), Some(100));
        assert_eq!(mode_room_text(&crowded), (0, 5));
        assert_eq!(
            add_resolution_text(&crowded, 5555, 6666, 60),
            AddResolution::NoRoom
        );
    }

    #[test]
    fn add_resolution_text_checks_duplicates_before_the_closing_tag() {
        let no_closer = "<vdd_settings><resolution><width>1920</width><height>1080</height></resolution></vdd_settings>";
        assert_eq!(target_mode_count_text(no_closer), None);
        assert_eq!(mode_room_text(no_closer), (89, 1));
        assert_eq!(
            add_resolution_text(no_closer, 1920, 1080, 60),
            AddResolution::AlreadyPresent
        );
        assert_eq!(
            add_resolution_text(no_closer, 1920, 1200, 60),
            AddResolution::BadXml
        );

        let other = "<vdd_settings><resolutions></vdd_settings>";
        assert_eq!(
            add_resolution_text(other, 1920, 1080, 60),
            AddResolution::BadXml
        );

        let empty = "<resolutions></resolutions>";
        assert_eq!(target_mode_count_text(empty), Some(0));
        assert_eq!(mode_room_text(empty), (90, 1));
        assert_eq!(
            add_resolution_text(empty, 1920, 1080, 60),
            AddResolution::Added(
                "<resolutions>        <resolution auto=\"1\"><width>1920</width><height>1080</height><refresh_rate>60</refresh_rate></resolution>\n    </resolutions>"
                    .to_owned()
            )
        );
    }

    #[test]
    fn rates_fallback_to_one_mode_per_row() {
        let text = "<resolutions>\n<resolution><width>1920</width><height>1080</height></resolution>\n</resolutions>";
        assert_eq!(
            declared_modes_text(text),
            (Some(vec![(1920, 1080)]), Some(vec![]))
        );
        assert_eq!(target_mode_count_text(text), Some(1));
        assert_eq!(mode_room_text(text), (89, 1));

        // Malformed rate blocks do not count either: per stays at one.
        let malformed = "<resolutions></resolutions><g_refresh_rate a='1'>60</g_refresh_rate><g_refresh_rate>-60</g_refresh_rate>";
        assert_eq!(target_mode_count_text(malformed), Some(0));
        assert_eq!(mode_room_text(malformed), (90, 1));
    }

    #[test]
    fn pure_text_does_not_translate_crlf_so_auto_rows_are_not_evicted() {
        let lf = rates5_table(&format!(
            "{}{}",
            seventeen_base_rows(),
            auto_row(1111, 2222)
        ));
        let crlf = lf.replace('\n', "\r\n");
        assert_eq!(mode_room_text(&crlf), (0, 5));
        assert_eq!(target_mode_count_text(&crlf), Some(90));
        // Python's auto-row pattern ends with [ \t]*\n, which CRLF does not satisfy.
        assert_eq!(
            add_resolution_text(&crlf, 3333, 4444, 77),
            AddResolution::NoRoom
        );
        let AddResolution::Added(updated) = add_resolution_text(&lf, 3333, 4444, 77) else {
            panic!("LF text evicts the auto row");
        };
        assert!(!updated.contains('\r'));
    }

    #[test]
    fn unicode_whitespace_is_accepted_like_python() {
        // U+00A0 (NBSP) and U+001C are \s for Python str patterns.
        let text = "<resolution\u{00a0}><width>\u{00a0}1920</width><height>1080</height></resolution>\u{001c}<g_refresh_rate>\u{001c}60</g_refresh_rate></resolutions>";
        assert_eq!(target_mode_count_text(text), Some(1));
        assert_eq!(mode_room_text(text), (89, 1));
        assert_eq!(
            declared_modes_text(text),
            (Some(vec![(1920, 1080)]), Some(vec![60]))
        );
    }

    #[test]
    fn fresh_file_roundtrip_through_add_resolution() {
        let dir = TempDir::new("roundtrip");
        let path = dir.file("vdd_settings.xml");
        write_bytes(&path, t1().as_bytes());

        assert_eq!(
            declared_modes(&path),
            (Some(vec![(1920, 1080)]), Some(vec![60, 120]))
        );
        assert_eq!(target_mode_count(&path), Some(2));
        assert_eq!(mode_room(&path), (44, 2));
        assert_eq!(declared_count(&path), Some(1));

        assert_eq!(
            add_resolution_file(&path, 2560, 1440, 60),
            AddFileOutcome::Added
        );
        assert_eq!(add_resolution(&path, 2560, 1440, 60), Some(false));
        assert_eq!(
            add_resolution_file(&path, 2560, 1440, 60),
            AddFileOutcome::AlreadyPresent
        );
        assert!(!temp_path(&path).exists());

        let bytes = read_bytes(&path);
        assert_eq!(count_lf(&bytes), 14);
        assert_eq!(count_crlf(&bytes), 14);
        let text = read_string(&path);
        assert!(
            text.contains("    <resolutions>\r\n        <resolution><width>1920</width><height>1080</height><refresh_rate>60</refresh_rate></resolution>\r\n            <resolution auto=\"1\"><width>2560</width><height>1440</height><refresh_rate>60</refresh_rate></resolution>\r\n    </resolutions>\r\n</vdd_settings>\r\n"),
            "unexpected document: {text:?}"
        );
        assert_eq!(target_mode_count(&path), Some(4));
        assert_eq!(mode_room(&path), (43, 2));
        assert_eq!(
            declared_modes(&path).0,
            Some(vec![(1920, 1080), (2560, 1440)])
        );
        assert_eq!(declared_modes(&path).1, Some(vec![60, 120]));
        assert_eq!(declared_count(&path), Some(1));

        assert_eq!(set_count(&path, 5), Some(true));
        assert_eq!(declared_count(&path), Some(5));
        let bytes = read_bytes(&path);
        assert_eq!(count_lf(&bytes), 14);
        assert_eq!(count_crlf(&bytes), 14);
        assert!(read_string(&path).contains("<count>5</count>"));
        assert!(!temp_path(&path).exists());
        assert_eq!(set_count_file(&path, 5), SetCountOutcome::Unchanged);
        assert_eq!(set_count(&path, 5), Some(false));
        assert_eq!(set_count(&path, 0), Some(true));
        assert_eq!(declared_count(&path), Some(0));
        assert!(read_string(&path).contains("<count>0</count>"));
    }

    #[test]
    fn crlf_file_normalisation_allows_auto_eviction() {
        let dir = TempDir::new("crlf_evict");
        let path = dir.file("vdd_settings.xml");
        let lf = rates5_table(&format!(
            "{}{}",
            seventeen_base_rows(),
            auto_row(1111, 2222)
        ));
        write_bytes(&path, lf.replace('\n', "\r\n").as_bytes());

        assert_eq!(target_mode_count(&path), Some(90));
        assert_eq!(mode_room(&path), (0, 5));
        assert_eq!(declared_modes(&path).0.map(|sizes| sizes.len()), Some(18));
        assert!(declared_modes(&path).0.unwrap().contains(&(1111, 2222)));

        assert_eq!(add_resolution(&path, 3333, 4444, 77), Some(true));
        let bytes = read_bytes(&path);
        assert!(count_lf(&bytes) > 0);
        assert_eq!(count_lf(&bytes), count_crlf(&bytes));
        let text = read_string(&path);
        assert!(!text.contains("1111"));
        assert!(!text.contains("2222"));
        assert!(text.contains("            <resolution auto=\"1\"><width>3333</width><height>4444</height><refresh_rate>77</refresh_rate></resolution>\r\n    </resolutions>\r\n</vdd_settings>\r\n"));
        assert_eq!(target_mode_count(&path), Some(90));
        assert_eq!(mode_room(&path), (0, 5));
        let sizes = declared_modes(&path).0.unwrap();
        assert_eq!(sizes.len(), 18);
        assert!(sizes.contains(&(3333, 4444)));
        assert!(!sizes.contains(&(1111, 2222)));
        assert!(!temp_path(&path).exists());
    }

    #[test]
    fn no_room_outcomes_leave_the_file_untouched() {
        let dir = TempDir::new("noroom");
        let path = dir.file("vdd_settings.xml");
        let original = rates5_table(&eighteen_base_rows());
        write_bytes(&path, original.as_bytes());

        assert_eq!(
            add_resolution_file(&path, 3333, 4444, 60),
            AddFileOutcome::NoRoom
        );
        assert_eq!(add_resolution(&path, 3333, 4444, 60), None);
        assert_eq!(read_bytes(&path), original.as_bytes());
        assert!(!temp_path(&path).exists());

        let crowded = rates5_table(&format!(
            "{}{}{}",
            eighteen_base_rows(),
            auto_row(1111, 2222),
            auto_row(3333, 4444)
        ));
        write_bytes(&path, crowded.as_bytes());
        assert_eq!(
            add_resolution_file(&path, 5555, 6666, 60),
            AddFileOutcome::NoRoom
        );
        assert_eq!(add_resolution(&path, 5555, 6666, 60), None);
        assert_eq!(read_bytes(&path), crowded.as_bytes());
        assert!(!temp_path(&path).exists());
        assert_eq!(declared_modes(&path).0.map(|sizes| sizes.len()), Some(20));
        assert_eq!(declared_count(&path), Some(1));
    }

    #[test]
    fn missing_bad_xml_and_directory_paths_are_classified() {
        let dir = TempDir::new("missing");
        let missing = dir.file("nope.xml");
        assert_eq!(declared_modes(&missing), (None, None));
        assert_eq!(target_mode_count(&missing), None);
        assert_eq!(mode_room(&missing), (0, 1));
        assert_eq!(declared_count(&missing), None);
        assert_eq!(add_resolution(&missing, 1920, 1080, 60), None);
        assert_eq!(
            add_resolution_file(&missing, 1920, 1080, 60),
            AddFileOutcome::Missing
        );
        assert_eq!(set_count(&missing, 1), None);
        assert_eq!(set_count_file(&missing, 1), SetCountOutcome::Missing);
        assert!(!missing.exists());

        // A directory is not a settings file.
        assert_eq!(
            add_resolution_file(&dir.path, 1920, 1080, 60),
            AddFileOutcome::Missing
        );
        assert_eq!(set_count_file(&dir.path, 1), SetCountOutcome::Missing);
        assert_eq!(declared_modes(&dir.path), (None, None));
        assert_eq!(mode_room(&dir.path), (0, 1));

        let bad = dir.file("bad.xml");
        write_bytes(&bad, b"<vdd_settings><resolutions></vdd_settings>");
        assert_eq!(
            add_resolution_file(&bad, 1920, 1080, 60),
            AddFileOutcome::BadXml
        );
        assert_eq!(add_resolution(&bad, 1920, 1080, 60), None);
        assert_eq!(set_count_file(&bad, 1), SetCountOutcome::BadXml);
        assert_eq!(set_count(&bad, 1), None);
        assert_eq!(
            read_string(&bad),
            "<vdd_settings><resolutions></vdd_settings>"
        );
        assert!(!temp_path(&bad).exists());
    }

    #[test]
    fn io_errors_are_reported_and_leave_the_original_untouched() {
        let dir = TempDir::new("io");
        let path = dir.file("vdd_settings.xml");
        write_bytes(&path, t1().as_bytes());
        // A directory where the temporary file should be written makes fs::write fail.
        let blocker = temp_path(&path);
        fs::create_dir(&blocker).expect("create blocking directory");

        match add_resolution_file(&path, 2560, 1440, 60) {
            AddFileOutcome::Io(message) => assert!(!message.is_empty()),
            other => panic!("expected Io for add_resolution_file, got {other:?}"),
        }
        assert_eq!(add_resolution(&path, 2560, 1440, 60), None);
        match set_count_file(&path, 7) {
            SetCountOutcome::Io(message) => assert!(!message.is_empty()),
            other => panic!("expected Io for set_count_file, got {other:?}"),
        }
        assert_eq!(set_count(&path, 7), None);
        assert_eq!(read_bytes(&path), t1().as_bytes());
        assert_eq!(declared_count(&path), Some(1));

        // Once the obstacle is gone the same edits succeed.
        fs::remove_dir(&blocker).expect("remove blocking directory");
        assert_eq!(
            add_resolution_file(&path, 2560, 1440, 60),
            AddFileOutcome::Added
        );
        assert_eq!(set_count(&path, 7), Some(true));
        assert_eq!(declared_count(&path), Some(7));
        assert!(!temp_path(&path).exists());
    }

    #[test]
    fn set_count_file_roundtrip_and_outcomes() {
        let dir = TempDir::new("count");
        let path = dir.file("vdd_settings.xml");
        let text = "<?xml version='1.0'?>\n<vdd_settings>\n    <monitors>\n        <count>1</count>\n    </monitors>\n</vdd_settings>\n";
        write_bytes(&path, text.as_bytes());

        assert_eq!(declared_count(&path), Some(1));
        assert_eq!(set_count(&path, 3), Some(true));
        let bytes = read_bytes(&path);
        assert_eq!(count_lf(&bytes), 6);
        assert_eq!(count_crlf(&bytes), 6);
        assert_eq!(
            read_string(&path),
            "<?xml version='1.0'?>\r\n<vdd_settings>\r\n    <monitors>\r\n        <count>3</count>\r\n    </monitors>\r\n</vdd_settings>\r\n"
        );
        assert_eq!(declared_count(&path), Some(3));
        assert_eq!(set_count_file(&path, 3), SetCountOutcome::Unchanged);
        assert_eq!(set_count(&path, 3), Some(false));
        assert_eq!(count_lf(&read_bytes(&path)), 6);
        assert_eq!(set_count(&path, 0), Some(true));
        assert_eq!(declared_count(&path), Some(0));
        assert!(read_string(&path).contains("<count>0</count>"));
        assert!(!temp_path(&path).exists());

        // Whitespace around the number is preserved; only the digits change.
        let spaced = dir.file("spaced.xml");
        write_bytes(&spaced, b"<monitors><count> 7 </count></monitors>");
        assert_eq!(set_count_file(&spaced, 9), SetCountOutcome::Changed);
        assert_eq!(
            read_string(&spaced),
            "<monitors><count> 9 </count></monitors>"
        );
        assert_eq!(set_count_file(&spaced, 9), SetCountOutcome::Unchanged);
        assert_eq!(set_count(&spaced, 9), Some(false));

        // Without a complete monitor block the outcome is BadXml and the file is untouched.
        let none = dir.file("none.xml");
        write_bytes(&none, b"<monitors><count>2</count>");
        assert_eq!(set_count_file(&none, 9), SetCountOutcome::BadXml);
        assert_eq!(set_count(&none, 9), None);
        assert_eq!(read_string(&none), "<monitors><count>2</count>");
        assert!(!temp_path(&none).exists());
    }

    #[test]
    fn reading_normalises_lone_cr_and_replaces_invalid_utf8() {
        let dir = TempDir::new("normalise");
        let cr_path = dir.file("cr.xml");
        let cr = rates5_table(&format!(
            "{}{}",
            seventeen_base_rows(),
            auto_row(1111, 2222)
        ))
        .replace('\n', "\r");
        write_bytes(&cr_path, cr.as_bytes());
        assert_eq!(
            declared_modes(&cr_path).0.map(|sizes| sizes.len()),
            Some(18)
        );
        assert!(declared_modes(&cr_path).0.unwrap().contains(&(1111, 2222)));
        assert_eq!(target_mode_count(&cr_path), Some(90));
        assert_eq!(add_resolution(&cr_path, 3333, 4444, 77), Some(true));
        let text = read_string(&cr_path);
        assert!(!text.contains("1111"));
        assert!(text.contains("<width>3333</width><height>4444</height>"));
        assert_eq!(count_lf(text.as_bytes()), count_crlf(text.as_bytes()));
        assert!(!text.contains("\r\r"));

        let lossy = dir.file("lossy.xml");
        let mut bytes = b"<!-- \xff -->\n".to_vec();
        bytes.extend_from_slice(t1().as_bytes());
        write_bytes(&lossy, &bytes);
        assert_eq!(
            declared_modes(&lossy),
            (Some(vec![(1920, 1080)]), Some(vec![60, 120]))
        );
        assert_eq!(declared_count(&lossy), Some(1));
        assert_eq!(
            add_resolution_file(&lossy, 2560, 1440, 60),
            AddFileOutcome::Added
        );
        let written = read_bytes(&lossy);
        assert!(!written.contains(&0xff));
        let written_text = String::from_utf8(written).expect("output is valid utf-8");
        assert!(written_text.starts_with("<!-- \u{fffd} -->\r\n"));
        assert_eq!(target_mode_count(&lossy), Some(4));
    }
}
