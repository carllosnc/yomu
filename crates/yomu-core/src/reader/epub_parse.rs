//! EPUB XML/XHTML parsing helpers.

use std::collections::HashMap;

use roxmltree::{Document, Node};

use crate::error::{Result, YomuError};
use crate::reader::text_book::{BookMetadata, TextBlock};

pub(super) fn parent_zip_dir(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    }
}

pub(super) fn join_zip_path(base_dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub(super) fn parse_container_opf_path(xml: &str) -> Result<String> {
    let doc = Document::parse(xml).map_err(|e| YomuError::Parse(e.to_string()))?;
    doc.descendants()
        .find(|n| n.has_tag_name("rootfile"))
        .and_then(|n| n.attribute("full-path"))
        .map(str::to_string)
        .ok_or_else(|| YomuError::Parse("missing rootfile full-path in container.xml".into()))
}

pub(super) fn parse_opf(xml: &str, opf_dir: &str) -> Result<(BookMetadata, Vec<String>)> {
    let doc = Document::parse(xml).map_err(|e| YomuError::Parse(e.to_string()))?;
    let mut metadata = BookMetadata::default();
    let mut cover_id: Option<String> = None;
    let mut manifest: HashMap<String, String> = HashMap::new();
    let mut spine_hrefs = Vec::new();

    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "title" if metadata.title.is_none() => {
                metadata.title = trimmed_text(node);
            }
            "creator" if metadata.author.is_none() => {
                metadata.author = trimmed_text(node);
            }
            "meta" if node.attribute("name") == Some("cover") => {
                cover_id = node.attribute("content").map(str::to_string);
            }
            "item" => {
                if let (Some(id), Some(href)) = (node.attribute("id"), node.attribute("href")) {
                    let full_href = join_zip_path(opf_dir, href);
                    if node
                        .attribute("properties")
                        .is_some_and(|p| p.split_whitespace().any(|w| w == "cover-image"))
                    {
                        metadata.cover_href = Some(full_href.clone());
                    }
                    manifest.insert(id.to_string(), full_href);
                }
            }
            "itemref" => {
                if let Some(idref) = node.attribute("idref")
                    && let Some(href) = manifest.get(idref)
                {
                    spine_hrefs.push(href.clone());
                }
            }
            _ => {}
        }
    }

    if metadata.cover_href.is_none()
        && let Some(id) = cover_id
    {
        metadata.cover_href = manifest.get(&id).cloned();
    }

    Ok((metadata, spine_hrefs))
}

fn trimmed_text(node: Node<'_, '_>) -> Option<String> {
    let joined: String = node
        .descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect();
    let normalized = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

pub(super) fn extract_xhtml_title(html: &str) -> Option<String> {
    let doc = Document::parse(html).ok()?;
    doc.descendants()
        .find(|n| n.has_tag_name("title"))
        .and_then(trimmed_text)
        .or_else(|| {
            doc.descendants()
                .find(|n| n.has_tag_name("h1") || n.has_tag_name("h2"))
                .and_then(trimmed_text)
        })
}

pub(super) fn parse_xhtml_blocks(html: &str, chapter_dir: &str) -> Result<Vec<TextBlock>> {
    let doc = Document::parse(html).map_err(|e| YomuError::Parse(e.to_string()))?;
    let mut blocks = Vec::new();
    let root = doc
        .descendants()
        .find(|n| n.has_tag_name("body"))
        .unwrap_or_else(|| doc.root_element());

    collect_xhtml_blocks(root, chapter_dir, &mut blocks);
    Ok(blocks)
}

fn collect_xhtml_blocks(node: Node<'_, '_>, chapter_dir: &str, blocks: &mut Vec<TextBlock>) {
    for child in node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = tag[1..].parse::<u8>().unwrap_or(1);
                if let Some(text) = trimmed_text(child) {
                    blocks.push(TextBlock::Heading { level, text });
                }
            }
            "p" => {
                if let Some(text) = trimmed_text(child) {
                    blocks.push(TextBlock::Paragraph(text));
                }
            }
            "blockquote" => {
                if let Some(text) = trimmed_text(child) {
                    blocks.push(TextBlock::Quote(text));
                }
            }
            "img" => {
                if let Some(src) = child.attribute("src") {
                    blocks.push(TextBlock::ImageRef {
                        href: join_zip_path(chapter_dir, src),
                        alt: child.attribute("alt").unwrap_or_default().to_string(),
                    });
                }
            }
            _ => collect_xhtml_blocks(child, chapter_dir, blocks),
        }
    }
}
