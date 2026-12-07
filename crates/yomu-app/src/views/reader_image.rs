//! Image-based reader view for `.cbz` archives and image folders.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Point, Render, RenderImage, ScrollHandle, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, px,
};
use yomu_core::{LibraryItem, PageLayout, ReadingDirection, ZoomMode};
use yomu_shared::{ReadingPosition, ReadingProgress, Strings};

use crate::theme;
use crate::views::page_source::{
    PageSource, build_image_progress, compute_page_draw_size, loading_page_placeholder,
};
use crate::views::pdf_overlay::PdfSelectionState;

const MAX_CACHED_PAGES: usize = 9;

/// Emitted when reading progress or per-item layout changes.
#[derive(Debug, Clone)]
pub struct ImageProgressEvent {
    /// Item key in `ProgressStore`.
    pub key: String,
    /// Updated progress snapshot.
    pub progress: ReadingProgress,
}

/// Emitted when the user requests to return to the library.
#[derive(Debug, Clone, Copy)]
pub struct ReaderBackEvent;

/// GPUI view for reading image-based comics, manga, and PDFs.
pub struct ImageReaderView {
    item_key: String,
    pub(super) title: String,
    source: Option<PageSource>,
    pub(super) current_page: usize,
    pub(super) total_pages: usize,
    pub(super) direction: ReadingDirection,
    pub(super) layout: PageLayout,
    pub(super) zoom: ZoomMode,
    scroll_handle: ScrollHandle,
    viewport_size: Rc<Cell<(f32, f32)>>,
    pages_cache: HashMap<usize, Arc<RenderImage>>,
    in_flight: HashSet<usize>,
    pub(super) pdf_selection: PdfSelectionState,
    error: Option<String>,
    pub(super) strings: Strings,
}

impl EventEmitter<ImageProgressEvent> for ImageReaderView {}
impl EventEmitter<ReaderBackEvent> for ImageReaderView {}

impl ImageReaderView {
    /// Opens an image archive or folder and restores `initial_progress`.
    pub fn new(
        item: LibraryItem,
        item_key: String,
        initial_progress: Option<ReadingProgress>,
        default_direction: ReadingDirection,
        default_layout: PageLayout,
        strings: Strings,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_page = initial_progress
            .as_ref()
            .map(|p| match p.position {
                ReadingPosition::Page { page } => page,
                ReadingPosition::Chapter { .. } => 0,
            })
            .unwrap_or(0);
        let direction = initial_progress
            .as_ref()
            .and_then(|p| p.reading_direction)
            .unwrap_or(default_direction);
        let layout = initial_progress
            .as_ref()
            .and_then(|p| p.page_layout)
            .unwrap_or(default_layout);

        let view = Self {
            item_key,
            title: item.title,
            source: None,
            current_page: initial_page,
            total_pages: 0,
            direction,
            layout,
            zoom: ZoomMode::FitPage,
            scroll_handle: ScrollHandle::new(),
            viewport_size: Rc::new(Cell::new((900.0, 600.0))),
            pages_cache: HashMap::new(),
            in_flight: HashSet::new(),
            pdf_selection: PdfSelectionState::default(),
            error: None,
            strings,
        };

        let path: PathBuf = item.path;
        let format = item.format;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = executor
                .spawn(async move { PageSource::open(&path, format) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok(source) => {
                        view.total_pages = source.page_count();
                        if view.total_pages > 0 {
                            view.current_page = view.current_page.min(view.total_pages - 1);
                        } else {
                            view.current_page = 0;
                        }
                        view.source = Some(source);
                        view.prefetch_around_current(cx);
                        view.emit_progress(cx);
                    }
                    Err(err) => {
                        view.error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();

        view
    }

    /// Advances forward according to reading direction and layout.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let step = if self.layout == PageLayout::DoublePage {
            2
        } else {
            1
        };
        let next = (self.current_page + step).min(self.total_pages - 1);
        if next != self.current_page {
            self.current_page = next;
            self.pdf_selection.clear();
            self.scroll_handle.set_offset(Point::default());
            self.prefetch_around_current(cx);
            self.emit_progress(cx);
            cx.notify();
        }
    }

    /// Moves backward according to reading direction and layout.
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let step = if self.layout == PageLayout::DoublePage {
            2
        } else {
            1
        };
        let prev = self.current_page.saturating_sub(step);
        if prev != self.current_page {
            self.current_page = prev;
            self.pdf_selection.clear();
            self.scroll_handle.set_offset(Point::default());
            self.prefetch_around_current(cx);
            self.emit_progress(cx);
            cx.notify();
        }
    }

    /// Cycles reading direction (`LTR` -> `RTL` -> `Vertical`).
    pub fn toggle_direction(&mut self, cx: &mut Context<Self>) {
        self.direction = match self.direction {
            ReadingDirection::Ltr => ReadingDirection::Rtl,
            ReadingDirection::Rtl => ReadingDirection::Vertical,
            ReadingDirection::Vertical => ReadingDirection::Ltr,
        };
        if self.direction == ReadingDirection::Vertical {
            self.layout = PageLayout::ContinuousScroll;
        }
        self.emit_progress(cx);
        cx.notify();
    }

    /// Cycles page layout (`SinglePage` -> `DoublePage` -> `ContinuousScroll`).
    pub fn toggle_layout(&mut self, cx: &mut Context<Self>) {
        self.layout = match self.layout {
            PageLayout::SinglePage => PageLayout::DoublePage,
            PageLayout::DoublePage => PageLayout::ContinuousScroll,
            PageLayout::ContinuousScroll => PageLayout::SinglePage,
        };
        self.prefetch_around_current(cx);
        self.emit_progress(cx);
        cx.notify();
    }

    /// Increases zoom factor smoothly.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.apply_zoom_factor(1.12, cx);
    }

    /// Decreases zoom factor smoothly.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.apply_zoom_factor(1.0 / 1.12, cx);
    }

    /// Cycles between `FitPage`, `FitWidth`, and `100%`.
    pub fn cycle_zoom_mode(&mut self, cx: &mut Context<Self>) {
        self.zoom = match self.zoom {
            ZoomMode::FitPage => ZoomMode::FitWidth,
            ZoomMode::FitWidth => ZoomMode::Custom(1.0),
            _ => ZoomMode::FitPage,
        };
        self.scroll_handle.set_offset(Point::default());
        cx.notify();
    }

    /// Resets zoom to `FitPage`.
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        self.zoom = ZoomMode::FitPage;
        self.scroll_handle.set_offset(Point::default());
        cx.notify();
    }

    /// Copies currently selected PDF text (if any) to the OS clipboard.
    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.pdf_selection.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Scrolls the page viewport vertically by `dy` logical pixels.
    pub fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        let mut offset = self.scroll_handle.offset();
        let max_y = f32::from(self.scroll_handle.max_offset().height).max(0.0);
        let next_y = (f32::from(offset.y) + dy).clamp(-max_y, 0.0);
        offset.y = px(next_y);
        self.scroll_handle.set_offset(offset);
        cx.notify();
    }

    fn zoom_scale(&self) -> f32 {
        match self.zoom {
            ZoomMode::Custom(s) => s,
            _ => 1.0,
        }
    }

    fn apply_zoom_factor(&mut self, factor: f32, cx: &mut Context<Self>) {
        let old = self.zoom_scale();
        let next = (old * factor).clamp(0.25, 4.0);
        let ratio = next / old;
        let offset = self.scroll_handle.offset();
        self.scroll_handle.set_offset(Point::new(
            px(f32::from(offset.x) * ratio),
            px(f32::from(offset.y) * ratio),
        ));
        self.zoom = ZoomMode::Custom(next);
        cx.notify();
    }

    fn on_wheel(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.modifiers.control || ev.modifiers.platform {
            let delta = ev.delta.pixel_delta(px(24.0));
            let dy = f32::from(delta.y);
            if dy > 0.0 {
                self.apply_zoom_factor(1.08, cx);
            } else if dy < 0.0 {
                self.apply_zoom_factor(1.0 / 1.08, cx);
            }
        }
    }

    fn emit_progress(&self, cx: &mut Context<Self>) {
        cx.emit(ImageProgressEvent {
            key: self.item_key.clone(),
            progress: build_image_progress(
                self.current_page,
                self.total_pages,
                self.direction,
                self.layout,
            ),
        });
    }

    fn prefetch_around_current(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let start = self.current_page.saturating_sub(2);
        let end = (self.current_page + 3).min(self.total_pages);
        for idx in start..end {
            self.request_page(idx, cx);
        }
    }

    fn request_page(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.pages_cache.contains_key(&index) || self.in_flight.contains(&index) {
            return;
        }
        let Some(source) = self.source.clone() else {
            return;
        };
        self.in_flight.insert(index);
        let executor = cx.background_executor().clone();
        let current = self.current_page;

        let need_text = source.is_pdf() && !self.pdf_selection.has_text(index);
        cx.spawn(async move |this, cx| {
            let (decoded, text_page) = executor
                .spawn(async move {
                    let img = source.decode_page(index);
                    let txt = if need_text {
                        source.extract_text(index)
                    } else {
                        None
                    };
                    (img, txt)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.in_flight.remove(&index);
                if let Some(txt) = text_page {
                    view.pdf_selection.insert_text(index, txt);
                }
                if let Some(render_img) = decoded {
                    if view.pages_cache.len() >= MAX_CACHED_PAGES
                        && let Some(farthest) = view
                            .pages_cache
                            .keys()
                            .copied()
                            .max_by_key(|k| k.abs_diff(current))
                    {
                        view.pages_cache.remove(&farthest);
                    }
                    view.pages_cache.insert(index, render_img);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_page_box(
        &mut self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> (gpui::AnyElement, (f32, f32)) {
        if let Some(render_img) = self.pages_cache.get(&index).cloned() {
            let is_pdf = self.source.as_ref().is_some_and(PageSource::is_pdf);
            let vp = self.viewport_size.get();
            let (draw_w, draw_h) = compute_page_draw_size(&render_img, vp, self.zoom);
            let image_el = img(render_img)
                .w(px(draw_w))
                .h(px(draw_h))
                .object_fit(ObjectFit::Contain);
            let el = if is_pdf {
                let overlay = self.pdf_selection.render_overlay(index, cx);
                div()
                    .relative()
                    .w(px(draw_w))
                    .h(px(draw_h))
                    .child(image_el)
                    .child(overlay)
                    .into_any_element()
            } else {
                image_el.into_any_element()
            };
            (el, (draw_w, draw_h))
        } else {
            (loading_page_placeholder(index), (0.0, 0.0))
        }
    }
}

impl Render for ImageReaderView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hud = self.render_hud(cx);

        let vp = self.viewport_size.get();
        let vp_cell = self.viewport_size.clone();
        let vp_tracker = canvas(
            move |bounds, _, _| {
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w > 0.0 && h > 0.0 {
                    vp_cell.set((w, h));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let body_inner = if let Some(err) = &self.error {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme::text_secondary())
                .child(SharedString::from(err.clone()))
                .into_any_element()
        } else if self.layout == PageLayout::ContinuousScroll {
            let start = self.current_page.saturating_sub(1);
            let end = (self.current_page + 3).min(self.total_pages);
            let pages: Vec<_> = (start..end)
                .map(|idx| self.render_page_box(idx, cx).0)
                .collect();
            div()
                .w_full()
                .p_4()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .children(pages)
                .into_any_element()
        } else if self.layout == PageLayout::DoublePage && self.current_page + 1 < self.total_pages
        {
            let left = if self.direction == ReadingDirection::Rtl {
                self.current_page + 1
            } else {
                self.current_page
            };
            let right = if self.direction == ReadingDirection::Rtl {
                self.current_page
            } else {
                self.current_page + 1
            };
            let (left_el, (lw, lh)) = self.render_page_box(left, cx);
            let (right_el, (rw, rh)) = self.render_page_box(right, cx);
            let total_w = lw + rw + 8.0;
            let max_h = lh.max(rh);
            let pad_x = ((vp.0 - total_w) * 0.5).max(16.0);
            let pad_y = ((vp.1 - max_h) * 0.5).max(16.0);
            div()
                .pl(px(pad_x))
                .pt(px(pad_y))
                .pr_4()
                .pb_4()
                .flex()
                .items_center()
                .gap_2()
                .child(left_el)
                .child(right_el)
                .into_any_element()
        } else {
            let (page_el, (pw, ph)) = self.render_page_box(self.current_page, cx);
            if pw == 0.0 {
                page_el
            } else {
                let pad_x = ((vp.0 - pw) * 0.5).max(16.0);
                let pad_y = ((vp.1 - ph) * 0.5).max(16.0);
                div()
                    .pl(px(pad_x))
                    .pt(px(pad_y))
                    .pr_4()
                    .pb_4()
                    .child(page_el)
                    .into_any_element()
            }
        };

        let body = div()
            .id("image-viewport")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .track_scroll(&self.scroll_handle)
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .child(vp_tracker)
            .child(body_inner);

        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme::bg_oled_black())
            .child(hud)
            .child(body)
    }
}
