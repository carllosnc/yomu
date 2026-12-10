use std::collections::HashMap;

use roxmltree::Node;

use super::epub_parse::{
    collect_svg_images, collect_xhtml_blocks, join_zip_path, record_anchor, trimmed_text,
};
use crate::reader::text_book::{InlineStyleKind, TextBlock, TextSpan};

pub(super) fn collect_p_blocks(
    p_node: Node<'_, '_>,
    chapter_dir: &str,
    blocks: &mut Vec<TextBlock>,
    anchors: &mut HashMap<String, usize>,
) {
    let mut p_blocks = Vec::new();
    let mut builder = StyledRunBuilder::default();
    for p_child in p_node.children() {
        collect_styled_node(
            p_child,
            chapter_dir,
            &mut builder,
            &mut p_blocks,
            anchors,
            blocks.len(),
        );
    }
    builder.flush_into(&mut p_blocks);

    if p_blocks.len() == 1 {
        match p_blocks.first() {
            Some(TextBlock::Paragraph(_)) => {
                if let Some(TextBlock::Paragraph(text)) = p_blocks.pop() {
                    blocks.push(classify_p_block(p_node, text, Vec::new()));
                }
                return;
            }
            Some(TextBlock::RichParagraph { .. }) => {
                if let Some(TextBlock::RichParagraph { text, spans }) = p_blocks.pop() {
                    blocks.push(classify_p_block(p_node, text, spans));
                }
                return;
            }
            _ => {}
        }
    }
    blocks.extend(p_blocks);
}

#[derive(Default)]
struct StyledRunBuilder {
    text: String,
    spans: Vec<TextSpan>,
    pending_space: bool,
    italic_depth: usize,
    bold_depth: usize,
    link_depth: usize,
    active_span: Option<(usize, InlineStyleKind)>,
}

impl StyledRunBuilder {
    fn current_style(&self) -> Option<InlineStyleKind> {
        match (
            self.bold_depth > 0,
            self.italic_depth > 0,
            self.link_depth > 0,
        ) {
            (false, false, false) => None,
            (false, true, false) => Some(InlineStyleKind::Italic),
            (true, false, false) => Some(InlineStyleKind::Bold),
            (true, true, false) => Some(InlineStyleKind::BoldItalic),
            (false, false, true) => Some(InlineStyleKind::Link),
            (false, true, true) => Some(InlineStyleKind::LinkItalic),
            (true, false, true) => Some(InlineStyleKind::LinkBold),
            (true, true, true) => Some(InlineStyleKind::LinkBoldItalic),
        }
    }

    fn sync_span(&mut self) {
        let desired = self.current_style();
        if self.active_span.map(|(_, s)| s) == desired {
            return;
        }
        if let Some((start, style)) = self.active_span.take()
            && self.text.len() > start
        {
            self.spans.push(TextSpan {
                start,
                end: self.text.len(),
                style,
            });
        }
        if let Some(style) = desired {
            self.active_span = Some((self.text.len(), style));
        }
    }

    fn push_text(&mut self, raw: &str) {
        let mut iter = raw.split_whitespace().peekable();
        if raw.starts_with(char::is_whitespace) {
            self.pending_space = true;
        }
        while let Some(word) = iter.next() {
            if self.pending_space && !self.text.is_empty() {
                self.text.push(' ');
                if let Some((ref mut start, _)) = self.active_span
                    && *start + 1 == self.text.len()
                {
                    *start = self.text.len();
                }
            }
            self.text.push_str(word);
            self.pending_space = iter.peek().is_some();
        }
        if raw.ends_with(char::is_whitespace) {
            self.pending_space = true;
        }
    }

    fn flush_into(&mut self, blocks: &mut Vec<TextBlock>) {
        if let Some((start, style)) = self.active_span.take()
            && self.text.len() > start
        {
            self.spans.push(TextSpan {
                start,
                end: self.text.len(),
                style,
            });
        }
        if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            let spans = std::mem::take(&mut self.spans);
            if spans.is_empty() {
                blocks.push(TextBlock::Paragraph(text));
            } else {
                blocks.push(TextBlock::RichParagraph { text, spans });
            }
        } else {
            self.spans.clear();
        }
        self.pending_space = false;
        if let Some(style) = self.current_style() {
            self.active_span = Some((0, style));
        }
    }
}

fn collect_styled_node(
    node: Node<'_, '_>,
    chapter_dir: &str,
    builder: &mut StyledRunBuilder,
    blocks: &mut Vec<TextBlock>,
    anchors: &mut HashMap<String, usize>,
    base_block_idx: usize,
) {
    if node.is_text() {
        if let Some(t) = node.text() {
            builder.push_text(t);
        }
        return;
    }
    if !node.is_element() {
        return;
    }
    record_anchor(node, base_block_idx + blocks.len(), anchors);
    let tag = node.tag_name().name();
    match tag {
        "script" | "style" | "head" => {}
        "br" => builder.pending_space = true,
        "img" => {
            builder.flush_into(blocks);
            if let Some(src) = node.attribute("src") {
                blocks.push(TextBlock::ImageRef {
                    href: join_zip_path(chapter_dir, src),
                    alt: node.attribute("alt").unwrap_or_default().to_string(),
                });
            }
        }
        "svg" => {
            builder.flush_into(blocks);
            collect_svg_images(node, chapter_dir, blocks);
        }
        "i" | "em" | "cite" | "var" | "dfn" => {
            builder.italic_depth += 1;
            builder.sync_span();
            for child in node.children() {
                collect_styled_node(child, chapter_dir, builder, blocks, anchors, base_block_idx);
            }
            builder.italic_depth -= 1;
            builder.sync_span();
        }
        "b" | "strong" => {
            builder.bold_depth += 1;
            builder.sync_span();
            for child in node.children() {
                collect_styled_node(child, chapter_dir, builder, blocks, anchors, base_block_idx);
            }
            builder.bold_depth -= 1;
            builder.sync_span();
        }
        "a" if node.attribute("href").is_some_and(|h| !h.trim().is_empty()) => {
            builder.link_depth += 1;
            builder.sync_span();
            for child in node.children() {
                collect_styled_node(child, chapter_dir, builder, blocks, anchors, base_block_idx);
            }
            builder.link_depth -= 1;
            builder.sync_span();
        }
        _ => {
            for child in node.children() {
                collect_styled_node(child, chapter_dir, builder, blocks, anchors, base_block_idx);
            }
        }
    }
}

pub(super) fn collect_list_blocks(
    list_node: Node<'_, '_>,
    ordered: bool,
    chapter_dir: &str,
    blocks: &mut Vec<TextBlock>,
    anchors: &mut HashMap<String, usize>,
) {
    let mut index = list_node
        .attribute("start")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(1);
    for child in list_node.children().filter(|n| n.is_element()) {
        record_anchor(child, blocks.len(), anchors);
        if child.tag_name().name() != "li" {
            collect_xhtml_blocks(child, chapter_dir, blocks, anchors);
            continue;
        }
        let marker = if ordered {
            let m = format!("{index}.");
            index += 1;
            m
        } else {
            "•".into()
        };
        if let Some(text) = trimmed_text(child) {
            blocks.push(TextBlock::ListItem { marker, text });
        }
    }
}

pub(super) fn classify_p_block(
    node: Node<'_, '_>,
    text: String,
    spans: Vec<TextSpan>,
) -> TextBlock {
    let class_lower = node.attribute("class").unwrap_or("").to_ascii_lowercase();
    if class_lower.contains("quote") || class_lower.contains("epigraph") {
        return TextBlock::Quote(text);
    }
    if text.chars().count() <= 140 {
        if let Some(level) = mobi_font_heading_level(node) {
            return TextBlock::Heading { level, text };
        }
        if class_lower.contains("title")
            || class_lower.contains("chapter")
            || class_lower.contains("heading")
            || class_lower.contains("subtitle")
        {
            return TextBlock::Heading { level: 2, text };
        }
    }
    if spans.is_empty() {
        TextBlock::Paragraph(text)
    } else {
        TextBlock::RichParagraph { text, spans }
    }
}

fn mobi_font_heading_level(p_node: Node<'_, '_>) -> Option<u8> {
    let mut font_size: Option<u8> = None;
    for child in p_node.children() {
        if child.is_text() && child.text().is_some_and(|t| !t.trim().is_empty()) {
            return None;
        }
        if child.is_element() && child.tag_name().name() == "font" {
            let sz = child
                .attribute("size")
                .and_then(|s| s.trim().parse::<u8>().ok())?;
            if sz < 6 {
                return None;
            }
            font_size = Some(font_size.map_or(sz, |prev| prev.min(sz)));
        } else if child.is_element() && trimmed_text(child).is_some() {
            return None;
        }
    }
    font_size.map(|sz| if sz >= 7 { 1 } else { 2 })
}
