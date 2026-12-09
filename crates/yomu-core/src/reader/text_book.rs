//! Reader for `.epub`, `.txt`, and `.md` books.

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
    /// Block quote.
    Quote(String),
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
    Txt,
    Md,
}

/// Reads `.epub`, `.txt`, and `.md` books into structured chapters.
#[derive(Debug, Clone)]
pub struct TextBookReader {
    path: PathBuf,
    format: BookFormat,
    metadata: BookMetadata,
    spine_hrefs: Vec<String>,
    toc: Vec<TocEntry>,
}

impl TextBookReader {
    /// Opens an `.epub`, `.txt`, or `.md` file.
    pub fn open(path: &Path) -> Result<Self> {
        let format = match MediaFormat::from_path(path) {
            Some(MediaFormat::Epub) => BookFormat::Epub,
            Some(MediaFormat::Txt) => BookFormat::Txt,
            Some(MediaFormat::Md) => BookFormat::Md,
            _ => {
                return Err(YomuError::InvalidState(format!(
                    "unsupported book format: {}",
                    path.display()
                )));
            }
        };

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

    for entry_name in archive.file_names() {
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
        } else {
            para_buf.push(line.to_string());
        }
    }
    flush_para(&mut para_buf, &mut blocks);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    fn create_minimal_epub(path: &Path) {
        let file = fs::File::create(path).expect("create epub");
        let mut zip = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default();

        let container_xml = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

        let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Duna</dc:title>
    <dc:creator>Frank Herbert</dc:creator>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-img" href="images/cover.png" media-type="image/png" properties="cover-image"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#;

        let ch1 = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>Chapter 1</title></head>
  <body>
    <h1>Arrakis</h1>
    <p>Fear is the mind-killer.</p>
    <blockquote>Walk without rhythm.</blockquote>
    <img src="images/cover.png" alt="Cover"/>
  </body>
</html>"#;

        for (name, content) in [
            ("mimetype", b"application/epub+zip".as_slice()),
            ("META-INF/container.xml", container_xml.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/ch1.xhtml", ch1.as_bytes()),
            ("OEBPS/images/cover.png", b"pngbytes".as_slice()),
        ] {
            zip.start_file(name, opts).expect("start");
            zip.write_all(content).expect("write");
        }
        zip.finish().expect("finish");
    }

    #[test]
    fn opens_minimal_epub_extracts_metadata_toc_and_blocks() {
        let dir = TempDir::new().expect("tempdir");
        let epub = dir.path().join("duna.epub");
        create_minimal_epub(&epub);

        let reader = TextBookReader::open(&epub).expect("open epub");
        assert_eq!(reader.metadata().title.as_deref(), Some("Duna"));
        assert_eq!(reader.metadata().author.as_deref(), Some("Frank Herbert"));
        assert_eq!(reader.chapter_count(), 1);
        assert_eq!(reader.toc().len(), 1);
        assert_eq!(
            reader.cover_bytes().expect("cover"),
            Some(b"pngbytes".to_vec())
        );

        let ch = reader.chapter(0).expect("chapter 0");
        assert_eq!(ch.title, "Chapter 1");
        assert_eq!(
            ch.blocks,
            vec![
                TextBlock::Heading {
                    level: 1,
                    text: "Arrakis".into(),
                },
                TextBlock::Paragraph("Fear is the mind-killer.".into()),
                TextBlock::Quote("Walk without rhythm.".into()),
                TextBlock::ImageRef {
                    href: "OEBPS/images/cover.png".into(),
                    alt: "Cover".into(),
                },
            ]
        );
    }

    #[test]
    fn opens_txt_and_markdown_files() {
        let dir = TempDir::new().expect("tempdir");
        let md = dir.path().join("notes.md");
        fs::write(&md, "# Title\n\nFirst paragraph.\n\n> A wise quote\n").expect("write md");

        let reader = TextBookReader::open(&md).expect("open md");
        assert_eq!(reader.chapter_count(), 1);
        let ch = reader.chapter(0).expect("chapter");
        assert_eq!(
            ch.blocks,
            vec![
                TextBlock::Heading {
                    level: 1,
                    text: "Title".into(),
                },
                TextBlock::Paragraph("First paragraph.".into()),
                TextBlock::Quote("A wise quote".into()),
            ]
        );
    }

    #[test]
    fn corrupted_epub_returns_error() {
        let dir = TempDir::new().expect("tempdir");
        let bad = dir.path().join("bad.epub");
        fs::write(&bad, b"corrupted").expect("write");
        assert!(TextBookReader::open(&bad).is_err());
    }
}
