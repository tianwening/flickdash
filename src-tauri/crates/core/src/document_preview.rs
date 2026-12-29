//! Plain-text previews for document formats stored as zip archives.
//!
//! Office Open XML (docx, xlsx, pptx) and EPUB are zip containers. The preview
//! reads only the text nodes of the package, never executes anything, and caps
//! both the archive and the extracted text. Unsupported or malformed packages
//! simply report no preview.

use flate2::read::DeflateDecoder;
use std::io::Read;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentPreviewText {
    pub content: String,
    pub truncated: bool,
}

const MAX_ENTRIES: usize = 4096;
const MAX_ENTRY_BYTES: usize = 16 * 1024 * 1024;

struct ZipEntry {
    name: String,
    method: u16,
    compressed_size: usize,
    local_offset: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn find_signature_backwards(bytes: &[u8], signature: &[u8]) -> Option<usize> {
    let last = bytes.len().checked_sub(signature.len())?;
    let earliest = last.saturating_sub(65_535);
    (earliest..=last)
        .rev()
        .find(|&at| &bytes[at..at + signature.len()] == signature)
}

fn parse_zip_entries(bytes: &[u8]) -> Option<Vec<ZipEntry>> {
    let eocd = find_signature_backwards(bytes, b"PK\x05\x06")?;
    let entries = u16_at(bytes, eocd + 10)? as usize;
    let directory_size = u32_at(bytes, eocd + 12)? as usize;
    let directory_offset = u32_at(bytes, eocd + 16)? as usize;
    // ZIP64 packages are outside the preview budget and are refused.
    if entries == 0xffff
        || directory_size == 0xffff_ffff
        || directory_offset == 0xffff_ffff
        || entries > MAX_ENTRIES
    {
        return None;
    }
    if directory_offset.checked_add(directory_size)? > bytes.len() {
        return None;
    }
    let mut result = Vec::with_capacity(entries.min(256));
    let mut cursor = directory_offset;
    for _ in 0..entries {
        if u32_at(bytes, cursor)? != 0x0201_4b50 {
            return None;
        }
        let method = u16_at(bytes, cursor + 10)?;
        let compressed_size = u32_at(bytes, cursor + 20)?;
        let uncompressed_size = u32_at(bytes, cursor + 24)?;
        let name_length = u16_at(bytes, cursor + 28)? as usize;
        let extra_length = u16_at(bytes, cursor + 30)? as usize;
        let comment_length = u16_at(bytes, cursor + 32)? as usize;
        let local_offset = u32_at(bytes, cursor + 42)?;
        if compressed_size == 0xffff_ffff
            || uncompressed_size == 0xffff_ffff
            || local_offset == 0xffff_ffff
        {
            return None;
        }
        let name_start = cursor + 46;
        let name_end = name_start.checked_add(name_length)?;
        let name_bytes = bytes.get(name_start..name_end)?;
        let name = String::from_utf8_lossy(name_bytes).replace('\\', "/");
        let next = name_end
            .checked_add(extra_length)?
            .checked_add(comment_length)?;
        if next > bytes.len() {
            return None;
        }
        result.push(ZipEntry {
            name,
            method,
            compressed_size: compressed_size as usize,
            local_offset: local_offset as usize,
        });
        cursor = next;
    }
    Some(result)
}

fn read_zip_entry(bytes: &[u8], entry: &ZipEntry) -> Option<Vec<u8>> {
    if u32_at(bytes, entry.local_offset)? != 0x0403_4b50 {
        return None;
    }
    let name_length = u16_at(bytes, entry.local_offset + 26)? as usize;
    let extra_length = u16_at(bytes, entry.local_offset + 28)? as usize;
    let data_start = entry
        .local_offset
        .checked_add(30)?
        .checked_add(name_length)?
        .checked_add(extra_length)?;
    let data_end = data_start.checked_add(entry.compressed_size)?;
    let compressed = bytes.get(data_start..data_end)?;
    match entry.method {
        0 => Some(compressed[..compressed.len().min(MAX_ENTRY_BYTES)].to_vec()),
        8 => {
            let decoder = DeflateDecoder::new(compressed);
            let mut output = Vec::new();
            if decoder
                .take((MAX_ENTRY_BYTES + 1) as u64)
                .read_to_end(&mut output)
                .is_err()
            {
                return None;
            }
            if output.len() > MAX_ENTRY_BYTES {
                output.truncate(MAX_ENTRY_BYTES);
            }
            Some(output)
        }
        _ => None,
    }
}

fn entry_bytes(bytes: &[u8], entries: &[ZipEntry], name: &str) -> Option<Vec<u8>> {
    let entry = entries.iter().find(|entry| entry.name == name)?;
    read_zip_entry(bytes, entry)
}

fn entry_text(bytes: &[u8], entries: &[ZipEntry], name: &str) -> Option<String> {
    let raw = entry_bytes(bytes, entries, name)?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(index) = rest.find('&') {
        output.push_str(&rest[..index]);
        let after = &rest[index + 1..];
        let Some(end) = after.find(';') else {
            output.push_str(&rest[index..]);
            return output;
        };
        if end > 12 {
            output.push('&');
            rest = after;
            continue;
        }
        let entity = &after[..end];
        let replacement = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(character) = replacement {
            output.push(character);
            rest = &after[end + 1..];
        } else {
            output.push('&');
            rest = after;
        }
    }
    output.push_str(rest);
    output
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn is_skipped_text_tag(local: &str) -> bool {
    matches!(local, "head" | "title" | "script" | "style" | "instrText")
}

fn is_block_end_tag(local: &str) -> bool {
    matches!(
        local,
        "p" | "div"
            | "li"
            | "tr"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "section"
            | "article"
    )
}

fn is_line_break_tag(local: &str) -> bool {
    matches!(local, "br" | "cr")
}

fn is_tab_tag(local: &str) -> bool {
    matches!(local, "tab")
}

fn is_cell_end_tag(local: &str) -> bool {
    matches!(local, "td" | "th")
}

fn xml_text(xml: &str) -> String {
    let bytes = xml.as_bytes();
    let length = bytes.len();
    let mut output = String::new();
    let mut index = 0;
    let mut skip_name: Option<String> = None;
    let mut skip_depth = 0usize;
    while index < length {
        if bytes[index] == b'<' {
            if bytes[index..].starts_with(b"<!--") {
                let rest = &xml[index + 4..];
                index = rest
                    .find("-->")
                    .map(|at| index + 4 + at + 3)
                    .unwrap_or(length);
                continue;
            }
            if bytes[index..].starts_with(b"<![CDATA[") {
                let rest = &xml[index + 9..];
                let end = rest.find("]]>").map(|at| index + 9 + at).unwrap_or(length);
                if skip_name.is_none() {
                    output.push_str(&rest[..end.saturating_sub(index + 9)]);
                }
                index = rest
                    .find("]]>")
                    .map(|at| index + 9 + at + 3)
                    .unwrap_or(length);
                continue;
            }
            if bytes[index..].starts_with(b"<?") || bytes[index..].starts_with(b"<!") {
                index = xml[index..]
                    .find('>')
                    .map(|at| index + at + 1)
                    .unwrap_or(length);
                continue;
            }
            let mut end = index + 1;
            let mut quote: Option<u8> = None;
            while end < length {
                let byte = bytes[end];
                match quote {
                    Some(active) => {
                        if byte == active {
                            quote = None;
                        }
                    }
                    None => {
                        if byte == b'"' || byte == b'\'' {
                            quote = Some(byte);
                        } else if byte == b'>' {
                            break;
                        }
                    }
                }
                end += 1;
            }
            if end >= length {
                break;
            }
            let inner = xml[index + 1..end].trim();
            let closing = inner.starts_with('/');
            let self_closing = inner.ends_with('/');
            let body = inner.trim_start_matches('/').trim_end_matches('/').trim();
            let name = body.split_whitespace().next().unwrap_or("");
            let local = local_name(name).to_string();
            if let Some(skip) = skip_name.as_deref() {
                if closing {
                    if local == skip {
                        skip_depth = skip_depth.saturating_sub(1);
                        if skip_depth == 0 {
                            skip_name = None;
                        }
                    }
                } else if local == skip && !self_closing {
                    skip_depth += 1;
                }
            } else if !closing && !self_closing && is_skipped_text_tag(&local) {
                skip_name = Some(local.clone());
                skip_depth = 1;
            } else if !closing && (is_line_break_tag(&local) || is_tab_tag(&local)) {
                output.push(if is_tab_tag(&local) { '\t' } else { '\n' });
            } else if closing {
                if is_block_end_tag(&local) {
                    output.push('\n');
                } else if is_cell_end_tag(&local) {
                    output.push('\t');
                }
            }
            index = end + 1;
        } else {
            let next = xml[index..]
                .find('<')
                .map(|at| index + at)
                .unwrap_or(length);
            let text = &xml[index..next];
            if skip_name.is_none() {
                let whitespace_only = text.chars().all(char::is_whitespace);
                let formatting = whitespace_only && text.contains('\n');
                if !formatting {
                    output.push_str(&decode_entities(text));
                }
            }
            index = next;
        }
    }
    output
}

fn normalize_text(raw: &str) -> String {
    let mut output = String::with_capacity(raw.len());
    let mut newline_run = 0;
    for character in raw.chars() {
        match character {
            '\r' => {}
            '\n' => {
                newline_run += 1;
                if newline_run <= 2 {
                    output.push('\n');
                }
            }
            '\0' => {}
            other => {
                newline_run = 0;
                output.push(other);
            }
        }
    }
    let lines: Vec<&str> = output.split('\n').map(|line| line.trim_end()).collect();
    lines.join("\n").trim().to_string()
}

fn finish_text(raw: &str, max_chars: usize) -> Option<DocumentPreviewText> {
    let text = normalize_text(raw);
    if text.is_empty() {
        return None;
    }
    let cut = text.char_indices().nth(max_chars).map(|(index, _)| index);
    let (content, truncated) = match cut {
        Some(index) => (text[..index].to_string(), true),
        None => (text, false),
    };
    Some(DocumentPreviewText { content, truncated })
}

fn find_blocks<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut blocks = Vec::new();
    let mut cursor = 0;
    while let Some(found) = xml[cursor..].find(&open) {
        let start = cursor + found;
        let after_name = start + open.len();
        let boundary = xml[after_name..].chars().next();
        let valid_boundary =
            matches!(boundary, Some('>') | Some('/')) || boundary.is_some_and(char::is_whitespace);
        if !valid_boundary {
            cursor = after_name;
            continue;
        }
        let Some(tag_end) = xml[start..].find('>').map(|at| start + at) else {
            break;
        };
        if xml[start..tag_end].ends_with('/') {
            blocks.push("");
            cursor = tag_end + 1;
            continue;
        }
        let content_start = tag_end + 1;
        let Some(close_found) = xml[content_start..].find(&close) else {
            break;
        };
        let content_end = content_start + close_found;
        blocks.push(&xml[content_start..content_end]);
        cursor = content_end + close.len();
    }
    blocks
}

fn attribute_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before_ok = at == 0
            || rest[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace());
        let after = &rest[at + name.len()..];
        let trimmed = after.trim_start();
        if before_ok && trimmed.starts_with('=') {
            let value = trimmed[1..].trim_start();
            let quote = value.chars().next()?;
            if quote == '"' || quote == '\'' {
                let value = &value[1..];
                let end = value.find(quote)?;
                return Some(&value[..end]);
            }
        }
        rest = &rest[at + name.len()..];
    }
    None
}

fn find_tag(xml: &str, from: usize, tag: &str) -> Option<usize> {
    let open = format!("<{tag}");
    let mut cursor = from;
    while let Some(found) = xml[cursor..].find(&open) {
        let start = cursor + found;
        let after = xml[start + open.len()..].chars().next();
        if after.is_some_and(|c| c == '>' || c == '/' || c.is_whitespace()) {
            return Some(start);
        }
        cursor = start + open.len();
    }
    None
}

fn xlsx_sheet_text(xml: &str, shared: &[String]) -> String {
    let mut output = String::new();
    let mut cursor = 0usize;
    while let Some(start) = find_tag(xml, cursor, "c") {
        let Some(tag_end) = xml[start..].find('>').map(|at| start + at) else {
            break;
        };
        let tag = &xml[start..tag_end];
        let self_closing = tag.trim_end().ends_with('/');
        let cell_type = attribute_value(tag, "t");
        let mut next_cursor = tag_end + 1;
        let mut text = String::new();
        if !self_closing {
            let Some(close_at) = xml[next_cursor..].find("</c>").map(|at| next_cursor + at) else {
                break;
            };
            let inner = &xml[next_cursor..close_at];
            let raw = if let Some(value_block) = find_blocks(inner, "v").first() {
                xml_text(value_block)
            } else {
                xml_text(inner)
            };
            text = if cell_type == Some("s") {
                raw.trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| shared.get(index).cloned())
                    .unwrap_or_default()
            } else {
                raw.trim().to_string()
            };
            next_cursor = close_at + 4;
        }
        if !text.is_empty() {
            output.push_str(&text);
        }
        output.push('\t');
        if let Some(next_cell) = find_tag(xml, next_cursor, "c") {
            let between = &xml[next_cursor..next_cell];
            for _ in between.matches("</row>") {
                trim_trailing_tabs(&mut output);
                output.push('\n');
            }
        } else {
            for _ in xml[next_cursor..].matches("</row>") {
                trim_trailing_tabs(&mut output);
                output.push('\n');
            }
        }
        cursor = next_cursor;
    }
    output
}

fn trim_trailing_tabs(output: &mut String) {
    while output.ends_with('\t') {
        output.pop();
    }
}

fn xlsx_text(bytes: &[u8], entries: &[ZipEntry], budget: usize) -> Option<String> {
    let shared: Vec<String> = entry_text(bytes, entries, "xl/sharedStrings.xml")
        .map(|xml| {
            find_blocks(&xml, "si")
                .into_iter()
                .map(|block| normalize_text(&xml_text(block)))
                .collect()
        })
        .unwrap_or_default();
    let mut sheets: Vec<(u32, &str)> = entries
        .iter()
        .filter_map(|entry| {
            let name = entry.name.as_str();
            let rest = name
                .strip_prefix("xl/worksheets/sheet")?
                .strip_suffix(".xml")?;
            if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some((rest.parse::<u32>().ok()?, name))
        })
        .collect();
    sheets.sort_by_key(|(number, _)| *number);
    let mut parts = Vec::new();
    let mut total = 0usize;
    for (_, name) in sheets {
        if total >= budget {
            break;
        }
        let Some(xml) = entry_text(bytes, entries, name) else {
            continue;
        };
        let text = normalize_text(&xlsx_sheet_text(&xml, &shared));
        if !text.is_empty() {
            total += text.len();
            parts.push(text);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

fn slides_text(bytes: &[u8], entries: &[ZipEntry], budget: usize) -> Option<String> {
    let mut slides: Vec<(u32, &str)> = entries
        .iter()
        .filter_map(|entry| {
            let name = entry.name.as_str();
            let rest = name
                .strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?;
            if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some((rest.parse::<u32>().ok()?, name))
        })
        .collect();
    slides.sort_by_key(|(number, _)| *number);
    let mut parts = Vec::new();
    let mut total = 0usize;
    for (_, name) in slides {
        if total >= budget {
            break;
        }
        let Some(xml) = entry_text(bytes, entries, name) else {
            continue;
        };
        let text = normalize_text(&xml_text(&xml));
        if !text.is_empty() {
            total += text.len();
            parts.push(text);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

fn epub_text(bytes: &[u8], entries: &[ZipEntry], budget: usize) -> Option<String> {
    let mut documents: Vec<&str> = entries
        .iter()
        .map(|entry| entry.name.as_str())
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
        })
        .collect();
    documents.sort_unstable();
    let mut parts = Vec::new();
    let mut total = 0usize;
    for name in documents {
        if total >= budget {
            break;
        }
        let Some(xml) = entry_text(bytes, entries, name) else {
            continue;
        };
        let text = normalize_text(&xml_text(&xml));
        if !text.is_empty() {
            total += text.len();
            parts.push(text);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

/// Extracts plain text from the supported document containers.
///
/// Returns `None` for a format outside the supported set, a malformed
/// archive, or a container that holds no text.
pub fn preview_document_text(
    bytes: &[u8],
    extension: &str,
    max_chars: usize,
) -> Option<DocumentPreviewText> {
    let entries = parse_zip_entries(bytes)?;
    let extension = extension.to_ascii_lowercase();
    let budget = max_chars.saturating_mul(8).max(8_192);
    let raw = match extension.as_str() {
        "docx" => {
            let xml = entry_text(bytes, &entries, "word/document.xml")?;
            xml_text(&xml)
        }
        "xlsx" => xlsx_text(bytes, &entries, budget)?,
        "pptx" => slides_text(bytes, &entries, budget)?,
        "epub" => epub_text(bytes, &entries, budget)?,
        _ => return None,
    };
    finish_text(&raw, max_chars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u16(output: &mut Vec<u8>, value: u16) {
        output.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32(output: &mut Vec<u8>, value: u32) {
        output.extend_from_slice(&value.to_le_bytes());
    }

    fn stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut output = Vec::new();
        let mut directory = Vec::new();
        for (name, data) in files {
            let offset = output.len() as u32;
            push_u32(&mut output, 0x0403_4b50);
            push_u16(&mut output, 20);
            push_u16(&mut output, 0);
            push_u16(&mut output, 0);
            push_u16(&mut output, 0);
            push_u16(&mut output, 0);
            push_u32(&mut output, 0);
            push_u32(&mut output, data.len() as u32);
            push_u32(&mut output, data.len() as u32);
            push_u16(&mut output, name.len() as u16);
            push_u16(&mut output, 0);
            output.extend_from_slice(name.as_bytes());
            output.extend_from_slice(data);

            push_u32(&mut directory, 0x0201_4b50);
            push_u16(&mut directory, 20);
            push_u16(&mut directory, 20);
            push_u16(&mut directory, 0);
            push_u16(&mut directory, 0);
            push_u16(&mut directory, 0);
            push_u16(&mut directory, 0);
            push_u32(&mut directory, 0);
            push_u32(&mut directory, data.len() as u32);
            push_u32(&mut directory, data.len() as u32);
            push_u16(&mut directory, name.len() as u16);
            push_u16(&mut directory, 0);
            push_u16(&mut directory, 0);
            push_u16(&mut directory, 0);
            push_u16(&mut directory, 0);
            push_u32(&mut directory, 0);
            push_u32(&mut directory, offset);
            directory.extend_from_slice(name.as_bytes());
        }
        let directory_offset = output.len() as u32;
        let directory_size = directory.len() as u32;
        output.extend_from_slice(&directory);
        push_u32(&mut output, 0x0605_4b50);
        push_u16(&mut output, 0);
        push_u16(&mut output, 0);
        push_u16(&mut output, files.len() as u16);
        push_u16(&mut output, files.len() as u16);
        push_u32(&mut output, directory_size);
        push_u32(&mut output, directory_offset);
        push_u16(&mut output, 0);
        output
    }

    #[test]
    fn zip_reader_reads_text_and_deflated_entries() {
        let archive = stored_zip(&[("word/document.xml", b"<doc>hello</doc>")]);
        let entries = parse_zip_entries(&archive).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "word/document.xml");
        assert_eq!(
            entry_text(&archive, &entries, "word/document.xml").unwrap(),
            "<doc>hello</doc>"
        );

        let mut compressed = Vec::new();
        {
            use flate2::write::DeflateEncoder;
            use flate2::Compression;
            use std::io::Write;
            let mut encoder = DeflateEncoder::new(&mut compressed, Compression::default());
            encoder.write_all(b"compressed text").unwrap();
            encoder.finish().unwrap();
        }
        let mut archive = Vec::new();
        let mut directory = Vec::new();
        push_u32(&mut archive, 0x0403_4b50);
        push_u16(&mut archive, 20);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 8);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u32(&mut archive, 0);
        push_u32(&mut archive, compressed.len() as u32);
        push_u32(&mut archive, 15);
        push_u16(&mut archive, 5);
        push_u16(&mut archive, 0);
        archive.extend_from_slice(b"a.txt");
        archive.extend_from_slice(&compressed);
        push_u32(&mut directory, 0x0201_4b50);
        push_u16(&mut directory, 20);
        push_u16(&mut directory, 20);
        push_u16(&mut directory, 0);
        push_u16(&mut directory, 8);
        push_u16(&mut directory, 0);
        push_u16(&mut directory, 0);
        push_u32(&mut directory, 0);
        push_u32(&mut directory, compressed.len() as u32);
        push_u32(&mut directory, 15);
        push_u16(&mut directory, 5);
        push_u16(&mut directory, 0);
        push_u16(&mut directory, 0);
        push_u16(&mut directory, 0);
        push_u16(&mut directory, 0);
        push_u32(&mut directory, 0);
        push_u32(&mut directory, 0);
        directory.extend_from_slice(b"a.txt");
        let directory_offset = archive.len() as u32;
        let directory_size = directory.len() as u32;
        archive.extend_from_slice(&directory);
        push_u32(&mut archive, 0x0605_4b50);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 1);
        push_u16(&mut archive, 1);
        push_u32(&mut archive, directory_size);
        push_u32(&mut archive, directory_offset);
        push_u16(&mut archive, 0);
        let entries = parse_zip_entries(&archive).unwrap();
        assert_eq!(
            read_zip_entry(&archive, &entries[0]),
            Some(b"compressed text".to_vec()),
            "entry method {} offset {} size {} archive {}",
            entries[0].method,
            entries[0].local_offset,
            entries[0].compressed_size,
            archive.len()
        );
    }

    #[test]
    fn docx_preview_keeps_paragraphs_and_entities() {
        let document = br#"<?xml version="1.0"?>
<w:document><w:body>
<w:p><w:r><w:t>Hello &amp; welcome</w:t></w:r></w:p>
<w:p><w:r><w:t>Second</w:t><w:tab/><w:t>line</w:t></w:r></w:p>
<w:p><w:r><w:instrText>PAGE</w:instrText><w:t>Visible</w:t></w:r></w:p>
</w:body></w:document>"#;
        let archive = stored_zip(&[("word/document.xml", document)]);
        let preview = preview_document_text(&archive, "docx", 1000).unwrap();
        assert_eq!(preview.content, "Hello & welcome\nSecond\tline\nVisible");
        assert!(!preview.truncated);
        let short = preview_document_text(&archive, "docx", 5).unwrap();
        assert_eq!(short.content, "Hello");
        assert!(short.truncated);
    }

    #[test]
    fn xlsx_preview_resolves_shared_strings_and_rows() {
        let shared = br#"<sst><si><t>Name</t></si><si><t>Cell &lt;A&gt;</t></si></sst>"#;
        let sheet = br#"<worksheet><sheetData>
<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
<row r="2"><c r="A2"><v>42</v></c></row>
</sheetData></worksheet>"#;
        let archive = stored_zip(&[
            ("xl/sharedStrings.xml", shared),
            ("xl/worksheets/sheet1.xml", sheet),
        ]);
        let preview = preview_document_text(&archive, "xlsx", 1000).unwrap();
        assert_eq!(preview.content, "Name\tCell <A>\n42");
    }

    #[test]
    fn pptx_preview_orders_slides_and_strips_markup() {
        let slide2 = br#"<p:sld><a:p><a:r><a:t>Second slide</a:t></a:r></a:p></p:sld>"#;
        let slide1 = br#"<p:sld><a:p><a:r><a:t>First</a:t></a:r></a:p><a:p><a:r><a:t>Slide</a:t></a:r></a:p></p:sld>"#;
        let archive = stored_zip(&[
            ("ppt/slides/slide2.xml", slide2),
            ("ppt/slides/slide10.xml", b"<p:sld><a:t>Tenth</a:t></p:sld>"),
            ("ppt/slides/slide1.xml", slide1),
        ]);
        let preview = preview_document_text(&archive, "pptx", 1000).unwrap();
        assert_eq!(preview.content, "First\nSlide\n\nSecond slide\n\nTenth");
    }

    #[test]
    fn epub_preview_skips_scripts_and_decodes_entities() {
        let chapter = br#"<html><head><style>p{}</style><title>Title</title></head>
<body><h1>Chapter 1</h1><p>Hello&nbsp;<b>world</b> &#x4e2d;</p><script>bad()</script><p>End</p></body></html>"#;
        let archive = stored_zip(&[("OEBPS/chapter1.xhtml", chapter)]);
        let preview = preview_document_text(&archive, "epub", 1000).unwrap();
        assert!(preview.content.contains("Chapter 1"));
        assert!(
            preview.content.contains("Hello world 中"),
            "{:?}",
            preview.content
        );
        assert!(preview.content.contains("End"));
        assert!(!preview.content.contains("bad()"));
        assert!(!preview.content.contains("p{}"));
    }

    #[test]
    fn unsupported_or_malformed_packages_have_no_preview() {
        assert!(preview_document_text(b"not a zip", "docx", 100).is_none());
        let archive = stored_zip(&[("word/document.xml", b"<doc>text</doc>")]);
        assert!(preview_document_text(&archive, "pdf", 100).is_none());
        assert!(
            preview_document_text(&archive, "docx", 0)
                .unwrap()
                .truncated
        );
    }
}
