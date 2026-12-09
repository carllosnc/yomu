//! Encoding, URI, entity, and lenient XML/XHTML sanitization helpers for EPUBs.

use roxmltree::{Document, ParsingOptions};

use crate::error::{Result, YomuError};
use crate::reader::text_book::TextBlock;

/// Decodes raw archive text bytes into a `String`, handling UTF-8, UTF-16 BOMs,
/// and falling back to Windows-1252 / Latin-1 for legacy EPUBs.
pub(super) fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        if let Ok(s) = std::str::from_utf8(&bytes[3..]) {
            return s.to_string();
        }
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true);
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false);
    }

    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.strip_prefix('\u{FEFF}').unwrap_or(s).to_string();
    }

    bytes.iter().map(|&b| windows_1252_char(b)).collect()
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let (chunks, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = chunks
        .iter()
        .map(|&c| {
            if little_endian {
                u16::from_le_bytes(c)
            } else {
                u16::from_be_bytes(c)
            }
        })
        .collect();
    let s = String::from_utf16_lossy(&units);
    s.strip_prefix('\u{FEFF}').unwrap_or(&s).to_string()
}

fn windows_1252_char(b: u8) -> char {
    match b {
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
        _ => b as char,
    }
}

/// Strips `#fragment` and `?query` suffixes from a relative EPUB href.
pub(super) fn strip_fragment_and_query(href: &str) -> &str {
    let without_frag = href.split('#').next().unwrap_or(href);
    without_frag.split('?').next().unwrap_or(without_frag)
}

/// Decodes percent-encoded `%XX` sequences in an EPUB URI/path.
pub(super) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Normalizes XML/XHTML entities and prepares a string for `roxmltree`.
pub(super) fn sanitize_xml_entities(input: &str) -> String {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx + 1..];

        if let Some(semi_idx) = after_amp.find(';')
            && semi_idx > 0
            && semi_idx <= 16
        {
            let entity = &after_amp[..semi_idx];
            if is_valid_xml_entity(entity) {
                out.push('&');
                out.push_str(entity);
                out.push(';');
                rest = &after_amp[semi_idx + 1..];
                continue;
            }
            if let Some(code) = html_entity_code(entity) {
                out.push_str(&format!("&#{code};"));
                rest = &after_amp[semi_idx + 1..];
                continue;
            }
        }

        out.push_str("&amp;");
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

fn is_valid_xml_entity(entity: &str) -> bool {
    if matches!(entity, "amp" | "lt" | "gt" | "quot" | "apos") {
        return true;
    }
    if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        return !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if let Some(dec) = entity.strip_prefix('#') {
        return !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn html_entity_code(entity: &str) -> Option<u32> {
    let code = match entity {
        "nbsp" => 160,
        "iexcl" => 161,
        "cent" => 162,
        "pound" => 163,
        "curren" => 164,
        "yen" => 165,
        "brvbar" => 166,
        "sect" => 167,
        "uml" => 168,
        "copy" => 169,
        "ordf" => 170,
        "laquo" => 171,
        "not" => 172,
        "shy" => 173,
        "reg" => 174,
        "macr" => 175,
        "deg" => 176,
        "plusmn" => 177,
        "sup2" => 178,
        "sup3" => 179,
        "acute" => 180,
        "micro" => 181,
        "para" => 182,
        "middot" => 183,
        "cedil" => 184,
        "sup1" => 185,
        "ordm" => 186,
        "raquo" => 187,
        "frac14" => 188,
        "frac12" => 189,
        "frac34" => 190,
        "iquest" => 191,
        "Agrave" => 192,
        "Aacute" => 193,
        "Acirc" => 194,
        "Atilde" => 195,
        "Auml" => 196,
        "Aring" => 197,
        "AElig" => 198,
        "Ccedil" => 199,
        "Egrave" => 200,
        "Eacute" => 201,
        "Ecirc" => 202,
        "Euml" => 203,
        "Igrave" => 204,
        "Iacute" => 205,
        "Icirc" => 206,
        "Iuml" => 207,
        "Ntilde" => 209,
        "Ograve" => 210,
        "Oacute" => 211,
        "Ocirc" => 212,
        "Otilde" => 213,
        "Ouml" => 214,
        "times" => 215,
        "Oslash" => 216,
        "Ugrave" => 217,
        "Uacute" => 218,
        "Ucirc" => 219,
        "Uuml" => 220,
        "Yacute" => 221,
        "szlig" => 223,
        "agrave" => 224,
        "aacute" => 225,
        "acirc" => 226,
        "atilde" => 227,
        "auml" => 228,
        "aring" => 229,
        "aelig" => 230,
        "ccedil" => 231,
        "egrave" => 232,
        "eacute" => 233,
        "ecirc" => 234,
        "euml" => 235,
        "igrave" => 236,
        "iacute" => 237,
        "icirc" => 238,
        "iuml" => 239,
        "ntilde" => 241,
        "ograve" => 242,
        "oacute" => 243,
        "ocirc" => 244,
        "otilde" => 245,
        "ouml" => 246,
        "divide" => 247,
        "oslash" => 248,
        "ugrave" => 249,
        "uacute" => 250,
        "ucirc" => 251,
        "uuml" => 252,
        "yacute" => 253,
        "yuml" => 255,
        "OElig" => 338,
        "oelig" => 339,
        "Scaron" => 352,
        "scaron" => 353,
        "Yuml" => 376,
        "ensp" => 8194,
        "emsp" => 8195,
        "thinsp" => 8201,
        "zwnj" => 8204,
        "zwj" => 8205,
        "ndash" => 8211,
        "mdash" => 8212,
        "lsquo" => 8216,
        "rsquo" => 8217,
        "sbquo" => 8218,
        "ldquo" => 8220,
        "rdquo" => 8221,
        "bdquo" => 8222,
        "dagger" => 8224,
        "Dagger" => 8225,
        "bull" => 8226,
        "hellip" => 8230,
        "permil" => 8240,
        "lsaquo" => 8249,
        "rsaquo" => 8250,
        "euro" => 8364,
        "trade" => 8482,
        _ => return None,
    };
    Some(code)
}

/// Strips `<!DOCTYPE ...>` declarations and self-closes HTML5 void tags.
pub(super) fn repair_html5_for_xml(input: &str) -> String {
    let without_doctype = strip_doctype(input);
    self_close_void_tags(&without_doctype)
}

fn strip_doctype(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let Some(start) = lower.find("<!doctype") else {
        return input.to_string();
    };
    let bytes = input.as_bytes();
    let mut i = start + 9;
    let mut bracket_depth = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'[' => bracket_depth += 1,
                b']' => bracket_depth = bracket_depth.saturating_sub(1),
                b'>' if bracket_depth == 0 => {
                    let mut out = String::with_capacity(input.len());
                    out.push_str(&input[..start]);
                    out.push_str(&input[i + 1..]);
                    return out;
                }
                _ => {}
            }
        }
        i += 1;
    }
    input.to_string()
}

fn self_close_void_tags(input: &str) -> String {
    const VOID_TAGS: &[&str] = &[
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr",
    ];
    let mut out = String::with_capacity(input.len() + 32);
    let mut rest = input;

    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let after_lt = &rest[lt..];
        let Some(gt) = find_tag_end(after_lt) else {
            out.push_str(after_lt);
            return out;
        };
        let tag_slice = &after_lt[..=gt];
        let inner = &tag_slice[1..tag_slice.len() - 1];
        let tag_name = inner
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        if !inner.starts_with('!')
            && !inner.starts_with('?')
            && !inner.starts_with('/')
            && VOID_TAGS.contains(&tag_name.as_str())
            && !inner.trim_end().ends_with('/')
        {
            out.push_str(&tag_slice[..tag_slice.len() - 1]);
            out.push_str("/>");
        } else {
            out.push_str(tag_slice);
        }
        rest = &after_lt[gt + 1..];
    }
    out.push_str(rest);
    out
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, &b) in s.as_bytes().iter().enumerate().skip(1) {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(idx);
        }
    }
    None
}

/// Parses XML/XHTML with entity normalization, DTD support, and HTML5 void-tag repair.
pub(super) fn parse_xml_with_repair<F, T>(raw: &str, f: F) -> Result<T>
where
    F: Fn(&Document<'_>) -> Result<T>,
{
    let opts = ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::MAX,
    };
    let sanitized = sanitize_xml_entities(raw);
    if let Ok(doc) = Document::parse_with_options(&sanitized, opts) {
        return f(&doc);
    }

    let repaired = repair_html5_for_xml(&sanitized);
    let doc = Document::parse_with_options(&repaired, opts)
        .map_err(|e| YomuError::Parse(e.to_string()))?;
    f(&doc)
}

/// Last-resort plain-text extraction when an EPUB XHTML file is too malformed for XML parsing.
pub(super) fn strip_html_tags_fallback(html: &str) -> Vec<TextBlock> {
    let sanitized = sanitize_xml_entities(html);
    let mut out = String::with_capacity(sanitized.len());
    let mut in_tag = false;
    for ch in sanitized.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push('\n');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .map(TextBlock::Paragraph)
        .collect()
}
