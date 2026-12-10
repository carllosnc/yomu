//! Reader for `.epub`, `.mobi`, `.txt`, and `.md` books.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use crate::error::{Result, YomuError};
use crate::library::MediaFormat;
use crate::reader::epub_parse::{
    extract_xhtml_title, parent_zip_dir, parse_container_opf_path, parse_opf, parse_xhtml_blocks,
};
use crate::reader::epub_sanitize::{decode_text_bytes, percent_decode};
use crate::reader::epub_toc::{parse_nav_toc, parse_ncx_toc};
use crate::reader::mobi_parse::{index_mobi, read_mobi_cover, read_mobi_section_html};

/// Inline font and link style extracted from HTML emphasis, strong, and anchor tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineStyleKind {
    /// Italic text (`<i>`, `<em>`, `<cite>`).
    Italic,
    /// Bold text (`<b>`, `<strong>`).
    Bold,
    /// Combined bold and italic text.
    BoldItalic,
    /// Hyperlink text (`<a href="...">`).
    Link,
    /// Italic hyperlink text.
    LinkItalic,
    /// Bold hyperlink text.
    LinkBold,
    /// Combined bold and italic hyperlink text.
    LinkBoldItalic,
}

/// Byte-range inline style span within a [`TextBlock::RichParagraph`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSpan {
    /// Inclusive UTF-8 start byte offset in `text`.
    pub start: usize,
    /// Exclusive UTF-8 end byte offset in `text`.
    pub end: usize,
    /// Inline style applied to `start..end`.
    pub style: InlineStyleKind,
}

/// A structured content block within a book chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextBlock {
    /// Section heading (`level` 1..=6).
    Heading {
        /// Heading level (1 = h1, 2 = h2, etc.).
        level: u8,
        /// Plain heading text.
        text: String,
    },
    /// Body paragraph.
    Paragraph(String),
    /// Body paragraph with inline HTML emphasis/bold spans.
    RichParagraph {
        /// Normalized plain text.
        text: String,
        /// Sorted, non-overlapping inline style spans.
        spans: Vec<TextSpan>,
    },
    /// Block quote.
    Quote(String),
    /// Bulleted or numbered list item.
    ListItem {
        /// Display marker (e.g. `"•"` or `"1."`).
        marker: String,
        /// Item body text.
        text: String,
    },
    /// Horizontal section/scene divider (`<hr>` or `---`).
    Separator,
    /// Embedded image reference.
    ImageRef {
        /// Normalized resource path inside the book archive.
        href: String,
        /// Alternative text.
        alt: String,
    },
}

/// A parsed chapter with title and structured blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// Chapter title.
    pub title: String,
    /// Ordered content blocks.
    pub blocks: Vec<TextBlock>,
    /// Mapping from XHTML element `id`/`name` anchor to the first block index at or after it.
    pub anchors: HashMap<String, usize>,
}

/// Table of contents entry pointing to a chapter index and optional anchor fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// Display title in the table of contents.
    pub title: String,
    /// Zero-based index into the book's chapters.
    pub chapter_index: usize,
    /// Optional `#fragment` anchor inside the chapter's XHTML file.
    pub fragment: Option<String>,
    /// Zero-based nesting depth in the table of contents hierarchy.
    pub depth: usize,
}

/// Extracted book metadata.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BookMetadata {
    /// Book title, if present in metadata.
    pub title: Option<String>,
    /// Book author, if present in metadata.
    pub author: Option<String>,
    /// Normalized archive path to the cover image, if any.
    pub cover_href: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BookFormat {
    Epub,
    Mobi,
    Txt,
    Md,
}

/// Reads `.epub`, `.mobi`, `.txt`, and `.md` books into structured chapters.
#[derive(Debug, Clone)]
pub struct TextBookReader {
    path: PathBuf,
    format: BookFormat,
    metadata: BookMetadata,
    spine_hrefs: Vec<String>,
    toc: Vec<TocEntry>,
}

impl TextBookReader {
    /// Opens an `.epub`, `.mobi`, `.txt`, or `.md` file.
    pub fn open(path: &Path) -> Result<Self> {
        let format = match MediaFormat::from_path(path) {
            Some(MediaFormat::Epub) => BookFormat::Epub,
            Some(MediaFormat::Mobi) => BookFormat::Mobi,
            Some(MediaFormat::Txt) => BookFormat::Txt,
            Some(MediaFormat::Md) => BookFormat::Md,
            _ => {
                return Err(YomuError::InvalidState(format!(
                    "unsupported book format: {}",
                    path.display()
                )));
            }
        };

        if format == BookFormat::Mobi {
            let indexed = index_mobi(path)?;
            return Ok(Self {
                path: path.to_path_buf(),
                format,
                metadata: indexed.metadata,
                spine_hrefs: indexed.spine_hrefs,
                toc: indexed.toc,
            });
        }

        if format != BookFormat::Epub {
            let title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string);
            return Ok(Self {
                path: path.to_path_buf(),
                format,
                metadata: BookMetadata {
                    title: title.clone(),
                    author: None,
                    cover_href: None,
                },
                spine_hrefs: vec!["main".to_string()],
                toc: vec![TocEntry {
                    title: title.unwrap_or_else(|| "Document".to_string()),
                    chapter_index: 0,
                    fragment: None,
                    depth: 0,
                }],
            });
        }

        let file = fs::File::open(path)?;
        let mut archive = ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
        let container_xml = read_zip_string(&mut archive, "META-INF/container.xml")?;
        let opf_path = parse_container_opf_path(&container_xml)?;
        let opf_xml = read_zip_string(&mut archive, &opf_path)?;
        let opf_dir = parent_zip_dir(&opf_path);

        let opf = parse_opf(&opf_xml, &opf_dir)?;
        let toc = build_epub_toc(
            &mut archive,
            &opf.spine_hrefs,
            opf.nav_href.as_deref(),
            opf.ncx_href.as_deref(),
        );

        Ok(Self {
            path: path.to_path_buf(),
            format,
            metadata: opf.metadata,
            spine_hrefs: opf.spine_hrefs,
            toc,
        })
    }

    /// Returns parsed book metadata.
    pub fn metadata(&self) -> &BookMetadata {
        &self.metadata
    }

    /// Returns table of contents entries.
    pub fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    /// Returns the total number of chapters.
    pub fn chapter_count(&self) -> usize {
        self.spine_hrefs.len()
    }

    /// Parses and returns the chapter at `index`.
    pub fn chapter(&self, index: usize) -> Result<Chapter> {
        let Some(href) = self.spine_hrefs.get(index) else {
            return Err(YomuError::InvalidState(format!(
                "chapter index {index} out of bounds ({})",
                self.spine_hrefs.len()
            )));
        };

        let title = self
            .toc
            .get(index)
            .map(|t| t.title.clone())
            .unwrap_or_else(|| format!("Chapter {}", index + 1));

        match self.format {
            BookFormat::Txt => {
                let text = fs::read_to_string(&self.path)?;
                Ok(Chapter {
                    title,
                    blocks: parse_plain_text(&text),
                    anchors: HashMap::new(),
                })
            }
            BookFormat::Md => {
                let text = fs::read_to_string(&self.path)?;
                Ok(Chapter {
                    title,
                    blocks: parse_markdown(&text),
                    anchors: HashMap::new(),
                })
            }
            BookFormat::Mobi => {
                let html = read_mobi_section_html(&self.path, index)?;
                let (blocks, anchors) = parse_xhtml_blocks(&html, "").unwrap_or_default();
                Ok(Chapter {
                    title,
                    blocks,
                    anchors,
                })
            }
            BookFormat::Epub => {
                let file = fs::File::open(&self.path)?;
                let mut archive =
                    ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
                let html = read_zip_string(&mut archive, href)?;
                let chapter_dir = parent_zip_dir(href);
                let parsed_title = extract_xhtml_title(&html).unwrap_or(title);
                let (blocks, anchors) = parse_xhtml_blocks(&html, &chapter_dir)?;
                Ok(Chapter {
                    title: parsed_title,
                    blocks,
                    anchors,
                })
            }
        }
    }

    /// Reads raw bytes for an embedded resource (e.g. an image) by normalized href.
    pub fn resource_bytes(&self, href: &str) -> Result<Vec<u8>> {
        if self.format != BookFormat::Epub {
            return Err(YomuError::InvalidState(
                "non-epub books do not contain archive resources".into(),
            ));
        }
        let file = fs::File::open(&self.path)?;
        let mut archive = ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
        read_zip_bytes(&mut archive, href)
    }

    /// Reads raw bytes for the book cover image, if available.
    pub fn cover_bytes(&self) -> Result<Option<Vec<u8>>> {
        if self.format == BookFormat::Mobi {
            return read_mobi_cover(&self.path);
        }
        match &self.metadata.cover_href {
            Some(href) => self.resource_bytes(href).map(Some),
            None => Ok(None),
        }
    }
}

fn build_epub_toc(
    archive: &mut ZipArchive<fs::File>,
    spine_hrefs: &[String],
    nav_href: Option<&str>,
    ncx_href: Option<&str>,
) -> Vec<TocEntry> {
    let nav_entries = nav_href
        .and_then(|href| {
            let xml = read_zip_string(archive, href).ok()?;
            let dir = parent_zip_dir(href);
            Some(parse_nav_toc(&xml, &dir))
        })
        .unwrap_or_default();

    let raw_entries = if !nav_entries.is_empty() {
        nav_entries
    } else {
        ncx_href
            .and_then(|href| {
                let xml = read_zip_string(archive, href).ok()?;
                let dir = parent_zip_dir(href);
                Some(parse_ncx_toc(&xml, &dir))
            })
            .unwrap_or_default()
    };

    let mapped: Vec<TocEntry> = raw_entries
        .into_iter()
        .filter_map(|entry| {
            let chapter_index = spine_hrefs
                .iter()
                .position(|s| s.eq_ignore_ascii_case(&entry.href))?;
            Some(TocEntry {
                title: entry.title,
                chapter_index,
                fragment: entry.fragment,
                depth: entry.depth,
            })
        })
        .collect();

    if !mapped.is_empty() {
        return mapped;
    }

    spine_hrefs
        .iter()
        .enumerate()
        .map(|(idx, href)| {
            let title = read_zip_string(archive, href)
                .ok()
                .and_then(|html| extract_xhtml_title(&html))
                .unwrap_or_else(|| format!("Chapter {}", idx + 1));
            TocEntry {
                title,
                chapter_index: idx,
                fragment: None,
                depth: 0,
            }
        })
        .collect()
}

fn read_zip_bytes(archive: &mut ZipArchive<fs::File>, name: &str) -> Result<Vec<u8>> {
    let resolved_name = resolve_zip_entry_name(archive, name);
    let mut entry = archive
        .by_name(&resolved_name)
        .map_err(|e| YomuError::Archive(format!("{name}: {e}")))?;
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf)?;
    Ok(buf)
}

fn resolve_zip_entry_name(archive: &ZipArchive<fs::File>, name: &str) -> String {
    let normalized = percent_decode(name).replace('\\', "/");
    let trimmed = normalized.trim_start_matches('/');
    let mut exact_ci: Option<String> = None;

    for entry_name in archive.file_names().filter_map(|n| n.ok()) {
        if entry_name == name || entry_name == trimmed {
            return entry_name.to_string();
        }
        let entry_norm = entry_name.replace('\\', "/");
        if entry_norm
            .trim_start_matches('/')
            .eq_ignore_ascii_case(trimmed)
            && exact_ci.is_none()
        {
            exact_ci = Some(entry_name.to_string());
        }
    }

    exact_ci.unwrap_or_else(|| trimmed.to_string())
}

fn read_zip_string(archive: &mut ZipArchive<fs::File>, name: &str) -> Result<String> {
    let bytes = read_zip_bytes(archive, name)?;
    Ok(decode_text_bytes(&bytes))
}

fn parse_plain_text(text: &str) -> Vec<TextBlock> {
    text.split("\n\n")
        .map(|chunk| chunk.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .map(TextBlock::Paragraph)
        .collect()
}

fn parse_markdown(text: &str) -> Vec<TextBlock> {
    let mut blocks = Vec::new();
    let mut para_buf = Vec::new();

    let flush_para = |buf: &mut Vec<String>, out: &mut Vec<TextBlock>| {
        if !buf.is_empty() {
            out.push(TextBlock::Paragraph(buf.join(" ")));
            buf.clear();
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush_para(&mut para_buf, &mut blocks);
        } else if let Some(rest) = line.strip_prefix('#') {
            flush_para(&mut para_buf, &mut blocks);
            let hashes = 1 + rest.chars().take_while(|&c| c == '#').count();
            let level = hashes.min(6) as u8;
            let heading = rest.trim_start_matches('#').trim().to_string();
            if !heading.is_empty() {
                blocks.push(TextBlock::Heading {
                    level,
                    text: heading,
                });
            }
        } else if let Some(quote) = line.strip_prefix('>') {
            flush_para(&mut para_buf, &mut blocks);
            let q = quote.trim().to_string();
            if !q.is_empty() {
                blocks.push(TextBlock::Quote(q));
            }
        } else if is_markdown_separator(line) {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(TextBlock::Separator);
        } else if let Some((marker, item)) = parse_markdown_list_item(line) {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(TextBlock::ListItem { marker, text: item });
        } else {
            para_buf.push(line.to_string());
        }
    }
    flush_para(&mut para_buf, &mut blocks);
    blocks
}

fn is_markdown_separator(line: &str) -> bool {
    let trimmed = line.replace(' ', "");
    trimmed.len() >= 3
        && (trimmed.chars().all(|c| c == '-')
            || trimmed.chars().all(|c| c == '*')
            || trimmed.chars().all(|c| c == '_'))
}

fn parse_markdown_list_item(line: &str) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        let item = rest.trim().to_string();
        return (!item.is_empty()).then(|| ("•".into(), item));
    }
    let digits_end = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_end > 0
        && let Some(rest) = line[digits_end..].strip_prefix(". ")
    {
        let item = rest.trim().to_string();
        if !item.is_empty() {
            return Some((format!("{}.", &line[..digits_end]), item));
        }
    }
    None
}

#[cfg(test)]
#[path = "text_book_tests.rs"]
mod tests;
