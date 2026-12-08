//! Background image conversion, file naming, and UI helpers for [`super::quote_modal::QuoteModal`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, RenderImage, SharedString, Size, Stateful, StatefulInteractiveElement,
    Styled, StyledImage, Window, div, img, prelude::FluentBuilder, px, rgb,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{QuoteCardImage, QuoteCardStyle};

use crate::actions::{
    CopySelection, NextPage, PrevPage, ResetZoom, ScrollDown, ScrollUp, ToggleDirection,
    ToggleLayout, ZoomIn, ZoomOut,
};
use crate::theme;
use crate::views::quote_modal::QuoteModal;

pub(super) fn card_to_render_image(card: &QuoteCardImage) -> Option<Arc<RenderImage>> {
    let mut bgra = RgbaImage::from_raw(card.width, card.height, card.rgba.clone())?;
    for px_bytes in bgra.as_chunks_mut::<4>().0 {
        px_bytes.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(bgra)])))
}

pub(super) fn default_export_dir() -> PathBuf {
    dirs::picture_dir()
        .or_else(dirs::download_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub(super) fn suggested_png_filename(book_title: &str) -> String {
    let slug: String = book_title
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let compact: String = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let truncated: String = compact.chars().take(48).collect();
    let trimmed = truncated.trim_end_matches('-');
    if trimmed.is_empty() {
        "yomu-quote.png".to_string()
    } else {
        format!("{trimmed}-quote.png")
    }
}

pub(super) fn write_card_png(card: &QuoteCardImage, path: &Path) -> Result<(), String> {
    let png = card.encode_png().map_err(|err| err.to_string())?;
    std::fs::write(path, png).map_err(|err| format!("failed to write {}: {err}", path.display()))
}

pub(super) fn preview_box_size(viewport_size: Size<Pixels>) -> (f32, f32) {
    let avail_h = (f32::from(viewport_size.height) - 220.0).clamp(120.0, 350.0);
    let avail_w = (f32::from(viewport_size.width) - 72.0).clamp(96.0, 280.0);
    let h = avail_h.min(avail_w / 0.8);
    (h * 0.8, h)
}

pub(super) fn absorb_reader_actions(el: Stateful<Div>) -> Stateful<Div> {
    el.on_action(|_: &NextPage, _, _| {})
        .on_action(|_: &PrevPage, _, _| {})
        .on_action(|_: &ScrollUp, _, _| {})
        .on_action(|_: &ScrollDown, _, _| {})
        .on_action(|_: &ToggleDirection, _, _| {})
        .on_action(|_: &ToggleLayout, _, _| {})
        .on_action(|_: &ZoomIn, _, _| {})
        .on_action(|_: &ZoomOut, _, _| {})
        .on_action(|_: &ResetZoom, _, _| {})
        .on_action(|_: &CopySelection, _, _| {})
}

pub(super) fn render_preview_box(
    preview: Option<Arc<RenderImage>>,
    error: Option<&str>,
    viewport_size: Size<Pixels>,
) -> gpui::AnyElement {
    let (box_w, box_h) = preview_box_size(viewport_size);
    let inner = if let Some(preview) = preview {
        img(preview)
            .w_full()
            .h_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else if let Some(err) = error {
        div()
            .size_full()
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(rgb(0xf87171))
            .child(SharedString::from(err.to_string()))
            .into_any_element()
    } else {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme::text_muted())
            .child("...")
            .into_any_element()
    };

    div()
        .w(px(box_w))
        .h(px(box_h))
        .flex_shrink_0()
        .rounded(theme::radius_md())
        .overflow_hidden()
        .border_1()
        .border_color(theme::border_subtle())
        .bg(theme::bg_oled_black())
        .flex()
        .items_center()
        .justify_center()
        .child(inner)
        .into_any_element()
}

pub(super) fn render_status(
    saved_notice: bool,
    saved_label: &'static str,
    error: Option<&str>,
) -> gpui::AnyElement {
    if saved_notice {
        div()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::accent())
            .child(saved_label)
            .into_any_element()
    } else if let Some(err) = error {
        div()
            .text_xs()
            .text_color(rgb(0xf87171))
            .truncate()
            .child(SharedString::from(err.to_string()))
            .into_any_element()
    } else {
        div().into_any_element()
    }
}

pub(super) fn style_pill(
    id: &'static str,
    label: &'static str,
    style: QuoteCardStyle,
    active: bool,
    cx: &mut Context<QuoteModal>,
) -> impl IntoElement + use<> {
    div()
        .id(id)
        .cursor_pointer()
        .px_3()
        .py_1p5()
        .rounded(theme::radius_md())
        .border_1()
        .border_color(if active {
            theme::accent()
        } else {
            theme::border_subtle()
        })
        .bg(if active {
            theme::surface_high()
        } else {
            theme::surface_med()
        })
        .hover(|s| s.bg(theme::surface_high()))
        .text_xs()
        .font_weight(if active {
            FontWeight::BOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            theme::text_primary()
        } else {
            theme::text_secondary()
        })
        .on_click(cx.listener(move |this, _, _, cx| this.set_style(style, cx)))
        .child(label)
}

pub(super) fn modal_btn<F>(
    id: &'static str,
    label: &'static str,
    primary: bool,
    enabled: bool,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let (bg, fg) = match (primary, enabled) {
        (true, true) => (theme::accent(), theme::text_on_accent()),
        (true, false) => (theme::surface_high(), theme::text_muted()),
        (false, true) => (theme::surface_med(), theme::text_primary()),
        (false, false) => (theme::surface_med(), theme::text_muted()),
    };

    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded(theme::radius_md())
        .bg(bg)
        .text_xs()
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(fg)
        .when(enabled, |btn| {
            btn.cursor_pointer()
                .when(!primary, |b| b.hover(|st| st.bg(theme::surface_high())))
                .on_click(on_click)
        })
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_png_filename_sanitizes_and_falls_back() {
        assert_eq!(
            suggested_png_filename("The Pragmatic Programmer!"),
            "the-pragmatic-programmer-quote.png"
        );
        assert_eq!(suggested_png_filename("   "), "yomu-quote.png");
        assert_eq!(suggested_png_filename("???"), "yomu-quote.png");
    }

    #[test]
    fn card_to_render_image_swaps_rgba_to_bgra() {
        let card = QuoteCardImage {
            width: 1,
            height: 1,
            rgba: vec![10, 20, 30, 255],
        };
        let render_img = card_to_render_image(&card).expect("valid 1x1 card");
        let sz = render_img.size(0);
        assert_eq!(sz.width.0, 1);
        assert_eq!(sz.height.0, 1);
        let bytes = render_img.as_bytes(0).expect("frame bytes");
        assert_eq!(bytes, &[30, 20, 10, 255]);
    }

    #[test]
    fn preview_box_size_scales_for_small_viewports_and_caps_at_280x350() {
        assert_eq!(
            preview_box_size(gpui::size(px(960.0), px(640.0))),
            (280.0, 350.0)
        );
        let (w, h) = preview_box_size(gpui::size(px(480.0), px(360.0)));
        assert_eq!((w, h), (112.0, 140.0));
        assert!((w / h - 0.8).abs() < 1e-4);
    }
}
