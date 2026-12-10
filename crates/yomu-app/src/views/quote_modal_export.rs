//! Background image conversion, file naming, and UI helpers for [`super::quote_modal::QuoteModal`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, RenderImage, SharedString, Size, Stateful, Styled, StyledImage, Window,
    div, img, px, rgb,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{QuoteCardImage, QuoteCardStyle};

use crate::actions::{
    CopySelection, NextPage, PrevPage, ResetZoom, ScrollDown, ScrollUp, ToggleDirection,
    ToggleLayout, ZoomIn, ZoomOut,
};
use crate::assets::{ICON_CHECK, ICON_CONTRAST, ICON_MOON, ICON_SUN};
use crate::components::{hud_icon_btn, tactile_button, toggle_pill_button};
use crate::theme::{self, ButtonState};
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

pub(super) enum ClipboardPayload {
    #[cfg(target_os = "windows")]
    Windows { dib: Vec<u8>, png: Vec<u8> },
    #[cfg(not(target_os = "windows"))]
    Png(Vec<u8>),
}

pub(super) fn encode_clipboard_payload(card: &QuoteCardImage) -> Result<ClipboardPayload, String> {
    let png = card.encode_png().map_err(|err| err.to_string())?;
    #[cfg(target_os = "windows")]
    {
        Ok(ClipboardPayload::Windows {
            dib: card_to_dib_bytes(card),
            png,
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(ClipboardPayload::Png(png))
    }
}

pub(super) fn write_clipboard_payload(
    payload: ClipboardPayload,
    _cx: &mut Context<QuoteModal>,
) -> Result<(), String> {
    match payload {
        #[cfg(target_os = "windows")]
        ClipboardPayload::Windows { dib, png } => write_windows_clipboard_image(&dib, &png),
        #[cfg(not(target_os = "windows"))]
        ClipboardPayload::Png(png) => {
            let clip_img = gpui::Image::from_bytes(gpui::ImageFormat::Png, png);
            _cx.write_to_clipboard(gpui::ClipboardItem::new_image(&clip_img));
            Ok(())
        }
    }
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn card_to_dib_bytes(card: &QuoteCardImage) -> Vec<u8> {
    let w = card.width;
    let h = card.height;
    let row_bytes = (w as usize) * 4;
    let pixel_bytes = row_bytes * (h as usize);
    let mut out = Vec::with_capacity(40 + pixel_bytes);

    // 40-byte BITMAPINFOHEADER (little-endian), bottom-up 32bpp BI_RGB BGRA.
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for y in (0..h as usize).rev() {
        let row = &card.rgba[y * row_bytes..(y + 1) * row_bytes];
        for px_bytes in row.as_chunks::<4>().0 {
            out.extend_from_slice(&[px_bytes[2], px_bytes[1], px_bytes[0], px_bytes[3]]);
        }
    }
    out
}

#[cfg(target_os = "windows")]
pub(super) fn write_windows_clipboard_image(dib: &[u8], png: &[u8]) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::CF_DIB;
    use windows::core::w;

    fn set_format_bytes(format: u32, bytes: &[u8]) -> Result<(), String> {
        // SAFETY: GlobalAlloc allocates `bytes.len()` movable bytes; GlobalLock returns a valid
        // pointer to that buffer for copy_nonoverlapping; on SetClipboardData failure we free
        // the handle, and on success Windows owns it.
        unsafe {
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())
                .map_err(|err| format!("GlobalAlloc failed: {err}"))?;
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                let _ = GlobalFree(Some(hmem));
                return Err("GlobalLock returned null".to_string());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(hmem);
            if let Err(err) = SetClipboardData(format, Some(HANDLE(hmem.0))) {
                let _ = GlobalFree(Some(hmem));
                return Err(format!("SetClipboardData failed: {err}"));
            }
        }
        Ok(())
    }

    // SAFETY: Standard Win32 clipboard open/empty/set/close sequence on the calling thread.
    unsafe {
        OpenClipboard(None).map_err(|err| format!("OpenClipboard failed: {err}"))?;
    }
    let write_res = (|| -> Result<(), String> {
        // SAFETY: Clipboard is currently open.
        unsafe {
            EmptyClipboard().map_err(|err| format!("EmptyClipboard failed: {err}"))?;
        }
        set_format_bytes(CF_DIB.0 as u32, dib)?;
        // SAFETY: Null-terminated static UTF-16 literal `"PNG"`.
        let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        if png_format != 0 {
            let _ = set_format_bytes(png_format, png);
        }
        Ok(())
    })();
    // SAFETY: Clipboard was opened above and must always be closed.
    unsafe {
        let _ = CloseClipboard();
    }
    write_res
}

pub(super) fn write_card_png(card: &QuoteCardImage, path: &Path) -> Result<(), String> {
    let png = card.encode_png().map_err(|err| err.to_string())?;
    std::fs::write(path, png).map_err(|err| format!("failed to write {}: {err}", path.display()))
}

pub(super) fn preview_box_size(viewport_size: Size<Pixels>) -> (f32, f32) {
    let avail_h = (f32::from(viewport_size.height) - 220.0).clamp(120.0, 525.0);
    let avail_w = (f32::from(viewport_size.width) - 72.0).clamp(96.0, 420.0);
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

pub(super) fn render_status(error: Option<&str>) -> gpui::AnyElement {
    if let Some(err) = error {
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

pub(super) fn render_preset_pills(
    active: QuoteCardStyle,
    light_label: &'static str,
    dark_label: &'static str,
    sepia_label: &'static str,
    cx: &mut Context<QuoteModal>,
) -> Vec<gpui::AnyElement> {
    let items = [
        (
            "quote-style-light",
            light_label,
            ICON_SUN,
            QuoteCardStyle::Light,
        ),
        (
            "quote-style-dark",
            dark_label,
            ICON_MOON,
            QuoteCardStyle::Dark,
        ),
        (
            "quote-style-sepia",
            sepia_label,
            ICON_CONTRAST,
            QuoteCardStyle::Sepia,
        ),
    ];
    items
        .into_iter()
        .map(|(id, label, icon_path, style)| {
            style_pill(id, label, icon_path, style, active == style, cx).into_any_element()
        })
        .collect()
}

pub(super) fn style_pill(
    id: &'static str,
    label: &'static str,
    icon_path: &'static str,
    style: QuoteCardStyle,
    active: bool,
    cx: &mut Context<QuoteModal>,
) -> impl IntoElement + use<> {
    toggle_pill_button(
        id,
        label,
        Some(icon_path),
        active,
        cx.listener(move |this, _, _, cx| this.set_style(style, cx)),
    )
}

pub(super) fn modal_icon_btn<F>(
    id: &'static str,
    icon_path: &'static str,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    hud_icon_btn(id, icon_path, on_click)
}

pub(super) fn modal_btn<F>(
    id: &'static str,
    label: &'static str,
    icon_path: &'static str,
    enabled: bool,
    success: bool,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let state = if !enabled {
        ButtonState::Disabled
    } else if success {
        ButtonState::Success
    } else {
        ButtonState::Default
    };
    let (active_icon, icon_color) = if success {
        (ICON_CHECK, Some(rgb(0x22c55e).into()))
    } else {
        (icon_path, None)
    };

    tactile_button(
        id,
        Some(label.into()),
        Some(active_icon),
        14.0,
        icon_color,
        state,
        px(9999.0),
        px(16.0),
        px(8.0),
        FontWeight::MEDIUM,
        Some(on_click),
    )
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
    fn card_to_dib_bytes_encodes_bottom_up_bgra_header_and_pixels() {
        let card = QuoteCardImage {
            width: 1,
            height: 2,
            rgba: vec![
                10, 20, 30, 255, // top row
                40, 50, 60, 255, // bottom row
            ],
        };
        let dib = card_to_dib_bytes(&card);
        assert_eq!(dib.len(), 40 + 8);
        assert_eq!(&dib[0..4], &40u32.to_le_bytes());
        assert_eq!(&dib[4..8], &1i32.to_le_bytes());
        assert_eq!(&dib[8..12], &2i32.to_le_bytes());
        assert_eq!(&dib[14..16], &32u16.to_le_bytes());
        assert_eq!(&dib[40..44], &[60, 50, 40, 255]);
        assert_eq!(&dib[44..48], &[30, 20, 10, 255]);
    }

    #[test]
    fn preview_box_size_scales_for_small_viewports_and_caps_at_420x525() {
        assert_eq!(
            preview_box_size(gpui::size(px(1200.0), px(900.0))),
            (420.0, 525.0)
        );
        let (w, h) = preview_box_size(gpui::size(px(480.0), px(360.0)));
        assert_eq!((w, h), (112.0, 140.0));
        assert!((w / h - 0.8).abs() < 1e-4);
    }
}
