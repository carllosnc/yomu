//! PDF link annotation extraction and destination resolution.

use std::collections::HashMap;

use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::dict::keys::{
    A, ANNOTS, D, DEST, DESTS, KIDS, LIMITS, NAMES, RECT, S, SUBTYPE, URI,
};
use hayro::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Rect as PdfRect, String as PdfString,
};
use hayro::kurbo::Rect;

use crate::error::{Result, YomuError};

/// Destination of a clickable link annotation on a PDF page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfLinkTarget {
    /// External URI (for example `https://...` or `mailto:...`).
    Uri(String),
    /// Internal jump to a 0-based page index in the same PDF.
    Page(usize),
}

/// A clickable link annotation in normalized `[0.0, 1.0]` page coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfLink {
    /// Normalized left coordinate (`0.0..=1.0`).
    pub x0: f32,
    /// Normalized top coordinate (`0.0..=1.0`).
    pub y0: f32,
    /// Normalized right coordinate (`0.0..=1.0`).
    pub x1: f32,
    /// Normalized bottom coordinate (`0.0..=1.0`).
    pub y1: f32,
    /// Resolved link destination.
    pub target: PdfLinkTarget,
}

/// Extracts clickable link annotations for the 0-based `index` page of `pdf`.
pub(crate) fn extract_page_links(pdf: &Pdf, index: usize) -> Result<Vec<PdfLink>> {
    let pages = pdf.pages();
    let page = pages.get(index).ok_or_else(|| {
        YomuError::InvalidState(format!(
            "PDF page index {index} out of bounds ({})",
            pages.len()
        ))
    })?;

    let (page_w, page_h) = page.render_dimensions();
    if page_w <= 0.0 || page_h <= 0.0 {
        return Ok(Vec::new());
    }

    let Some(annots) = page.raw().get::<Array<'_>>(ANNOTS) else {
        return Ok(Vec::new());
    };

    let transform = page.initial_transform(true).to_kurbo();
    let mut page_id_map: Option<HashMap<ObjectIdentifier, usize>> = None;
    let mut links = Vec::new();

    for annot in annots.iter::<Dict<'_>>() {
        if annot.get::<Name<'_>>(SUBTYPE).as_deref() != Some(b"Link") {
            continue;
        }
        let Some(rect) = annot.get::<PdfRect>(RECT) else {
            continue;
        };
        let mapped = transform.transform_rect_bbox(Rect::new(rect.x0, rect.y0, rect.x1, rect.y1));
        let x0 = (mapped.x0 / f64::from(page_w)).clamp(0.0, 1.0) as f32;
        let y0 = (mapped.y0 / f64::from(page_h)).clamp(0.0, 1.0) as f32;
        let x1 = (mapped.x1 / f64::from(page_w)).clamp(0.0, 1.0) as f32;
        let y1 = (mapped.y1 / f64::from(page_h)).clamp(0.0, 1.0) as f32;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }

        let Some(target) = resolve_annot_target(pdf, &annot, &mut page_id_map) else {
            continue;
        };

        links.push(PdfLink {
            x0,
            y0,
            x1,
            y1,
            target,
        });
    }

    Ok(links)
}

fn resolve_annot_target(
    pdf: &Pdf,
    annot: &Dict<'_>,
    page_id_map: &mut Option<HashMap<ObjectIdentifier, usize>>,
) -> Option<PdfLinkTarget> {
    if let Some(action) = annot.get::<Dict<'_>>(A) {
        let subtype = action.get::<Name<'_>>(S)?;
        match subtype.as_ref() {
            b"URI" => {
                let raw = action.get::<PdfString<'_>>(URI)?;
                let uri = decode_pdf_string(raw.as_bytes());
                return is_safe_uri(&uri).then_some(PdfLinkTarget::Uri(uri));
            }
            b"GoTo" => {
                let dest_obj = action.get::<Object<'_>>(D)?;
                let page_idx = resolve_dest_object(pdf, &dest_obj, page_id_map)?;
                return Some(PdfLinkTarget::Page(page_idx));
            }
            _ => return None,
        }
    }

    if let Some(dest_obj) = annot.get::<Object<'_>>(DEST) {
        let page_idx = resolve_dest_object(pdf, &dest_obj, page_id_map)?;
        return Some(PdfLinkTarget::Page(page_idx));
    }

    None
}

fn resolve_dest_object(
    pdf: &Pdf,
    dest: &Object<'_>,
    page_id_map: &mut Option<HashMap<ObjectIdentifier, usize>>,
) -> Option<usize> {
    match dest {
        Object::Array(arr) => resolve_dest_array(pdf, arr, page_id_map),
        Object::Name(name) => resolve_named_dest(pdf, name.as_ref(), page_id_map),
        Object::String(s) => resolve_named_dest(pdf, s.as_bytes(), page_id_map),
        Object::Dict(dict) => {
            let arr = dict.get::<Array<'_>>(D)?;
            resolve_dest_array(pdf, &arr, page_id_map)
        }
        _ => None,
    }
}

fn resolve_dest_array(
    pdf: &Pdf,
    arr: &Array<'_>,
    page_id_map: &mut Option<HashMap<ObjectIdentifier, usize>>,
) -> Option<usize> {
    let first = arr.raw_iter().next()?;
    let MaybeRef::Ref(obj_ref) = first else {
        return None;
    };
    let map = page_id_map.get_or_insert_with(|| {
        pdf.pages()
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| p.raw().obj_id().map(|id| (id, idx)))
            .collect()
    });
    map.get(&ObjectIdentifier::from(obj_ref)).copied()
}

fn resolve_named_dest(
    pdf: &Pdf,
    key: &[u8],
    page_id_map: &mut Option<HashMap<ObjectIdentifier, usize>>,
) -> Option<usize> {
    let catalog = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id())?;

    if let Some(dests) = catalog.get::<Dict<'_>>(DESTS)
        && let Some(obj) = dests.get::<Object<'_>>(key)
    {
        return resolve_dest_object(pdf, &obj, page_id_map);
    }

    let names = catalog.get::<Dict<'_>>(NAMES)?;
    let dests_tree = names.get::<Dict<'_>>(DESTS)?;
    let dest_obj = search_name_tree(&dests_tree, key, 0)?;
    resolve_dest_object(pdf, &dest_obj, page_id_map)
}

fn search_name_tree<'a>(node: &Dict<'a>, key: &[u8], depth: usize) -> Option<Object<'a>> {
    if depth > 32 {
        return None;
    }

    if let Some(limits) = node.get::<Array<'_>>(LIMITS) {
        let mut iter = limits.iter::<PdfString<'_>>();
        if let (Some(min), Some(max)) = (iter.next(), iter.next())
            && (key < min.as_bytes() || key > max.as_bytes())
        {
            return None;
        }
    }

    if let Some(names) = node.get::<Array<'_>>(NAMES) {
        let mut iter = names.flex_iter();
        while let Some(k) = iter.next::<PdfString<'_>>() {
            let Some(val) = iter.next::<Object<'_>>() else {
                break;
            };
            if k.as_bytes() == key {
                return Some(val);
            }
        }
    }

    if let Some(kids) = node.get::<Array<'_>>(KIDS) {
        for kid in kids.iter::<Dict<'_>>() {
            if let Some(found) = search_name_tree(&kid, key, depth + 1) {
                return Some(found);
            }
        }
    }

    None
}

fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units).trim().to_string()
    } else {
        String::from_utf8_lossy(bytes)
            .trim_matches('\0')
            .trim()
            .to_string()
    }
}

fn is_safe_uri(uri: &str) -> bool {
    if uri.is_empty() || uri.chars().any(char::is_control) {
        return false;
    }
    let lower = uri.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::PdfReader;
    use std::fs;
    use tempfile::TempDir;

    fn build_pdf(objects: &[&[u8]]) -> Vec<u8> {
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::with_capacity(objects.len());
        for (idx, body) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", idx + 1).as_bytes());
            pdf.extend_from_slice(body);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let xref_pos = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn extracts_uri_and_goto_links_in_normalized_coords() {
        let bytes = build_pdf(&[
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] /Annots [5 0 R 6 0 R 7 0 R] >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] >>",
            b"<< /Type /Annot /Subtype /Link /Rect [20 300 120 340] /A << /S /URI /URI (https://example.com) >> >>",
            b"<< /Type /Annot /Subtype /Link /Rect [20 100 120 140] /Dest [4 0 R /Fit] >>",
            b"<< /Type /Annot /Subtype /Link /Rect [20 40 120 80] /A << /S /URI /URI (javascript:alert\\(1\\)) >> >>",
        ]);
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("links.pdf");
        fs::write(&path, bytes).expect("write pdf");

        let reader = PdfReader::open(&path).expect("open pdf");
        let links = reader.extract_links(0).expect("extract links");
        assert_eq!(links.len(), 2);

        assert_eq!(
            links[0].target,
            PdfLinkTarget::Uri("https://example.com".to_string())
        );
        assert!((links[0].x0 - 0.1).abs() < 1e-4);
        assert!((links[0].x1 - 0.6).abs() < 1e-4);
        // PDF y=300..340 on height 400 -> top-down y=60..100 -> 0.15..0.25
        assert!((links[0].y0 - 0.15).abs() < 1e-4);
        assert!((links[0].y1 - 0.25).abs() < 1e-4);

        assert_eq!(links[1].target, PdfLinkTarget::Page(1));
    }

    #[test]
    fn resolves_named_destination_in_names_tree() {
        let bytes = build_pdf(&[
            b"<< /Type /Catalog /Pages 2 0 R /Names << /Dests 5 0 R >> >>",
            b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [6 0 R] >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            b"<< /Names [(sec2) [4 0 R /Fit]] >>",
            b"<< /Type /Annot /Subtype /Link /Rect [10 10 90 30] /A << /S /GoTo /D (sec2) >> >>",
        ]);
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("named.pdf");
        fs::write(&path, bytes).expect("write pdf");

        let reader = PdfReader::open(&path).expect("open pdf");
        let links = reader.extract_links(0).expect("extract links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, PdfLinkTarget::Page(1));
    }
}
