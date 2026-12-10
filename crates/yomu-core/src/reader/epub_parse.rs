//! EPUB XML/XHTML parsing helpers.

use std::collections::HashMap;

use roxmltree::Node;

use crate::error::{Result, YomuError};
use crate::reader::epub_blocks::{collect_list_blocks, collect_p_blocks};
use crate::reader::epub_sanitize::{
    parse_xml_with_repair, percent_decode, strip_fragment_and_query, strip_html_tags_fallback,
};
use crate::reader::text_book::{BookMetadata, TextBlock};

pub(super) struct OpfData {
    pub(super) metadata: BookMetadata,
    pub(super) spine_hrefs: Vec<String>,
    pub(super) nav_href: Option<String>,
    pub(super) ncx_href: Option<String>,
}

struct ManifestItem {
    href: String,
    media_type: String,
    properties: String,
}

pub(super) fn parent_zip_dir(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    }
}

pub(super) fn join_zip_path(base_dir: &str, rel: &str) -> String {
    let clean_rel = strip_fragment_and_query(rel.trim());
    let decoded_rel = percent_decode(clean_rel).replace('\\', "/");
    let mut parts: Vec<String> = if base_dir.is_empty() || decoded_rel.starts_with('/') {
        Vec::new()
    } else {
        base_dir
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    };
    for seg in decoded_rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s.to_string()),
        }
    }
    parts.join("/")
}

pub(super) fn parse_container_opf_path(xml: &str) -> Result<String> {
    parse_xml_with_repair(xml, |doc| {
        doc.descendants()
            .find(|n| n.has_tag_name("rootfile"))
            .and_then(|n| n.attribute("full-path"))
            .map(|p| join_zip_path("", p))
            .filter(|p| !p.is_empty())
            .ok_or_else(|| YomuError::Parse("missing rootfile full-path in container.xml".into()))
    })
}

pub(super) fn parse_opf(xml: &str, opf_dir: &str) -> Result<OpfData> {
    parse_xml_with_repair(xml, |doc| {
        let mut metadata = BookMetadata::default();
        let mut cover_id: Option<String> = None;
        let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
        let mut spine_idrefs = Vec::new();
        let mut spine_toc_id: Option<String> = None;
        let mut guide_cover_href: Option<String> = None;
        let mut nav_href: Option<String> = None;
        let mut ncx_href: Option<String> = None;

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
                        let media_type =
                            node.attribute("media-type").unwrap_or_default().to_string();
                        let properties =
                            node.attribute("properties").unwrap_or_default().to_string();

                        if properties.split_whitespace().any(|w| w == "cover-image") {
                            metadata.cover_href = Some(full_href.clone());
                        }
                        if properties.split_whitespace().any(|w| w == "nav") && nav_href.is_none() {
                            nav_href = Some(full_href.clone());
                        }
                        if media_type.eq_ignore_ascii_case("application/x-dtbncx+xml")
                            && ncx_href.is_none()
                        {
                            ncx_href = Some(full_href.clone());
                        }
                        manifest.insert(
                            id.to_string(),
                            ManifestItem {
                                href: full_href,
                                media_type,
                                properties,
                            },
                        );
                    }
                }
                "spine" => {
                    if let Some(toc_attr) = node.attribute("toc") {
                        spine_toc_id = Some(toc_attr.to_string());
                    }
                }
                "itemref" => {
                    if let Some(idref) = node.attribute("idref") {
                        spine_idrefs.push(idref.to_string());
                    }
                }
                "reference"
                    if guide_cover_href.is_none()
                        && node
                            .attribute("type")
                            .is_some_and(|t| t.eq_ignore_ascii_case("cover")) =>
                {
                    if let Some(href) = node.attribute("href") {
                        guide_cover_href = Some(join_zip_path(opf_dir, href));
                    }
                }
                _ => {}
            }
        }

        if let Some(toc_id) = spine_toc_id
            && let Some(item) = manifest.get(&toc_id)
        {
            ncx_href = Some(item.href.clone());
        }

        if metadata.cover_href.is_none() {
            metadata.cover_href =
                resolve_cover_href(&manifest, cover_id.as_deref(), guide_cover_href);
        }

        let spine_hrefs = spine_idrefs
            .into_iter()
            .filter_map(|idref| manifest.get(&idref).map(|item| item.href.clone()))
            .collect();

        Ok(OpfData {
            metadata,
            spine_hrefs,
            nav_href,
            ncx_href,
        })
    })
}

fn is_image_item(item: &ManifestItem) -> bool {
    item.media_type.to_ascii_lowercase().starts_with("image/") || is_image_path(&item.href)
}

fn is_image_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
}

fn resolve_cover_href(
    manifest: &HashMap<String, ManifestItem>,
    cover_id: Option<&str>,
    guide_cover_href: Option<String>,
) -> Option<String> {
    if let Some(cid) = cover_id {
        if let Some(item) = manifest.get(cid)
            && is_image_item(item)
        {
            return Some(item.href.clone());
        }
        if let Some(item) = manifest
            .values()
            .find(|item| is_image_item(item) && (item.href == cid || item.href.ends_with(cid)))
        {
            return Some(item.href.clone());
        }
    }

    if let Some(href) = guide_cover_href
        && is_image_path(&href)
    {
        return Some(href);
    }

    manifest
        .iter()
        .find(|(id, item)| {
            is_image_item(item)
                && (id.to_ascii_lowercase().contains("cover")
                    || item.href.to_ascii_lowercase().contains("cover")
                    || item.properties.contains("cover-image"))
        })
        .map(|(_, item)| item.href.clone())
}

pub(super) fn trimmed_text(node: Node<'_, '_>) -> Option<String> {
    let mut raw = String::new();
    collect_text_with_breaks(node, &mut raw);
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

fn collect_text_with_breaks(node: Node<'_, '_>, out: &mut String) {
    if node.is_text() {
        if let Some(t) = node.text() {
            out.push_str(t);
        }
        return;
    }
    if node.is_element() {
        let tag = node.tag_name().name();
        if matches!(tag, "script" | "style") {
            return;
        }
        if tag == "br" {
            out.push(' ');
            return;
        }
    }
    for child in node.children() {
        collect_text_with_breaks(child, out);
    }
}

pub(super) fn extract_xhtml_title(html: &str) -> Option<String> {
    parse_xml_with_repair(html, |doc| {
        let title = doc
            .descendants()
            .find(|n| n.has_tag_name("title"))
            .and_then(trimmed_text)
            .or_else(|| {
                doc.descendants()
                    .find(|n| n.has_tag_name("h1") || n.has_tag_name("h2"))
                    .and_then(trimmed_text)
            });
        Ok(title)
    })
    .ok()
    .flatten()
}

pub(super) fn parse_xhtml_blocks(
    html: &str,
    chapter_dir: &str,
) -> Result<(Vec<TextBlock>, HashMap<String, usize>)> {
    match parse_xml_with_repair(html, |doc| {
        let mut blocks = Vec::new();
        let mut anchors = HashMap::new();
        let root = doc
            .descendants()
            .find(|n| n.has_tag_name("body"))
            .unwrap_or_else(|| doc.root_element());

        collect_xhtml_blocks(root, chapter_dir, &mut blocks, &mut anchors);
        Ok((blocks, anchors))
    }) {
        Ok(res) => Ok(res),
        Err(_) => {
            let fallback = strip_html_tags_fallback(html);
            if fallback.is_empty() {
                Err(YomuError::Parse("failed to parse XHTML chapter".into()))
            } else {
                Ok((fallback, HashMap::new()))
            }
        }
    }
}

pub(super) fn record_anchor(
    node: Node<'_, '_>,
    block_idx: usize,
    anchors: &mut HashMap<String, usize>,
) {
    if let Some(id) = node.attribute("id").or_else(|| {
        (node.tag_name().name() == "a")
            .then(|| node.attribute("name"))
            .flatten()
    }) && !id.is_empty()
    {
        anchors.entry(id.to_string()).or_insert(block_idx);
    }
}

fn is_block_tag(tag: &str) -> bool {
    const BLOCK_TAGS: &[&str] = &[
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "p",
        "blockquote",
        "div",
        "section",
        "article",
        "main",
        "aside",
        "header",
        "footer",
        "figure",
        "figcaption",
        "ul",
        "ol",
        "li",
        "pre",
        "table",
        "tr",
        "td",
        "th",
        "img",
        "svg",
        "hr",
    ];
    BLOCK_TAGS.contains(&tag)
}

fn flush_inline_buf(buf: &mut String, blocks: &mut Vec<TextBlock>) {
    let normalized = buf.split_whitespace().collect::<Vec<_>>().join(" ");
    if !normalized.is_empty() {
        blocks.push(TextBlock::Paragraph(normalized));
    }
    buf.clear();
}

fn collect_inline_or_images(
    node: Node<'_, '_>,
    chapter_dir: &str,
    inline_buf: &mut String,
    blocks: &mut Vec<TextBlock>,
    anchors: &mut HashMap<String, usize>,
) {
    if node.is_text() {
        if let Some(t) = node.text() {
            inline_buf.push_str(t);
        }
        return;
    }
    if !node.is_element() {
        return;
    }
    record_anchor(node, blocks.len(), anchors);
    let tag = node.tag_name().name();
    match tag {
        "script" | "style" | "head" => {}
        "br" => inline_buf.push(' '),
        "img" => {
            flush_inline_buf(inline_buf, blocks);
            if let Some(src) = node.attribute("src") {
                blocks.push(TextBlock::ImageRef {
                    href: join_zip_path(chapter_dir, src),
                    alt: node.attribute("alt").unwrap_or_default().to_string(),
                });
            }
        }
        "svg" => {
            flush_inline_buf(inline_buf, blocks);
            collect_svg_images(node, chapter_dir, blocks);
        }
        _ => {
            for child in node.children() {
                collect_inline_or_images(child, chapter_dir, inline_buf, blocks, anchors);
            }
        }
    }
}

pub(super) fn collect_svg_images(
    node: Node<'_, '_>,
    chapter_dir: &str,
    blocks: &mut Vec<TextBlock>,
) {
    for desc in node.descendants().filter(|n| n.has_tag_name("image")) {
        let href = desc.attribute("href").or_else(|| {
            desc.attributes()
                .find(|a| a.name() == "href")
                .map(|a| a.value())
        });
        if let Some(src) = href {
            blocks.push(TextBlock::ImageRef {
                href: join_zip_path(chapter_dir, src),
                alt: desc.attribute("alt").unwrap_or_default().to_string(),
            });
        }
    }
}

pub(super) fn collect_xhtml_blocks(
    node: Node<'_, '_>,
    chapter_dir: &str,
    blocks: &mut Vec<TextBlock>,
    anchors: &mut HashMap<String, usize>,
) {
    record_anchor(node, blocks.len(), anchors);
    let mut inline_buf = String::new();

    for child in node.children() {
        if child.is_text() {
            if let Some(t) = child.text() {
                inline_buf.push_str(t);
            }
            continue;
        }
        if !child.is_element() {
            continue;
        }
        let tag = child.tag_name().name();
        if matches!(tag, "script" | "style" | "head") {
            continue;
        }

        if !is_block_tag(tag) {
            collect_inline_or_images(child, chapter_dir, &mut inline_buf, blocks, anchors);
            continue;
        }

        flush_inline_buf(&mut inline_buf, blocks);
        record_anchor(child, blocks.len(), anchors);
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = tag[1..].parse::<u8>().unwrap_or(1);
                if let Some(text) = trimmed_text(child) {
                    blocks.push(TextBlock::Heading { level, text });
                }
            }
            "p" => collect_p_blocks(child, chapter_dir, blocks, anchors),
            "blockquote" => {
                if let Some(text) = trimmed_text(child) {
                    blocks.push(TextBlock::Quote(text));
                }
            }
            "ul" | "ol" => collect_list_blocks(child, tag == "ol", chapter_dir, blocks, anchors),
            "li" => {
                if let Some(text) = trimmed_text(child) {
                    blocks.push(TextBlock::ListItem {
                        marker: "•".into(),
                        text,
                    });
                }
            }
            "hr" => blocks.push(TextBlock::Separator),
            "img" => {
                if let Some(src) = child.attribute("src") {
                    blocks.push(TextBlock::ImageRef {
                        href: join_zip_path(chapter_dir, src),
                        alt: child.attribute("alt").unwrap_or_default().to_string(),
                    });
                }
            }
            "svg" => collect_svg_images(child, chapter_dir, blocks),
            _ => collect_xhtml_blocks(child, chapter_dir, blocks, anchors),
        }
    }

    flush_inline_buf(&mut inline_buf, blocks);
}
