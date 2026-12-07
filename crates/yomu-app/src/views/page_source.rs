//! Background page source abstraction for image archives and PDFs.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{IntoElement, ParentElement, RenderImage, Styled, div};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{
    ImageArchiveReader, MediaFormat, PageLayout, PdfReader, PdfTextPage, ReadingDirection, Result,
    ZoomMode,
};
use yomu_shared::{ReadingPosition, ReadingProgress};

use crate::theme;

pub(super) fn zoom_label(zoom: ZoomMode) -> String {
    match zoom {
        ZoomMode::FitPage => "FIT".to_string(),
        ZoomMode::FitWidth => "FIT W".to_string(),
        ZoomMode::FitHeight => "FIT H".to_string(),
        ZoomMode::Original => "100%".to_string(),
        ZoomMode::Custom(s) => format!("{}%", (s * 100.0).round() as i32),
    }
}

pub(super) fn compute_page_draw_size(
    render_img: &RenderImage,
    viewport: (f32, f32),
    zoom: ZoomMode,
) -> (f32, f32) {
    let sz = render_img.size(0);
    let raw_w = (sz.width.0 as f32).max(1.0);
    let raw_h = (sz.height.0 as f32).max(1.0);
    let avail_w = (viewport.0 - 32.0).max(120.0);
    let avail_h = (viewport.1 - 32.0).max(120.0);
    let fit_scale = (avail_w / raw_w).min(avail_h / raw_h);
    let fit_w = raw_w * fit_scale;
    let fit_h = raw_h * fit_scale;

    match zoom {
        ZoomMode::FitPage | ZoomMode::FitHeight | ZoomMode::Original => (fit_w, fit_h),
        ZoomMode::FitWidth => (avail_w, raw_h * (avail_w / raw_w)),
        ZoomMode::Custom(s) => (fit_w * s, fit_h * s),
    }
}

pub(super) fn direction_label(direction: ReadingDirection) -> &'static str {
    match direction {
        ReadingDirection::Ltr => "LTR",
        ReadingDirection::Rtl => "RTL",
        ReadingDirection::Vertical => "VERT",
    }
}

pub(super) fn layout_label(layout: PageLayout) -> &'static str {
    match layout {
        PageLayout::SinglePage => "1P",
        PageLayout::DoublePage => "2P",
        PageLayout::ContinuousScroll => "SCROLL",
    }
}

pub(super) fn loading_page_placeholder(_index: usize) -> gpui::AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .px_3()
                .py_1p5()
                .rounded(theme::radius_md())
                .bg(theme::surface_low())
                .text_xs()
                .text_color(theme::text_muted())
                .child("Loading..."),
        )
        .into_any_element()
}

pub(super) fn build_image_progress(
    current_page: usize,
    total_pages: usize,
    direction: ReadingDirection,
    layout: PageLayout,
) -> ReadingProgress {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ReadingProgress {
        position: ReadingPosition::Page { page: current_page },
        total: total_pages,
        completed: total_pages > 0 && current_page + 1 >= total_pages,
        last_opened_unix: now,
        reading_direction: Some(direction),
        page_layout: Some(layout),
    }
}

#[derive(Clone)]
pub(super) enum PageSource {
    Archive(Arc<ImageArchiveReader>),
    Pdf(Arc<PdfReader>),
}

impl PageSource {
    pub(super) fn open(path: &Path, format: MediaFormat) -> Result<Self> {
        if format == MediaFormat::Pdf {
            PdfReader::open(path).map(|r| Self::Pdf(Arc::new(r)))
        } else {
            ImageArchiveReader::open(path).map(|r| Self::Archive(Arc::new(r)))
        }
    }

    pub(super) fn is_pdf(&self) -> bool {
        matches!(self, Self::Pdf(_))
    }

    pub(super) fn extract_text(&self, index: usize) -> Option<Arc<PdfTextPage>> {
        match self {
            Self::Archive(_) => None,
            Self::Pdf(reader) => reader.extract_text(index).ok().map(Arc::new),
        }
    }

    pub(super) fn page_count(&self) -> usize {
        match self {
            Self::Archive(r) => r.page_count(),
            Self::Pdf(r) => r.page_count(),
        }
    }

    pub(super) fn decode_page(&self, index: usize) -> Option<Arc<RenderImage>> {
        let mut rgba = match self {
            Self::Archive(reader) => {
                let bytes = reader.page_bytes(index).ok()?;
                image::load_from_memory(&bytes).ok()?.into_rgba8()
            }
            Self::Pdf(reader) => {
                let page = reader.render_page_rgba(index, 2.0).ok()?;
                RgbaImage::from_raw(page.width, page.height, page.rgba)?
            }
        };
        for px_bytes in rgba.as_chunks_mut::<4>().0 {
            px_bytes.swap(0, 2);
        }
        Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba)])))
    }
}
