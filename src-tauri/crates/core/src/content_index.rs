//! Local full-text index for document bodies.
//!
//! Indexed bodies live in their own SQLite database backed by an FTS5
//! `trigram` table so substring queries (including CJK and code identifiers)
//! work without the operating system's search service. Text is normalized
//! once at index time and every query uses the same normalization, which
//! keeps case folding and whitespace collapsing consistent across platforms.

use flate2::read::DeflateDecoder;
use rusqlite::{params, Connection, TransactionBehavior};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;

/// Largest plain-text source file read into the index.
pub const MAX_TEXT_SOURCE_BYTES: u64 = 1024 * 1024;
/// Largest rich document (pdf / office zip) read into the index.
pub const MAX_RICH_SOURCE_BYTES: u64 = 32 * 1024 * 1024;
/// Upper bound of normalized body text kept per document. Longer documents
/// are indexed up to this many bytes.
pub const MAX_INDEXED_TEXT_BYTES: usize = 256 * 1024;
/// Bumped whenever the stored FTS layout changes; a mismatch clears the
/// derived content tables so the next full pass rebuilds them.
const SCHEMA_VERSION: &str = "3";

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "rst", "log", "csv", "tsv", "rs", "js", "jsx", "mjs", "cjs", "ts",
    "tsx", "py", "swift", "go", "c", "h", "cc", "cpp", "hpp", "java", "kt", "sh", "bash", "zsh",
    "ps1", "json", "toml", "yaml", "yml", "xml", "html", "htm", "css", "scss", "less", "sql",
    "ini", "cfg", "conf", "tex", "vue", "svelte",
];
const ZIP_OFFICE_EXTENSIONS: &[&str] = &["docx", "xlsx", "pptx", "odt", "epub"];
const RTF_EXTENSION: &str = "rtf";
const PDF_EXTENSION: &str = "pdf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Text,
    ZipOffice,
    Rtf,
    Pdf,
}

pub fn source_kind(path: &Path) -> Option<SourceKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if TEXT_EXTENSIONS.contains(&extension.as_str()) {
        return Some(SourceKind::Text);
    }
    if ZIP_OFFICE_EXTENSIONS.contains(&extension.as_str()) {
        return Some(SourceKind::ZipOffice);
    }
    if extension == RTF_EXTENSION {
        return Some(SourceKind::Rtf);
    }
    if extension == PDF_EXTENSION {
        return Some(SourceKind::Pdf);
    }
    None
}

pub fn is_indexable(path: &Path) -> bool {
    source_kind(path).is_some()
}

fn truncate_at_char_boundary(text: &mut String, max_bytes: usize) {
    if text.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

/// Folds case and collapses whitespace, matching the recheck rule used by the
/// existing document search: a multi-word query is compared against the body
/// with every whitespace run collapsed to a single space.
pub fn normalize_body(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len().min(MAX_INDEXED_TEXT_BYTES));
    for (index, token) in text.split_whitespace().enumerate() {
        if index > 0 {
            normalized.push(' ');
        }
        normalized.push_str(token);
    }
    let mut lowered = normalized.to_lowercase();
    truncate_at_char_boundary(&mut lowered, MAX_INDEXED_TEXT_BYTES);
    lowered
}

fn decode_text_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .filter_map(|pair| match pair {
                [low, high] => Some(u16::from_le_bytes([*low, *high])),
                _ => None,
            })
            .collect();
        return String::from_utf16(&units).ok();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .filter_map(|pair| match pair {
                [high, low] => Some(u16::from_be_bytes([*high, *low])),
                _ => None,
            })
            .collect();
        return String::from_utf16(&units).ok();
    }
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

fn read_text_source(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_TEXT_SOURCE_BYTES {
        return None;
    }
    decode_text_bytes(&bytes)
}

fn xml_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        rest = &rest[position..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..end];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                if let Ok(value) = u32::from_str_radix(&entity[2..], 16) {
                    if let Some(character) = char::from_u32(value) {
                        out.push(character);
                    }
                }
            }
            _ if entity.starts_with('#') => {
                if let Ok(value) = entity[1..].parse::<u32>() {
                    if let Some(character) = char::from_u32(value) {
                        out.push(character);
                    }
                }
            }
            _ => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Extracts text nodes from simple XML documents (docx / pptx / odt / xlsx).
/// `only_text_nodes` restricts extraction to the contents of `<...:t>` / `<t>`
/// elements, which is what shared strings and worksheet cells need.
fn xml_text(xml: &str, only_text_nodes: bool) -> String {
    let mut out = String::new();
    let bytes = xml.as_bytes();
    let mut cursor = 0usize;
    let mut in_text_node = false;
    while cursor < bytes.len() {
        if bytes[cursor] == b'<' {
            let Some(relative_end) = xml[cursor..].find('>') else {
                break;
            };
            let end = cursor + relative_end;
            let tag = &xml[cursor + 1..end];
            let closing = tag.starts_with('/');
            let name = tag
                .trim_start_matches('/')
                .split(|character: char| character.is_whitespace() || character == '/')
                .next()
                .unwrap_or_default();
            if only_text_nodes {
                let is_text = name == "t" || name.ends_with(":t") || name == "is";
                if is_text && !closing && !tag.ends_with('/') {
                    in_text_node = true;
                } else if is_text && closing {
                    in_text_node = false;
                    out.push(' ');
                }
            } else if name.ends_with(":p") || name == "p" || name == "text:p" {
                out.push(' ');
            }
            cursor = end + 1;
            continue;
        }
        let next_tag = xml[cursor..]
            .find('<')
            .map(|offset| cursor + offset)
            .unwrap_or(bytes.len());
        let text = &xml[cursor..next_tag];
        if !only_text_nodes || in_text_node {
            out.push_str(&xml_unescape(text));
        }
        cursor = next_tag;
    }
    out
}

struct ZipEntry {
    name: String,
    method: u16,
    compressed_size: u64,
    uncompressed_size: u64,
    local_offset: u64,
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes([
        *bytes.get(offset)?,
        *bytes.get(offset + 1)?,
    ]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *bytes.get(offset)?,
        *bytes.get(offset + 1)?,
        *bytes.get(offset + 2)?,
        *bytes.get(offset + 3)?,
    ]))
}

fn zip_entries(bytes: &[u8]) -> Option<Vec<ZipEntry>> {
    let search_start = bytes.len().saturating_sub(65_557);
    let eocd = (search_start..bytes.len().saturating_sub(21))
        .rev()
        .find(|&offset| read_u32(bytes, offset) == Some(0x0605_4b50))?;
    let total = read_u16(bytes, eocd + 10)? as usize;
    let directory_offset = read_u32(bytes, eocd + 16)? as usize;
    let mut cursor = directory_offset;
    let mut entries = Vec::with_capacity(total.min(4096));
    for _ in 0..total {
        if read_u32(bytes, cursor) != Some(0x0201_4b50) {
            return None;
        }
        let method = read_u16(bytes, cursor + 10)?;
        let compressed_size = read_u32(bytes, cursor + 20)? as u64;
        let uncompressed_size = read_u32(bytes, cursor + 24)? as u64;
        let name_len = read_u16(bytes, cursor + 28)? as usize;
        let extra_len = read_u16(bytes, cursor + 30)? as usize;
        let comment_len = read_u16(bytes, cursor + 32)? as usize;
        let local_offset = read_u32(bytes, cursor + 42)? as u64;
        let name_bytes = bytes.get(cursor + 46..cursor + 46 + name_len)?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        if compressed_size == u32::MAX as u64 || uncompressed_size == u32::MAX as u64 {
            return None;
        }
        entries.push(ZipEntry {
            name,
            method,
            compressed_size,
            uncompressed_size,
            local_offset,
        });
        cursor += 46 + name_len + extra_len + comment_len;
    }
    Some(entries)
}

fn zip_member(bytes: &[u8], entry: &ZipEntry, limit: usize) -> Option<Vec<u8>> {
    if entry.uncompressed_size > limit as u64 {
        return None;
    }
    let offset = usize::try_from(entry.local_offset).ok()?;
    if read_u32(bytes, offset) != Some(0x0403_4b50) {
        return None;
    }
    let name_len = read_u16(bytes, offset + 26)? as usize;
    let extra_len = read_u16(bytes, offset + 28)? as usize;
    let data_start = offset + 30 + name_len + extra_len;
    let data_end = data_start.checked_add(usize::try_from(entry.compressed_size).ok()?)?;
    let compressed = bytes.get(data_start..data_end)?;
    match entry.method {
        0 => Some(compressed.to_vec()),
        8 => {
            let mut decoder = DeflateDecoder::new(compressed);
            let mut output = Vec::with_capacity(entry.uncompressed_size as usize);
            decoder
                .by_ref()
                .take(limit as u64 + 1)
                .read_to_end(&mut output)
                .ok()?;
            if output.len() > limit {
                return None;
            }
            Some(output)
        }
        _ => None,
    }
}

fn zip_office_text(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_RICH_SOURCE_BYTES {
        return None;
    }
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let bytes = std::fs::read(path).ok()?;
    let entries = zip_entries(&bytes)?;
    let mut combined = String::new();
    for entry in entries {
        let (selected, only_text_nodes) = match extension.as_str() {
            "docx" => (
                entry.name == "word/document.xml"
                    || entry.name == "word/footnotes.xml"
                    || entry.name == "word/endnotes.xml"
                    || entry.name == "word/comments.xml"
                    || (entry.name.starts_with("word/header") && entry.name.ends_with(".xml"))
                    || (entry.name.starts_with("word/footer") && entry.name.ends_with(".xml")),
                false,
            ),
            "xlsx" => (
                entry.name == "xl/sharedStrings.xml"
                    || (entry.name.starts_with("xl/worksheets/sheet")
                        && entry.name.ends_with(".xml")),
                true,
            ),
            "pptx" => (
                (entry.name.starts_with("ppt/slides/slide")
                    || entry.name.starts_with("ppt/notesSlides/notesSlide"))
                    && entry.name.ends_with(".xml"),
                false,
            ),
            "odt" => (entry.name == "content.xml", false),
            "epub" => {
                let lower = entry.name.to_ascii_lowercase();
                let selected = !lower.starts_with("meta-inf/")
                    && (lower.ends_with(".xhtml")
                        || lower.ends_with(".html")
                        || lower.ends_with(".htm"));
                (selected, false)
            }
            _ => (false, false),
        };
        if !selected {
            continue;
        }
        let Some(raw) = zip_member(&bytes, &entry, MAX_INDEXED_TEXT_BYTES * 8) else {
            continue;
        };
        let xml = String::from_utf8_lossy(&raw);
        combined.push_str(&xml_text(&xml, only_text_nodes));
        combined.push(' ');
        if combined.len() > MAX_INDEXED_TEXT_BYTES * 8 {
            break;
        }
    }
    Some(combined)
}

fn decode_cp1252_byte(byte: u8) -> char {
    match byte {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        other => other as char,
    }
}

fn is_skipped_rtf_destination(word: &str) -> bool {
    matches!(
        word,
        "fonttbl"
            | "colortbl"
            | "stylesheet"
            | "info"
            | "pict"
            | "object"
            | "datastore"
            | "listtable"
            | "listoverridetable"
            | "revtbl"
            | "rsidtbl"
            | "mmathPr"
            | "xmlnstbl"
            | "themedata"
            | "colorschememapping"
            | "latentstyles"
            | "filetbl"
            | "operator"
            | "generator"
    )
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn parse_rtf_text(bytes: &[u8]) -> String {
    let max_output = MAX_INDEXED_TEXT_BYTES * 2;
    let mut out = String::with_capacity(bytes.len().min(MAX_INDEXED_TEXT_BYTES));
    let mut stack: Vec<(bool, usize)> = vec![(false, 1)];
    let mut cursor = 0usize;
    let mut skip_fallback = 0usize;
    let mut pending_ignorable = false;
    let mut at_group_start = false;
    while cursor < bytes.len() && out.len() < max_output {
        let byte = bytes[cursor];
        match byte {
            b'{' => {
                let current = *stack.last().unwrap_or(&(false, 1));
                if stack.len() < 256 {
                    stack.push(current);
                }
                cursor += 1;
                pending_ignorable = false;
                at_group_start = true;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                cursor += 1;
                pending_ignorable = false;
                at_group_start = false;
            }
            b'\\' => {
                cursor += 1;
                let Some(&next) = bytes.get(cursor) else {
                    break;
                };
                match next {
                    b'\\' | b'{' | b'}' => {
                        cursor += 1;
                        at_group_start = false;
                        if skip_fallback > 0 {
                            skip_fallback -= 1;
                        } else if !stack.last().is_some_and(|frame| frame.0) {
                            out.push(next as char);
                        }
                    }
                    b'*' => {
                        cursor += 1;
                        if at_group_start {
                            if let Some(frame) = stack.last_mut() {
                                frame.0 = true;
                            }
                            pending_ignorable = true;
                        }
                        at_group_start = false;
                    }
                    b'\'' => {
                        cursor += 1;
                        at_group_start = false;
                        let (Some(&hi), Some(&lo)) = (bytes.get(cursor), bytes.get(cursor + 1))
                        else {
                            continue;
                        };
                        if let (Some(hi_val), Some(lo_val)) = (hex_digit(hi), hex_digit(lo)) {
                            cursor += 2;
                            if skip_fallback > 0 {
                                skip_fallback -= 1;
                            } else if !stack.last().is_some_and(|frame| frame.0) {
                                out.push(decode_cp1252_byte((hi_val << 4) | lo_val));
                            }
                        }
                    }
                    b'~' => {
                        cursor += 1;
                        at_group_start = false;
                        if !stack.last().is_some_and(|frame| frame.0) {
                            out.push(' ');
                        }
                    }
                    b'_' => {
                        cursor += 1;
                        at_group_start = false;
                        if !stack.last().is_some_and(|frame| frame.0) {
                            out.push('-');
                        }
                    }
                    b'\r' | b'\n' => {
                        cursor += 1;
                        at_group_start = false;
                        if !stack.last().is_some_and(|frame| frame.0) {
                            out.push(' ');
                        }
                    }
                    b'a'..=b'z' | b'A'..=b'Z' => {
                        let word_start = cursor;
                        while cursor < bytes.len() && bytes[cursor].is_ascii_alphabetic() {
                            cursor += 1;
                        }
                        let word = std::str::from_utf8(&bytes[word_start..cursor]).unwrap_or("");
                        let param_start = cursor;
                        if bytes.get(cursor) == Some(&b'-') {
                            cursor += 1;
                        }
                        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                            cursor += 1;
                        }
                        let param = if cursor > param_start {
                            std::str::from_utf8(&bytes[param_start..cursor])
                                .ok()
                                .and_then(|text| text.parse::<i32>().ok())
                        } else {
                            None
                        };
                        if bytes.get(cursor) == Some(&b' ') {
                            cursor += 1;
                        }
                        if (at_group_start || pending_ignorable) && is_skipped_rtf_destination(word)
                        {
                            if let Some(frame) = stack.last_mut() {
                                frame.0 = true;
                            }
                        }
                        at_group_start = false;
                        pending_ignorable = false;
                        if word == "uc" {
                            if let Some(value) = param {
                                if let Some(frame) = stack.last_mut() {
                                    frame.1 = value.max(0) as usize;
                                }
                            }
                        } else if word == "u" {
                            if let Some(value) = param {
                                let code = (value as i16) as u16 as u32;
                                if !stack.last().is_some_and(|frame| frame.0) {
                                    if let Some(character) = char::from_u32(code) {
                                        out.push(character);
                                    }
                                }
                                skip_fallback = stack.last().map(|frame| frame.1).unwrap_or(1);
                            }
                        } else if matches!(
                            word,
                            "par" | "line" | "tab" | "row" | "cell" | "sect" | "page"
                        ) && !stack.last().is_some_and(|frame| frame.0)
                        {
                            out.push(' ');
                        }
                    }
                    _ => {
                        cursor += 1;
                        at_group_start = false;
                    }
                }
            }
            b'\r' | b'\n' => {
                cursor += 1;
            }
            other => {
                cursor += 1;
                at_group_start = false;
                if skip_fallback > 0 {
                    skip_fallback -= 1;
                } else if !stack.last().is_some_and(|frame| frame.0) {
                    out.push(other as char);
                }
            }
        }
    }
    out
}

fn rtf_text(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_RICH_SOURCE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if !bytes.starts_with(b"{\\rtf") {
        return None;
    }
    Some(parse_rtf_text(&bytes))
}

/// Extracts normalized body text for the formats handled in the core crate.
/// PDF extraction lives in the platform layer; callers dispatch on
/// [`SourceKind::Pdf`].
pub fn extract_text(path: &Path) -> Option<String> {
    match source_kind(path)? {
        SourceKind::Text => {
            let text = read_text_source(path)?;
            Some(normalize_body(&text))
        }
        SourceKind::ZipOffice => {
            let text = zip_office_text(path)?;
            Some(normalize_body(&text))
        }
        SourceKind::Rtf => {
            let text = rtf_text(path)?;
            Some(normalize_body(&text))
        }
        SourceKind::Pdf => None,
    }
}

/// Stable identifier for the searched scopes, stored next to the index so a
/// query can tell whether the index was built for the current roots.
pub fn scope_signature(scopes: &[std::path::PathBuf]) -> String {
    scopes
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\u{1f}")
}

fn like_escape(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len());
    for character in query.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Encodes unique one- and two-character non-space substrings into strictly
/// alphanumeric FTS5 tokens so every 1- or 2-character query (ASCII, CJK,
/// digits, punctuation, or mixed) hits the inverted index instead of falling
/// back to a full-table `LIKE` scan.
struct ShortTokenScratch {
    ascii_uni: [u64; 2],
    ascii_bi: Vec<u8>,
    other_uni: HashSet<u32>,
    other_bi: HashSet<u64>,
    tokens: String,
}

impl Default for ShortTokenScratch {
    fn default() -> Self {
        Self {
            ascii_uni: [0; 2],
            ascii_bi: vec![0; 128 * 128 / 8],
            other_uni: HashSet::new(),
            other_bi: HashSet::new(),
            tokens: String::new(),
        }
    }
}

impl ShortTokenScratch {
    fn encode_into(&mut self, normalized: &str) -> &str {
        self.ascii_uni = [0; 2];
        self.ascii_bi.fill(0);
        self.other_uni.clear();
        self.other_bi.clear();
        self.tokens.clear();
        let mut previous: Option<char> = None;
        for current in normalized.chars() {
            if current == ' ' {
                previous = None;
                continue;
            }
            if current.is_ascii() {
                let code = current as usize;
                let word = code / 64;
                let bit = 1u64 << (code % 64);
                if (self.ascii_uni[word] & bit) == 0 {
                    self.ascii_uni[word] |= bit;
                    push_uni_token(&mut self.tokens, current);
                }
            } else if self.other_uni.insert(current as u32) {
                push_uni_token(&mut self.tokens, current);
            }
            if let Some(prev) = previous {
                if prev.is_ascii() && current.is_ascii() {
                    let pair = (prev as usize) * 128 + (current as usize);
                    let byte_index = pair / 8;
                    let mask = 1u8 << (pair % 8);
                    if (self.ascii_bi[byte_index] & mask) == 0 {
                        self.ascii_bi[byte_index] |= mask;
                        push_bi_token(&mut self.tokens, prev, current);
                    }
                } else {
                    let packed = ((prev as u64) << 32) | (current as u64);
                    if self.other_bi.insert(packed) {
                        push_bi_token(&mut self.tokens, prev, current);
                    }
                }
            }
            previous = Some(current);
        }
        &self.tokens
    }
}

fn push_uni_token(out: &mut String, character: char) {
    if !out.is_empty() {
        out.push(' ');
    }
    let _ = write!(out, "s{:x}", character as u32);
}

fn push_bi_token(out: &mut String, first: char, second: char) {
    if !out.is_empty() {
        out.push(' ');
    }
    let _ = write!(out, "p{:x}g{:x}", first as u32, second as u32);
}

fn short_query_token(normalized: &str) -> Option<String> {
    let mut chars = normalized.chars();
    let first = chars.next()?;
    if first == ' ' {
        return None;
    }
    match (chars.next(), chars.next()) {
        (None, None) => Some(format!("s{:x}", first as u32)),
        (Some(second), None) if second != ' ' => {
            Some(format!("p{:x}g{:x}", first as u32, second as u32))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentDocument {
    pub path: String,
    pub mtime: i64,
    pub size: i64,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentHit {
    pub path: String,
    pub mtime: i64,
    pub size: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContentState {
    pub signature: String,
    pub complete: bool,
}

pub struct ContentStore {
    connection: Connection,
}

impl ContentStore {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let mut connection = Connection::open(path)?;
        connection.execute_batch("PRAGMA busy_timeout = 5000;")?;
        initialize(&mut connection)?;
        connection.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        Ok(Self { connection })
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let mut connection = Connection::open_in_memory()?;
        initialize(&mut connection)?;
        Ok(Self { connection })
    }

    pub fn state(&self) -> rusqlite::Result<ContentState> {
        let signature: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM content_state WHERE key = 'signature'",
                [],
                |row| row.get(0),
            )
            .ok();
        let complete = self
            .connection
            .query_row(
                "SELECT value FROM content_state WHERE key = 'complete'",
                [],
                |row| row.get::<_, String>(0),
            )
            .map(|value| value == "1")
            .unwrap_or(false);
        Ok(ContentState {
            signature: signature.unwrap_or_default(),
            complete,
        })
    }

    pub fn set_state(&self, state: &ContentState) -> rusqlite::Result<()> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO content_state (key, value) VALUES ('signature', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![state.signature],
        )?;
        tx.execute(
            "INSERT INTO content_state (key, value) VALUES ('complete', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![if state.complete { "1" } else { "0" }],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn metadata(&self) -> rusqlite::Result<HashMap<String, (i64, i64)>> {
        let mut statement = self
            .connection
            .prepare("SELECT path, mtime, size FROM content_docs")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, i64>(1)?, row.get::<_, i64>(2)?),
            ))
        })?;
        let mut metadata = HashMap::new();
        for row in rows {
            let (path, meta) = row?;
            metadata.insert(path, meta);
        }
        Ok(metadata)
    }

    pub fn count(&self) -> rusqlite::Result<usize> {
        self.connection
            .query_row("SELECT COUNT(*) FROM content_docs", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|count| count.max(0) as usize)
    }

    pub fn total_body_bytes(&self) -> rusqlite::Result<u64> {
        self.connection
            .query_row(
                "SELECT COALESCE(SUM(body_bytes), 0) FROM content_docs",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|total| total.max(0) as u64)
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute("DELETE FROM content_fts", [])?;
        tx.execute("DELETE FROM content_short", [])?;
        tx.execute("DELETE FROM content_docs", [])?;
        tx.execute("DELETE FROM content_state", [])?;
        tx.execute(
            "INSERT INTO content_state (key, value) VALUES ('schema', ?1)",
            params![SCHEMA_VERSION],
        )?;
        tx.commit()
    }

    pub fn delete_paths(&self, paths: &[String]) -> rusqlite::Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut select = tx.prepare("SELECT id FROM content_docs WHERE path = ?1")?;
            let mut delete_fts = tx.prepare("DELETE FROM content_fts WHERE rowid = ?1")?;
            let mut delete_short = tx.prepare("DELETE FROM content_short WHERE rowid = ?1")?;
            let mut delete_doc = tx.prepare("DELETE FROM content_docs WHERE id = ?1")?;
            for path in paths {
                let id: Option<i64> = select.query_row(params![path], |row| row.get(0)).ok();
                if let Some(id) = id {
                    delete_fts.execute(params![id])?;
                    delete_short.execute(params![id])?;
                    delete_doc.execute(params![id])?;
                }
            }
        }
        tx.commit()
    }

    pub fn upsert_batch(&self, documents: &[ContentDocument]) -> rusqlite::Result<()> {
        if documents.is_empty() {
            return Ok(());
        }
        let mut scratch = ShortTokenScratch::default();
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut select = tx.prepare("SELECT id FROM content_docs WHERE path = ?1")?;
            let mut insert_doc = tx.prepare(
                "INSERT INTO content_docs (path, mtime, size, body_bytes) VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut update_doc = tx.prepare(
                "UPDATE content_docs SET mtime = ?2, size = ?3, body_bytes = ?4 WHERE id = ?1",
            )?;
            let mut delete_fts = tx.prepare("DELETE FROM content_fts WHERE rowid = ?1")?;
            let mut delete_short = tx.prepare("DELETE FROM content_short WHERE rowid = ?1")?;
            let mut insert_fts =
                tx.prepare("INSERT INTO content_fts (rowid, body) VALUES (?1, ?2)")?;
            let mut insert_short =
                tx.prepare("INSERT INTO content_short (rowid, tokens) VALUES (?1, ?2)")?;
            for document in documents {
                let body_bytes = document.body.len() as i64;
                let existing: Option<i64> = select
                    .query_row(params![document.path], |row| row.get(0))
                    .ok();
                let id = match existing {
                    Some(id) => {
                        update_doc.execute(params![
                            id,
                            document.mtime,
                            document.size,
                            body_bytes
                        ])?;
                        id
                    }
                    None => {
                        insert_doc.execute(params![
                            document.path,
                            document.mtime,
                            document.size,
                            body_bytes
                        ])?;
                        tx.last_insert_rowid()
                    }
                };
                delete_fts.execute(params![id])?;
                insert_fts.execute(params![id, document.body])?;
                delete_short.execute(params![id])?;
                let tokens = scratch.encode_into(&document.body);
                insert_short.execute(params![id, tokens])?;
            }
        }
        tx.commit()
    }

    /// Runs a normalized substring query. Queries of three or more characters
    /// use the trigram FTS index; one- and two-character queries use the
    /// encoded short-term FTS index instead of scanning all bodies.
    pub fn query(&self, query: &str, limit: usize) -> rusqlite::Result<Vec<ContentHit>> {
        let normalized = normalize_body(query);
        if normalized.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let mut hits = Vec::new();
        let char_count = normalized.chars().count();
        if char_count < 3 {
            let Some(token) = short_query_token(&normalized) else {
                let pattern = format!("%{}%", like_escape(&normalized));
                let mut statement = self.connection.prepare(
                    "SELECT d.path, d.mtime, d.size
                     FROM content_fts JOIN content_docs d ON d.id = content_fts.rowid
                     WHERE content_fts.body LIKE ?1 ESCAPE '\\'
                     LIMIT ?2",
                )?;
                let rows = statement.query_map(params![pattern, limit as i64], |row| {
                    Ok(ContentHit {
                        path: row.get(0)?,
                        mtime: row.get(1)?,
                        size: row.get(2)?,
                    })
                })?;
                for row in rows {
                    hits.push(row?);
                }
                return Ok(hits);
            };
            let mut statement = self.connection.prepare(
                "SELECT d.path, d.mtime, d.size
                 FROM content_short JOIN content_docs d ON d.id = content_short.rowid
                 WHERE content_short MATCH ?1
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![token, limit as i64], |row| {
                Ok(ContentHit {
                    path: row.get(0)?,
                    mtime: row.get(1)?,
                    size: row.get(2)?,
                })
            })?;
            for row in rows {
                hits.push(row?);
            }
        } else {
            let escaped = normalized.replace('"', "\"\"");
            let expression = format!("\"{escaped}\"");
            let mut statement = self.connection.prepare(
                "SELECT d.path, d.mtime, d.size
                 FROM content_fts JOIN content_docs d ON d.id = content_fts.rowid
                 WHERE content_fts MATCH ?1
                 ORDER BY bm25(content_fts)
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![expression, limit as i64], |row| {
                Ok(ContentHit {
                    path: row.get(0)?,
                    mtime: row.get(1)?,
                    size: row.get(2)?,
                })
            })?;
            for row in rows {
                hits.push(row?);
            }
        }
        Ok(hits)
    }
}

fn current_schema_version(connection: &Connection) -> Option<String> {
    connection
        .query_row(
            "SELECT value FROM content_state WHERE key = 'schema'",
            [],
            |row| row.get(0),
        )
        .ok()
}

fn initialize(connection: &mut Connection) -> rusqlite::Result<()> {
    if current_schema_version(connection).as_deref() == Some(SCHEMA_VERSION) {
        return Ok(());
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if current_schema_version(&tx).as_deref() == Some(SCHEMA_VERSION) {
        tx.commit()?;
        return Ok(());
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS content_state (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS content_docs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL UNIQUE,
            mtime INTEGER NOT NULL,
            size INTEGER NOT NULL,
            body_bytes INTEGER NOT NULL DEFAULT 0
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS content_fts USING fts5(
            body,
            tokenize = 'trigram'
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS content_short USING fts5(tokens);",
    )?;
    if current_schema_version(&tx).as_deref() != Some(SCHEMA_VERSION) {
        tx.execute_batch(
            "DROP TABLE IF EXISTS content_bigram;
             DROP TABLE IF EXISTS content_docs;
             CREATE TABLE content_docs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path TEXT NOT NULL UNIQUE,
                 mtime INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 body_bytes INTEGER NOT NULL DEFAULT 0
             );
             DELETE FROM content_fts;
             DELETE FROM content_short;
             DELETE FROM content_state;",
        )?;
        tx.execute(
            "INSERT INTO content_state (key, value) VALUES ('schema', ?1)",
            params![SCHEMA_VERSION],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn document(path: &str, mtime: i64, body: &str) -> ContentDocument {
        ContentDocument {
            path: path.into(),
            mtime,
            size: 10,
            body: normalize_body(body),
        }
    }

    #[test]
    fn normalizes_whitespace_and_case_consistently() {
        assert_eq!(normalize_body("  Hello\n\tWORLD  "), "hello world");
        assert_eq!(normalize_body("文档\n  检索"), "文档 检索");
        let long = "é".repeat(MAX_INDEXED_TEXT_BYTES);
        let capped = normalize_body(&long);
        assert!(capped.len() <= MAX_INDEXED_TEXT_BYTES);
        assert!(capped.is_char_boundary(capped.len()));
    }

    #[test]
    fn source_kinds_cover_text_office_and_pdf() {
        assert_eq!(source_kind(Path::new("notes.MD")), Some(SourceKind::Text));
        assert_eq!(
            source_kind(Path::new("src/main.rs")),
            Some(SourceKind::Text)
        );
        assert_eq!(
            source_kind(Path::new("报告.docx")),
            Some(SourceKind::ZipOffice)
        );
        assert_eq!(
            source_kind(Path::new("sheet.xlsx")),
            Some(SourceKind::ZipOffice)
        );
        assert_eq!(source_kind(Path::new("manual.pdf")), Some(SourceKind::Pdf));
        assert_eq!(source_kind(Path::new("notes.RTF")), Some(SourceKind::Rtf));
        assert_eq!(
            source_kind(Path::new("book.epub")),
            Some(SourceKind::ZipOffice)
        );
        assert_eq!(source_kind(Path::new("image.png")), None);
        assert_eq!(source_kind(Path::new("Makefile")), None);
    }

    #[test]
    fn extracts_plain_text_and_skips_binary_or_oversized_files() {
        let temp = tempfile::tempdir().unwrap();
        let text = temp.path().join("notes.txt");
        std::fs::write(&text, "Hello\nWorld 报告").unwrap();
        assert_eq!(extract_text(&text).as_deref(), Some("hello world 报告"));

        let utf16 = temp.path().join("utf16.txt");
        let units: Vec<u8> = [0xFF, 0xFE, b'H', 0, b'i', 0, 0x87, 0x65, 0x63, 0x68].to_vec();
        std::fs::write(&utf16, units).unwrap();
        assert_eq!(extract_text(&utf16).as_deref(), Some("hi文档"));

        let binary = temp.path().join("binary.txt");
        std::fs::write(&binary, b"hello\0world").unwrap();
        assert_eq!(extract_text(&binary), None);

        let huge = temp.path().join("huge.txt");
        std::fs::write(&huge, vec![b'a'; MAX_TEXT_SOURCE_BYTES as usize + 1]).unwrap();
        assert_eq!(extract_text(&huge), None);
    }

    fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut output = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let local_offset = output.len() as u32;
            output.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            output.extend_from_slice(&[20, 0]);
            output.extend_from_slice(&[0, 0]);
            output.extend_from_slice(&0u16.to_le_bytes());
            output.extend_from_slice(&0u16.to_le_bytes());
            output.extend_from_slice(&0u16.to_le_bytes());
            output.extend_from_slice(&0u32.to_le_bytes());
            output.extend_from_slice(&(data.len() as u32).to_le_bytes());
            output.extend_from_slice(&(data.len() as u32).to_le_bytes());
            output.extend_from_slice(&(name.len() as u16).to_le_bytes());
            output.extend_from_slice(&0u16.to_le_bytes());
            output.extend_from_slice(name.as_bytes());
            output.extend_from_slice(data);
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let directory_offset = output.len() as u32;
        let directory_size = central.len() as u32;
        output.extend_from_slice(&central);
        output.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        output.extend_from_slice(&[0, 0, 0, 0]);
        output.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        output.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        output.extend_from_slice(&directory_size.to_le_bytes());
        output.extend_from_slice(&directory_offset.to_le_bytes());
        output.extend_from_slice(&0u16.to_le_bytes());
        output
    }

    #[test]
    fn extracts_docx_and_xlsx_text_from_zip_containers() {
        let temp = tempfile::tempdir().unwrap();
        let docx = temp.path().join("报告.docx");
        let document_xml = r#"<w:document><w:body><w:p><w:r><w:t>季度报告 &amp; 计划</w:t></w:r></w:p><w:p><w:r><w:t>Revenue</w:t></w:r></w:p></w:body></w:document>"#;
        std::fs::write(
            &docx,
            stored_zip(&[("word/document.xml", document_xml.as_bytes())]),
        )
        .unwrap();
        assert_eq!(
            extract_text(&docx).as_deref(),
            Some("季度报告 & 计划 revenue")
        );

        let xlsx = temp.path().join("sheet.xlsx");
        std::fs::write(
            &xlsx,
            stored_zip(&[
                (
                    "xl/sharedStrings.xml",
                    br#"<sst><si><t>First Cell</t></si><si><t>Second</t></si></sst>"#,
                ),
                (
                    "xl/worksheets/sheet1.xml",
                    br#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="inlineStr"><is><t>Inline Text</t></is></c></row></sheetData></worksheet>"#,
                ),
            ]),
        )
        .unwrap();
        let text = extract_text(&xlsx).unwrap();
        assert!(text.contains("first cell"));
        assert!(text.contains("inline text"));
        assert!(!text.contains("worksheet"));

        let epub = temp.path().join("book.epub");
        std::fs::write(
            &epub,
            stored_zip(&[
                (
                    "META-INF/container.xml",
                    br#"<container><rootfile full-path="OEBPS/content.opf"/></container>"#,
                ),
                (
                    "OEBPS/chapter1.xhtml",
                    br#"<html><body><h1>Chapter One</h1><p>EPUB Needle Text</p></body></html>"#,
                ),
            ]),
        )
        .unwrap();
        let epub_text = extract_text(&epub).unwrap();
        assert!(epub_text.contains("chapter one"));
        assert!(epub_text.contains("epub needle text"));
        assert!(!epub_text.contains("rootfile"));
    }

    #[test]
    fn extracts_rtf_text_and_skips_metadata_groups() {
        let temp = tempfile::tempdir().unwrap();
        let rtf = temp.path().join("memo.rtf");
        let body = r#"{\rtf1\ansi{\fonttbl{\f0 Helvetica;}}{\colortbl;\red0\green0\blue0;}{\*\generator SecretTool}Caf\'e9\par\tab\u20013?\u25991? Notes}"#;
        std::fs::write(&rtf, body).unwrap();
        let text = extract_text(&rtf).unwrap();
        assert!(text.contains("café"), "got: {text:?}");
        assert!(text.contains("中文 notes"), "got: {text:?}");
        assert!(!text.contains("helvetica"), "got: {text:?}");
        assert!(!text.contains("secrettool"), "got: {text:?}");

        let fake = temp.path().join("invalid.rtf");
        std::fs::write(&fake, "plain text without rtf header").unwrap();
        assert_eq!(extract_text(&fake), None);
    }

    #[test]
    fn fts_query_handles_substrings_cjk_and_short_terms() {
        let store = ContentStore::open_in_memory().unwrap();
        store
            .upsert_batch(&[
                document("/root/a.md", 10, "Quarterly Revenue Report 季度报告"),
                document("/root/b.rs", 20, "fn search_files() { /* 文档 */ }"),
                document("/root/c.txt", 30, "unrelated content"),
            ])
            .unwrap();
        let paths = |query: &str| -> Vec<String> {
            let mut paths: Vec<String> = store
                .query(query, 50)
                .unwrap()
                .into_iter()
                .map(|hit| hit.path)
                .collect();
            paths.sort();
            paths
        };
        assert_eq!(paths("revenue"), vec!["/root/a.md"]);
        assert_eq!(paths("VENUE"), vec!["/root/a.md"]);
        assert_eq!(paths("季度报告"), vec!["/root/a.md"]);
        assert_eq!(paths("季度"), vec!["/root/a.md"]);
        assert_eq!(paths("报告"), vec!["/root/a.md"]);
        assert_eq!(paths("文"), vec!["/root/b.rs"]);
        assert_eq!(paths("文档"), vec!["/root/b.rs"]);
        assert_eq!(paths("search_files"), vec!["/root/b.rs"]);
        assert_eq!(paths("fn"), vec!["/root/b.rs"]);
        assert_eq!(paths("FN"), vec!["/root/b.rs"]);
        assert_eq!(paths("()"), vec!["/root/b.rs"]);
        assert_eq!(paths("q"), vec!["/root/a.md"]);
        assert_eq!(paths("z"), Vec::<String>::new());
        assert_eq!(paths("/*"), vec!["/root/b.rs"]);
        assert_eq!(paths("report 季度"), vec!["/root/a.md"]);
        assert_eq!(paths("100%"), Vec::<String>::new());
        assert_eq!(paths("no-match-here"), Vec::<String>::new());
    }

    #[test]
    fn tracks_total_body_bytes_across_upsert_and_delete() {
        let store = ContentStore::open_in_memory().unwrap();
        store
            .upsert_batch(&[
                document("/root/a.txt", 1, "abcd"),
                document("/root/b.txt", 1, "efghij"),
            ])
            .unwrap();
        assert_eq!(store.total_body_bytes().unwrap(), 10);
        store
            .upsert_batch(&[document("/root/a.txt", 2, "xy")])
            .unwrap();
        assert_eq!(store.total_body_bytes().unwrap(), 8);
        store.delete_paths(&["/root/b.txt".to_string()]).unwrap();
        assert_eq!(store.total_body_bytes().unwrap(), 2);
    }

    #[test]
    fn upsert_replaces_body_and_delete_removes_fts_rows() {
        let store = ContentStore::open_in_memory().unwrap();
        store
            .upsert_batch(&[document("/root/a.txt", 1, "old needle")])
            .unwrap();
        assert_eq!(store.count().unwrap(), 1);
        store
            .upsert_batch(&[document("/root/a.txt", 2, "replacement haystack")])
            .unwrap();
        assert_eq!(store.query("needle", 10).unwrap().len(), 0);
        let hits = store.query("haystack", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].mtime, 2);
        store.delete_paths(&["/root/a.txt".to_string()]).unwrap();
        assert_eq!(store.query("haystack", 10).unwrap().len(), 0);
        assert_eq!(store.count().unwrap(), 0);
    }

    #[test]
    fn state_round_trips_signature_and_completion() {
        let store = ContentStore::open_in_memory().unwrap();
        assert_eq!(
            store.state().unwrap(),
            ContentState {
                signature: String::new(),
                complete: false
            }
        );
        let state = ContentState {
            signature: scope_signature(&[PathBuf::from("/a"), PathBuf::from("/b")]),
            complete: true,
        };
        store.set_state(&state).unwrap();
        assert_eq!(store.state().unwrap(), state);
        store.clear().unwrap();
        assert!(!store.state().unwrap().complete);
    }

    #[test]
    fn concurrent_first_open_does_not_race_on_schema_init() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("content_index.sqlite3");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(6));
        std::thread::scope(|scope| {
            for _ in 0..6 {
                let db_path = db.clone();
                let gate = std::sync::Arc::clone(&barrier);
                scope.spawn(move || {
                    gate.wait();
                    let store = ContentStore::open(&db_path).expect("concurrent open succeeds");
                    let _ = store.state().expect("state readable after init");
                });
            }
        });
    }
}
