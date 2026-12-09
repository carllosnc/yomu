//! Background image decoding and element rendering for [`TextReaderView`](super::reader_text::TextReaderView).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, IntoElement, ObjectFit, ParentElement, RenderImage, SharedString, Styled,
    StyledImage, div, img, px,
};
use image::Frame;
use smallvec::smallvec;
use yomu_core::{TextBlock, TextBookReader};

use crate::theme::{self, ReaderColors};

/// Decodes all embedded images referenced in `blocks` into GPUI `RenderImage`s.
pub(super) fn decode_chapter_images(
    reader: &TextBookReader,
    blocks: &[TextBlock],
) -> HashMap<String, Arc<RenderImage>> {
    let mut seen = HashSet::new();
    let mut out = HashMap::new();

    for block in blocks {
        let TextBlock::ImageRef { href, .. } = block else {
            continue;
        };
        if !seen.insert(href.clone()) {
            continue;
        }
        let Ok(bytes) = reader.resource_bytes(href) else {
            continue;
        };
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            continue;
        };
        let mut rgba = decoded.into_rgba8();
        for px_bytes in rgba.as_chunks_mut::<4>().0 {
            px_bytes.swap(0, 2);
        }
        out.insert(
            href.clone(),
            Arc::new(RenderImage::new(smallvec![Frame::new(rgba)])),
        );
    }

    out
}

/// Renders an [`TextBlock::ImageRef`] as an actual image when decoded, or a subtle placeholder.
pub(super) fn render_image_block(
    href: &str,
    alt: &str,
    images: &HashMap<String, Arc<RenderImage>>,
    max_w: f32,
    max_h: f32,
    colors: &ReaderColors,
) -> AnyElement {
    if let Some(render_img) = images.get(href) {
        let sz = render_img.size(0);
        let raw_w = (sz.width.0 as f32).max(1.0);
        let raw_h = (sz.height.0 as f32).max(1.0);
        let safe_w = max_w.max(120.0);
        let safe_h = max_h.max(120.0);
        let scale = (safe_w / raw_w).min(safe_h / raw_h).min(1.0);
        let draw_w = raw_w * scale;
        let draw_h = raw_h * scale;

        return div()
            .my_5()
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .overflow_hidden()
                    .rounded(theme::radius_md())
                    .border_1()
                    .border_color(colors.page_border)
                    .child(
                        img(render_img.clone())
                            .w(px(draw_w))
                            .h(px(draw_h))
                            .object_fit(ObjectFit::Contain),
                    ),
            )
            .into_any_element();
    }

    div()
        .my_2()
        .p_3()
        .rounded(theme::radius_md())
        .bg(colors.surface)
        .text_xs()
        .text_color(colors.muted)
        .child(SharedString::from(if alt.is_empty() {
            format!("[Image: {href}]")
        } else {
            format!("[Image: {alt}]")
        }))
        .into_any_element()
}
