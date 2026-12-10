//! MOBI format parsing helpers for [`super::text_book::TextBookReader`].

use std::fs;
use std::path::Path;

use mobi::Mobi;
use mobi::headers::{Compression, Encryption, ExthRecord, TextEncoding};

use crate::error::{Result, YomuError};
use crate::reader::epub_parse::extract_xhtml_title;
use crate::reader::epub_sanitize::windows_1252_char;
use crate::reader::text_book::{BookMetadata, TocEntry};

/// Parsed MOBI metadata, section titles, and table of contents.
pub(super) struct MobiIndex {
    pub metadata: BookMetadata,
    pub spine_hrefs: Vec<String>,
    pub toc: Vec<TocEntry>,
}

/// Opens a `.mobi` file, validates that it is DRM-free, and indexes its metadata and sections.
pub(super) fn index_mobi(path: &Path) -> Result<MobiIndex> {
    let (raw_bytes, mobi) = open_unencrypted_mobi(path)?;
    let title = non_empty(mobi.title()).or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
    });
    let author = mobi.author().and_then(non_empty);
    let cover_href = extract_cover_bytes(&mobi).map(|_| "mobi-cover".to_string());

    let html = decode_mobi_html(&raw_bytes, &mobi);
    let sections = split_mobi_sections(&html);
    let section_count = sections.len().max(1);

    let mut spine_hrefs = Vec::with_capacity(section_count);
    let mut toc = Vec::with_capacity(section_count);

    for (idx, section_html) in sections.iter().enumerate() {
        spine_hrefs.push(format!("mobi://{idx}"));
        let section_title = extract_section_title(section_html).unwrap_or_else(|| {
            if section_count == 1 {
                title.clone().unwrap_or_else(|| "Document".to_string())
            } else {
                format!("Section {}", idx + 1)
            }
        });
        toc.push(TocEntry {
            title: section_title,
            chapter_index: idx,
            fragment: None,
            depth: 0,
        });
    }

    if spine_hrefs.is_empty() {
        spine_hrefs.push("mobi://0".to_string());
        toc.push(TocEntry {
            title: title.clone().unwrap_or_else(|| "Document".to_string()),
            chapter_index: 0,
            fragment: None,
            depth: 0,
        });
    }

    Ok(MobiIndex {
        metadata: BookMetadata {
            title,
            author,
            cover_href,
        },
        spine_hrefs,
        toc,
    })
}

/// Loads the raw HTML for section `index` from a `.mobi` file.
pub(super) fn read_mobi_section_html(path: &Path, index: usize) -> Result<String> {
    let (raw_bytes, mobi) = open_unencrypted_mobi(path)?;
    let html = decode_mobi_html(&raw_bytes, &mobi);
    let sections = split_mobi_sections(&html);
    sections
        .into_iter()
        .nth(index)
        .ok_or_else(|| YomuError::InvalidState(format!("mobi section index {index} out of bounds")))
}

/// Reads the cover image bytes from a `.mobi` file, if present.
pub(super) fn read_mobi_cover(path: &Path) -> Result<Option<Vec<u8>>> {
    let (_raw_bytes, mobi) = open_unencrypted_mobi(path)?;
    Ok(extract_cover_bytes(&mobi))
}

fn open_unencrypted_mobi(path: &Path) -> Result<(Vec<u8>, Mobi)> {
    let bytes = fs::read(path)?;
    let mobi = Mobi::new(&bytes).map_err(|e| YomuError::Parse(e.to_string()))?;
    if mobi.encryption() != Encryption::No {
        return Err(YomuError::InvalidState(
            "DRM-protected MOBI files are not supported".into(),
        ));
    }
    Ok((bytes, mobi))
}

/// Decompresses all readable text records into one contiguous byte buffer before decoding
/// UTF-8 / Windows-1252, preventing split multi-byte characters and stripping trailing record
/// metadata indicated by `extra_record_data_flags`.
fn decode_mobi_html(raw_bytes: &[u8], mobi: &Mobi) -> String {
    let compression = mobi.compression();
    if compression == Compression::Huff {
        return mobi.content_as_string_lossy().replace('\0', "");
    }

    let raw_slices = collect_record_slices(raw_bytes, mobi);
    let extra_flags = read_extra_record_data_flags(mobi, &raw_slices);
    let range = mobi.readable_records_range();
    let end = range.end.min(raw_slices.len());
    let start = range.start.min(end);

    let mut decoded_bytes = Vec::with_capacity((end - start) * 4096);
    for rec in &raw_slices[start..end] {
        let stripped = strip_extra_record_data(rec, extra_flags);
        match compression {
            Compression::No => decoded_bytes.extend_from_slice(stripped),
            Compression::PalmDoc => decompress_palmdoc(stripped, &mut decoded_bytes),
            Compression::Huff => {}
        }
    }

    let text = match mobi.text_encoding() {
        TextEncoding::CP1252 => decoded_bytes
            .iter()
            .map(|&b| windows_1252_char(b))
            .collect::<String>(),
        TextEncoding::UTF8 | TextEncoding::Unknown(_) => {
            String::from_utf8_lossy(&decoded_bytes).into_owned()
        }
    };
    text.replace('\0', "")
}

/// Slices PDB records directly from the original file bytes using their header offsets,
/// avoiding `mobi::Mobi::content` (which zero-fills bytes before `EXTH`) and `raw_records()`.
fn collect_record_slices<'a>(raw_bytes: &'a [u8], mobi: &Mobi) -> Vec<&'a [u8]> {
    let recs = &mobi.metadata.records.records;
    let total = raw_bytes.len();
    let mut slices = Vec::with_capacity(recs.len());
    for (i, rec) in recs.iter().enumerate() {
        let start = (rec.offset as usize).min(total);
        let end = recs
            .get(i + 1)
            .map(|next| (next.offset as usize).min(total))
            .unwrap_or(total);
        if start <= end {
            slices.push(&raw_bytes[start..end]);
        } else {
            slices.push(&[]);
        }
    }
    slices
}

fn read_extra_record_data_flags(mobi: &Mobi, records: &[&[u8]]) -> u32 {
    if mobi.metadata.mobi.header_length < 228 {
        return 0;
    }
    let Some(&rec0) = records.first() else {
        return 0;
    };
    if rec0.len() < 244 || &rec0[16..20] != b"MOBI" {
        return 0;
    }
    u32::from_be_bytes([rec0[240], rec0[241], rec0[242], rec0[243]])
}

fn strip_extra_record_data(mut data: &[u8], flags: u32) -> &[u8] {
    if flags == 0 || data.is_empty() {
        return data;
    }

    for _ in 0..(flags >> 1).count_ones() {
        let Some(size) = read_trailing_vwi(data) else {
            break;
        };
        if size == 0 || size > data.len() {
            break;
        }
        data = &data[..data.len() - size];
    }

    if (flags & 1) != 0
        && let Some(&last) = data.last()
    {
        let overlap = ((last & 0x03) as usize) + 1;
        if overlap <= data.len() {
            data = &data[..data.len() - overlap];
        }
    }

    data
}

fn read_trailing_vwi(data: &[u8]) -> Option<usize> {
    if data.is_empty() {
        return None;
    }
    let mut size = 0usize;
    let mut shift = 0u32;
    for &b in data.iter().rev().take(4) {
        size |= ((b & 0x7F) as usize) << shift;
        shift += 7;
        if (b & 0x80) != 0 {
            return Some(size);
        }
    }
    Some(size)
}

fn decompress_palmdoc(input: &[u8], out: &mut Vec<u8>) {
    let mut i = 0usize;
    while i < input.len() {
        let byte = input[i];
        i += 1;
        match byte {
            0x00 | 0x09..=0x7F => out.push(byte),
            0x01..=0x08 => {
                let count = (byte as usize).min(input.len() - i);
                out.extend_from_slice(&input[i..i + count]);
                i += count;
            }
            0x80..=0xBF => {
                if i >= input.len() {
                    break;
                }
                let next = input[i];
                i += 1;
                let pair = ((byte as usize) << 8) | (next as usize);
                let distance = (pair >> 3) & 0x07FF;
                let length = (pair & 0x0007) + 3;
                if distance == 0 || distance > out.len() {
                    continue;
                }
                for _ in 0..length {
                    let src = out[out.len() - distance];
                    out.push(src);
                }
            }
            0xC0..=0xFF => {
                out.push(b' ');
                out.push(byte ^ 0x80);
            }
        }
    }
}

fn extract_cover_bytes(mobi: &Mobi) -> Option<Vec<u8>> {
    let raw = mobi.raw_records();
    let records = raw.records();
    let first_image = mobi.metadata.mobi.first_image_index as usize;

    if let Some(offset_bytes) = mobi
        .metadata
        .exth
        .records
        .get(&ExthRecord::CoverOffset)
        .and_then(|vals| vals.first())
        && offset_bytes.len() >= 4
    {
        let offset = u32::from_be_bytes([
            offset_bytes[0],
            offset_bytes[1],
            offset_bytes[2],
            offset_bytes[3],
        ]);
        if offset != u32::MAX
            && let Some(idx) = first_image.checked_add(offset as usize)
            && let Some(rec) = records.get(idx)
            && !rec.content.is_empty()
        {
            return Some(rec.content.to_vec());
        }
    }

    mobi.image_records()
        .into_iter()
        .find(|r| !r.content.is_empty())
        .map(|r| r.content.to_vec())
}

/// Splits MOBI HTML on `<mbp:pagebreak...>` markers, strips outer document wrappers,
/// drops empty/anchor-only sections, and wraps each fragment in `<div>...</div>`.
pub(super) fn split_mobi_sections(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let needle = "<mbp:pagebreak";
    let mut parts = Vec::new();
    let mut start = 0usize;

    while let Some(rel_pos) = lower[start..].find(needle) {
        let tag_start = start + rel_pos;
        if let Some(cleaned) = prepare_section_fragment(&html[start..tag_start]) {
            parts.push(cleaned);
        }
        if let Some(rel_end) = lower[tag_start..].find('>') {
            start = tag_start + rel_end + 1;
        } else {
            start = html.len();
            break;
        }
    }

    if start < html.len()
        && let Some(cleaned) = prepare_section_fragment(&html[start..])
    {
        parts.push(cleaned);
    }

    if parts.is_empty() {
        vec![format!("<div>{}</div>", strip_outer_html_wrappers(html))]
    } else {
        parts
    }
}

fn prepare_section_fragment(raw: &str) -> Option<String> {
    let stripped = strip_outer_html_wrappers(raw);
    let trimmed = stripped.trim();
    if trimmed.is_empty() || strip_inline_tags(trimmed).is_empty() {
        return None;
    }
    Some(format!("<div>{trimmed}</div>"))
}

fn strip_outer_html_wrappers(raw: &str) -> String {
    let mut s = remove_tag_block(raw, "head");
    for tag in ["<?xml", "<!doctype", "<html", "</html", "<body", "</body"] {
        s = remove_tags_starting_with(&s, tag);
    }
    s
}

fn remove_tag_block(input: &str, tag: &str) -> String {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut current = input.to_string();
    loop {
        let lower = current.to_ascii_lowercase();
        let Some(start) = lower.find(&open_pat) else {
            break;
        };
        let after = lower[start..]
            .find(&close_pat)
            .map(|p| start + p + close_pat.len());
        let end = after.unwrap_or_else(|| {
            lower[start..]
                .find('>')
                .map(|p| start + p + 1)
                .unwrap_or(current.len())
        });
        current.replace_range(start..end, "");
    }
    current
}

fn remove_tags_starting_with(input: &str, prefix: &str) -> String {
    let mut current = input.to_string();
    loop {
        let lower = current.to_ascii_lowercase();
        let Some(start) = lower.find(prefix) else {
            break;
        };
        let after_prefix = start + prefix.len();
        if let Some(next_ch) = lower[after_prefix..].chars().next()
            && !matches!(next_ch, '>' | ' ' | '\t' | '\r' | '\n' | '/')
        {
            break;
        }
        let end = lower[start..]
            .find('>')
            .map(|p| start + p + 1)
            .unwrap_or(current.len());
        current.replace_range(start..end, "");
    }
    current
}

fn extract_section_title(html: &str) -> Option<String> {
    if let Some(title) = extract_xhtml_title(html) {
        return Some(title);
    }
    let lower = html.to_ascii_lowercase();
    for tag in ["<h1", "<h2", "<h3"] {
        if let Some(start) = lower.find(tag)
            && let Some(gt) = lower[start..].find('>')
        {
            let content_start = start + gt + 1;
            let close_tag = format!("</{}", &tag[1..]);
            if let Some(rel_end) = lower[content_start..].find(&close_tag) {
                let raw = &html[content_start..content_start + rel_end];
                let plain = strip_inline_tags(raw);
                if !plain.is_empty() {
                    return Some(plain);
                }
            }
        }
    }
    None
}

fn strip_inline_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn non_empty(s: String) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_mobi_sections_splits_on_pagebreak_tags_and_drops_empty_chunks() {
        let html = "<html><head><title>Book</title></head><body><h1>Intro</h1><p>One</p><mbp:pagebreak/><a id=\"empty\"/><h2>Next</h2><p>Two</p><MBP:PAGEBREAK /><a id=\"blank\"/><MBP:PAGEBREAK /><p>Three</p></body></html>";
        let sections = split_mobi_sections(html);
        assert_eq!(sections.len(), 3);
        assert_eq!(
            extract_section_title(&sections[0]).as_deref(),
            Some("Intro")
        );
        assert_eq!(extract_section_title(&sections[1]).as_deref(), Some("Next"));
        assert_eq!(extract_section_title(&sections[2]), None);
    }

    #[test]
    fn split_mobi_sections_keeps_single_section_without_pagebreak() {
        let html = "<p>Hello world</p>";
        let sections = split_mobi_sections(html);
        assert_eq!(sections, vec!["<div><p>Hello world</p></div>".to_string()]);
    }

    #[test]
    fn palmdoc_decompress_handles_split_utf8_across_records() {
        // "fui…" where '…' is E2 80 A6 split across two PalmDOC records
        let mut out = Vec::new();
        decompress_palmdoc(&[b'f', b'u', b'i', 0x02, 0xE2, 0x80], &mut out);
        decompress_palmdoc(&[0x01, 0xA6], &mut out);
        assert_eq!(String::from_utf8(out).expect("utf8"), "fui…");
    }

    #[test]
    fn strip_extra_record_data_removes_tbs_and_multibyte_overlap() {
        // Payload "abc", followed by 1-byte overlap count (0x01 => 2 bytes: [0xC3, 0x01])
        let rec = [b'a', b'b', b'c', 0xC3, 0x01];
        assert_eq!(strip_extra_record_data(&rec, 0x01), b"abc");

        // Payload "xy", followed by 1-byte overlap ([0x00]) and 2-byte TBS entry ([0x00, 0x82])
        let rec2 = [b'x', b'y', 0x00, 0x00, 0x82];
        assert_eq!(strip_extra_record_data(&rec2, 0x03), b"xy");
    }

    #[test]
    fn fallback_tag_stripper_preserves_inline_tags_in_same_paragraph() {
        let html = "<p>A arte de negociar (<b>DEAL</b>, em inglês) também é um acrônimo.</p>";
        let blocks = crate::reader::epub_sanitize::strip_html_tags_fallback(html);
        assert_eq!(
            blocks,
            vec![crate::reader::text_book::TextBlock::Paragraph(
                "A arte de negociar (DEAL, em inglês) também é um acrônimo.".to_string()
            )]
        );
    }
}
