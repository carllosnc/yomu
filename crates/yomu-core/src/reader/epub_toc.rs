//! EPUB Table of Contents (`nav.xhtml` and `toc.ncx`) parsing with hierarchy and fragment anchors.

use roxmltree::Node;

use crate::reader::epub_parse::{join_zip_path, trimmed_text};
use crate::reader::epub_sanitize::{parse_xml_with_repair, percent_decode};

pub(super) struct RawTocEntry {
    pub(super) title: String,
    pub(super) href: String,
    pub(super) fragment: Option<String>,
    pub(super) depth: usize,
}

fn split_fragment(raw_href: &str) -> Option<String> {
    let (_, frag) = raw_href.trim().split_once('#')?;
    let clean = percent_decode(frag);
    if clean.is_empty() { None } else { Some(clean) }
}

pub(super) fn parse_nav_toc(xml: &str, nav_dir: &str) -> Vec<RawTocEntry> {
    parse_xml_with_repair(xml, |doc| {
        let toc_nav = doc
            .descendants()
            .find(|n| {
                n.has_tag_name("nav")
                    && n.attributes()
                        .any(|a| a.name() == "type" && a.value() == "toc")
            })
            .or_else(|| doc.descendants().find(|n| n.has_tag_name("nav")));

        let Some(nav) = toc_nav else {
            return Ok(Vec::new());
        };

        let entries = nav
            .descendants()
            .filter(|n| n.has_tag_name("a"))
            .filter_map(|a| {
                let raw_href = a.attribute("href")?;
                let title = trimmed_text(a)?;
                let list_depth = a
                    .ancestors()
                    .take_while(|anc| *anc != nav)
                    .filter(|anc| anc.has_tag_name("ol") || anc.has_tag_name("ul"))
                    .count();
                Some(RawTocEntry {
                    title,
                    href: join_zip_path(nav_dir, raw_href),
                    fragment: split_fragment(raw_href),
                    depth: list_depth.saturating_sub(1),
                })
            })
            .collect();
        Ok(entries)
    })
    .unwrap_or_default()
}

pub(super) fn parse_ncx_toc(xml: &str, ncx_dir: &str) -> Vec<RawTocEntry> {
    parse_xml_with_repair(xml, |doc| {
        let Some(nav_map) = doc.descendants().find(|n| n.has_tag_name("navMap")) else {
            return Ok(Vec::new());
        };
        let mut entries = Vec::new();
        collect_ncx_points(nav_map, ncx_dir, 0, &mut entries);
        Ok(entries)
    })
    .unwrap_or_default()
}

fn collect_ncx_points(
    parent: Node<'_, '_>,
    ncx_dir: &str,
    depth: usize,
    out: &mut Vec<RawTocEntry>,
) {
    for child in parent.children().filter(|n| n.has_tag_name("navPoint")) {
        if let Some(title) = child
            .children()
            .find(|c| c.has_tag_name("navLabel"))
            .and_then(|lbl| lbl.descendants().find(|c| c.has_tag_name("text")))
            .and_then(trimmed_text)
            && let Some(src) = child
                .children()
                .find(|c| c.has_tag_name("content"))
                .and_then(|c| c.attribute("src"))
        {
            out.push(RawTocEntry {
                title,
                href: join_zip_path(ncx_dir, src),
                fragment: split_fragment(src),
                depth,
            });
        }
        collect_ncx_points(child, ncx_dir, depth + 1, out);
    }
}
