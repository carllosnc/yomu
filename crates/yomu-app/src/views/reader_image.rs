//! Image-based reader view for `.cbz` archives and image folders.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton, ObjectFit,
    ParentElement, Point, Render, RenderImage, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img,
    prelude::FluentBuilder, px,
};
use yomu_core::{LibraryItem, MediaFormat, PageLayout, ReadingDirection, ZoomMode};
use yomu_shared::{AppSettings, ReaderTheme, ReadingPosition, ReadingProgress, Strings};

use crate::theme;
use crate::views::page_source::{
    PageSource, build_image_progress, compute_page_draw_size, loading_page_placeholder,
};
use crate::views::pdf_overlay::PdfSelectionState;
use crate::views::reader_anims::ReaderAnims;
use crate::views::{QuoteOverlayState, render_quote_overlays};

const MAX_CACHED_PAGES: usize = 6;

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

/// Emitted when the user changes the PDF reading color theme.
#[derive(Debug, Clone, Copy)]
pub struct PdfThemeEvent(pub ReaderTheme);

/// GPUI view for reading image-based comics, manga, and PDFs.
pub struct ImageReaderView {
    item_key: String,
    pub(super) title: String,
    pub(super) is_pdf: bool,
    pub(super) pdf_theme: ReaderTheme,
    pub(super) source: Option<PageSource>,
    pub(super) current_page: usize,
    pub(super) total_pages: usize,
    pub(super) direction: ReadingDirection,
    pub(super) layout: PageLayout,
    pub(super) zoom: ZoomMode,
    pub(super) anims: ReaderAnims,
    pub(super) scroll_handle: ScrollHandle,
    pub(super) pan_drag: Option<crate::views::reader_image_pan::PanDragState>,
    pub(super) sidebar_scroll_handle: ScrollHandle,
    pub(super) show_pages_sidebar: bool,
    pub(super) viewport_size: Rc<Cell<(f32, f32)>>,
    pub(super) viewport_origin: Rc<Cell<(f32, f32)>>,
    pub(super) pages_cache: HashMap<usize, Arc<RenderImage>>,
    pub(super) page_dimensions: HashMap<usize, (f32, f32)>,
    pub(super) dims_version: u64,
    pub(super) cached_slots: Option<crate::views::reader_image_scroll::CachedSlots>,
    pub(super) in_flight: HashSet<usize>,
    pub(super) sidebar_thumbs: HashMap<usize, Arc<RenderImage>>,
    pub(super) thumb_in_flight: HashSet<usize>,
    pub(super) pending_drops: Vec<Arc<RenderImage>>,
    pub(super) pdf_selection: PdfSelectionState,
    pub(super) quote_overlay: QuoteOverlayState,
    error: Option<String>,
    pub(super) strings: Strings,
}

impl EventEmitter<ImageProgressEvent> for ImageReaderView {}
impl EventEmitter<ReaderBackEvent> for ImageReaderView {}
impl EventEmitter<PdfThemeEvent> for ImageReaderView {}

impl ImageReaderView {
    /// Opens an image archive or folder and restores `initial_progress`.
    pub fn new(
        item: LibraryItem,
        item_key: String,
        initial_progress: Option<ReadingProgress>,
        settings: &AppSettings,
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
            .unwrap_or(settings.default_reading_direction);
        let layout = initial_progress
            .as_ref()
            .and_then(|p| p.page_layout)
            .unwrap_or(settings.default_page_layout);

        let view = Self {
            item_key,
            title: item.title,
            is_pdf: item.format == MediaFormat::Pdf,
            pdf_theme: settings.pdf_theme,
            source: None,
            current_page: initial_page,
            total_pages: 0,
            direction,
            layout,
            zoom: ZoomMode::FitPage,
            anims: ReaderAnims::default(),
            scroll_handle: ScrollHandle::new(),
            pan_drag: None,
            sidebar_scroll_handle: ScrollHandle::new(),
            show_pages_sidebar: false,
            viewport_size: Rc::new(Cell::new((900.0, 600.0))),
            viewport_origin: Rc::new(Cell::new((0.0, 0.0))),
            pages_cache: HashMap::new(),
            page_dimensions: HashMap::new(),
            dims_version: 0,
            cached_slots: None,
            in_flight: HashSet::new(),
            sidebar_thumbs: HashMap::new(),
            thumb_in_flight: HashSet::new(),
            pending_drops: Vec::new(),
            pdf_selection: PdfSelectionState::default(),
            quote_overlay: QuoteOverlayState::new(cx),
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
                        if view.layout == PageLayout::ContinuousScroll {
                            view.scroll_to_page_continuous(view.current_page);
                        }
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

    /// Advances forward one page (or two pages in double-page layout).
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let step = page_step(self.layout);
        let next = (self.current_page + step).min(self.total_pages - 1);
        self.jump_to_page(next, cx);
    }

    /// Moves backward one page (or two pages in double-page layout).
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let step = page_step(self.layout);
        let prev = self.current_page.saturating_sub(step);
        self.jump_to_page(prev, cx);
    }

    /// Jumps to the 0-based `target` page if valid and different from `current_page`.
    pub(super) fn jump_to_page(&mut self, target: usize, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let target = target.min(self.total_pages - 1);
        if target != self.current_page {
            self.current_page = target;
            self.pdf_selection.clear();
            self.quote_overlay.context_menu_pos = None;
            if self.layout == PageLayout::ContinuousScroll {
                self.scroll_to_page_continuous(target);
            } else {
                self.reset_scroll();
            }
            self.prefetch_around_current(cx);
            if self.show_pages_sidebar {
                self.center_sidebar_on_current(true, cx);
            }
            self.emit_progress(cx);
            cx.notify();
        }
    }

    pub(super) fn reset_scroll(&mut self) {
        self.anims.scroll = None;
        self.scroll_handle.set_offset(Point::default());
    }

    /// Copies currently selected PDF text (if any) to the OS clipboard.
    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.pdf_selection.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(super) fn emit_progress(&self, cx: &mut Context<Self>) {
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

    pub(super) fn prefetch_around_current(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let start = self.current_page.saturating_sub(2);
        let end = (self.current_page + 3).min(self.total_pages);
        for idx in start..end {
            self.request_page(idx, cx);
        }
    }

    pub(super) fn request_page(&mut self, index: usize, cx: &mut Context<Self>) {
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
        let need_links = source.is_pdf() && !self.pdf_selection.has_links(index);
        let pdf_theme = self.pdf_theme;
        cx.spawn(async move |this, cx| {
            let (decoded, text_page, links) = executor
                .spawn(async move {
                    let img = source.decode_page(index, pdf_theme);
                    let txt = need_text.then(|| source.extract_text(index)).flatten();
                    let links = need_links.then(|| source.extract_links(index)).flatten();
                    (img, txt, links)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.in_flight.remove(&index);
                if let Some(txt) = text_page {
                    view.pdf_selection.insert_text(index, txt);
                }
                if let Some(links) = links {
                    view.pdf_selection.insert_links(index, links);
                }
                if view.pdf_theme == pdf_theme
                    && let Some(render_img) = decoded
                {
                    let sz = render_img.size(0);
                    view.page_dimensions
                        .insert(index, (sz.width.0 as f32, sz.height.0 as f32));
                    view.dims_version = view.dims_version.wrapping_add(1);
                    if view.pages_cache.len() >= MAX_CACHED_PAGES
                        && let Some(farthest) = view
                            .pages_cache
                            .keys()
                            .copied()
                            .max_by_key(|k| k.abs_diff(current))
                        && let Some(old) = view.pages_cache.remove(&farthest)
                    {
                        view.pending_drops.push(old);
                    }
                    view.pages_cache.insert(index, render_img);
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn render_page_box(
        &mut self,
        index: usize,
        effective_zoom: ZoomMode,
        cx: &mut Context<Self>,
    ) -> (gpui::AnyElement, (f32, f32)) {
        if let Some(render_img) = self.pages_cache.get(&index).cloned() {
            let vp = self.viewport_size.get();
            let (draw_w, draw_h) = compute_page_draw_size(&render_img, vp, effective_zoom);
            let image_el = img(render_img)
                .w(px(draw_w))
                .h(px(draw_h))
                .object_fit(ObjectFit::Contain);
            let el = if self.is_pdf {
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for img in self.pending_drops.drain(..) {
            let _ = window.drop_image(img);
        }
        let hud = self.render_hud(cx);

        let vp = self.viewport_size.get();
        let vp_cell = self.viewport_size.clone();
        let origin_cell = self.viewport_origin.clone();
        let vp_tracker = canvas(
            move |bounds, _, _| {
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w > 0.0 && h > 0.0 {
                    vp_cell.set((w, h));
                    origin_cell.set((f32::from(bounds.origin.x), f32::from(bounds.origin.y)));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let now = Instant::now();
        let effective_zoom = self.anims.eval_zoom(self.zoom, now);
        self.anims.eval_scroll(&self.scroll_handle, now);
        self.anims
            .eval_sidebar_scroll(&self.sidebar_scroll_handle, now);
        let sidebar_w = self.anims.eval_sidebar(
            self.show_pages_sidebar,
            crate::views::reader_image_sidebar::SIDEBAR_WIDTH,
            now,
        );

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
            self.render_continuous_body(vp, effective_zoom, cx)
        } else if self.layout == PageLayout::DoublePage {
            let (left_idx, right_idx) =
                double_page_pair(self.current_page, self.total_pages, self.direction);
            let (left_el, (pw1, ph1)) = self.render_page_box(left_idx, effective_zoom, cx);
            if let Some(r_idx) = right_idx {
                let (right_el, (pw2, ph2)) = self.render_page_box(r_idx, effective_zoom, cx);
                if pw1 == 0.0 && pw2 == 0.0 {
                    left_el
                } else {
                    let gap = 12.0;
                    let total_w = pw1 + gap + pw2;
                    let max_h = ph1.max(ph2);
                    let pad_x = ((vp.0 - total_w) * 0.5).max(16.0);
                    let pad_y = ((vp.1 - max_h) * 0.5).max(16.0);
                    div()
                        .w(px(total_w + pad_x + 16.0))
                        .h(px(max_h + pad_y + 16.0))
                        .flex_shrink_0()
                        .pl(px(pad_x))
                        .pt(px(pad_y))
                        .pr_4()
                        .pb_4()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(gap))
                                .child(left_el)
                                .child(right_el),
                        )
                        .into_any_element()
                }
            } else if pw1 == 0.0 {
                left_el
            } else {
                let pad_x = ((vp.0 - pw1) * 0.5).max(16.0);
                let pad_y = ((vp.1 - ph1) * 0.5).max(16.0);
                div()
                    .w(px(pw1 + pad_x + 16.0))
                    .h(px(ph1 + pad_y + 16.0))
                    .flex_shrink_0()
                    .pl(px(pad_x))
                    .pt(px(pad_y))
                    .pr_4()
                    .pb_4()
                    .child(left_el)
                    .into_any_element()
            }
        } else {
            let (page_el, (pw, ph)) = self.render_page_box(self.current_page, effective_zoom, cx);
            if pw == 0.0 {
                page_el
            } else {
                let pad_x = ((vp.0 - pw) * 0.5).max(16.0);
                let pad_y = ((vp.1 - ph) * 0.5).max(16.0);
                div()
                    .w(px(pw + pad_x + 16.0))
                    .h(px(ph + pad_y + 16.0))
                    .flex_shrink_0()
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
            .when(self.pan_drag.is_some(), |d| d.cursor_grabbing())
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_pan_start))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_pan_start))
            .on_mouse_move(cx.listener(Self::on_pan_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pan_end))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_pan_end))
            .child(vp_tracker)
            .child(body_inner);

        let (menu_el, modal_el) = render_quote_overlays(
            &mut self.quote_overlay,
            window,
            self.strings,
            |view: &mut Self| &mut view.quote_overlay,
            |view, cx| view.copy_selection(cx),
            |view, cx| view.open_quote_modal(cx),
            cx,
        );

        let content = div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_row()
            .when(sidebar_w > 0.5, |row| {
                row.child(
                    div()
                        .w(px(sidebar_w))
                        .h_full()
                        .overflow_hidden()
                        .flex_shrink_0()
                        .child(self.render_pages_sidebar(cx)),
                )
            })
            .child(body);

        div()
            .track_focus(&self.quote_overlay.focus_handle)
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme::bg_oled_black())
            .child(hud)
            .child(content)
            .children(menu_el)
            .children(modal_el)
    }
}

pub(super) fn page_step(layout: PageLayout) -> usize {
    if layout == PageLayout::DoublePage { 2 } else { 1 }
}

pub(super) fn double_page_pair(
    current_page: usize,
    total_pages: usize,
    direction: ReadingDirection,
) -> (usize, Option<usize>) {
    if current_page + 1 < total_pages {
        if direction == ReadingDirection::Rtl {
            (current_page + 1, Some(current_page))
        } else {
            (current_page, Some(current_page + 1))
        }
    } else {
        (current_page, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_step_matches_layout() {
        assert_eq!(page_step(PageLayout::SinglePage), 1);
        assert_eq!(page_step(PageLayout::ContinuousScroll), 1);
        assert_eq!(page_step(PageLayout::DoublePage), 2);
    }

    #[test]
    fn double_page_pair_ltr_and_rtl() {
        assert_eq!(
            double_page_pair(0, 5, ReadingDirection::Ltr),
            (0, Some(1))
        );
        assert_eq!(
            double_page_pair(0, 5, ReadingDirection::Rtl),
            (1, Some(0))
        );
        assert_eq!(
            double_page_pair(4, 5, ReadingDirection::Ltr),
            (4, None)
        );
    }
}

impl Drop for ImageReaderView {
    fn drop(&mut self) {
        self.pages_cache.clear();
        self.sidebar_thumbs.clear();
        self.pending_drops.clear();
    }
}
