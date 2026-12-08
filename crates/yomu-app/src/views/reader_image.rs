//! Image-based reader view for `.cbz` archives and image folders.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Point, Render, RenderImage, ScrollHandle, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, px,
};
use yomu_core::{LibraryItem, MediaFormat, PageLayout, ReadingDirection, ZoomMode};
use yomu_shared::{AppSettings, ReaderTheme, ReadingPosition, ReadingProgress, Strings};

use crate::theme;
use crate::views::page_source::{
    ANIM_TICK_MS, PageSource, ReaderAnims, ScrollAnim, SlideAnim, ZoomAnim, build_image_progress,
    compute_page_draw_size, loading_page_placeholder,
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

/// Emitted when the user changes the PDF reading color theme.
#[derive(Debug, Clone, Copy)]
pub struct PdfThemeEvent(pub ReaderTheme);

/// GPUI view for reading image-based comics, manga, and PDFs.
pub struct ImageReaderView {
    item_key: String,
    pub(super) title: String,
    pub(super) is_pdf: bool,
    pub(super) pdf_theme: ReaderTheme,
    source: Option<PageSource>,
    pub(super) current_page: usize,
    pub(super) total_pages: usize,
    pub(super) direction: ReadingDirection,
    pub(super) layout: PageLayout,
    pub(super) zoom: ZoomMode,
    anims: ReaderAnims,
    scroll_handle: ScrollHandle,
    viewport_size: Rc<Cell<(f32, f32)>>,
    pub(super) pages_cache: HashMap<usize, Arc<RenderImage>>,
    pub(super) in_flight: HashSet<usize>,
    pub(super) pdf_selection: PdfSelectionState,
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
        let layout = PageLayout::SinglePage;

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

    /// Advances forward one page.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let next = (self.current_page + 1).min(self.total_pages - 1);
        self.jump_to_page(next, cx);
    }

    /// Moves backward one page.
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let prev = self.current_page.saturating_sub(1);
        self.jump_to_page(prev, cx);
    }

    /// Jumps to the 0-based `target` page if valid and different from `current_page`.
    pub(super) fn jump_to_page(&mut self, target: usize, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let target = target.min(self.total_pages - 1);
        if target != self.current_page {
            let dir = if target > self.current_page {
                1.0
            } else {
                -1.0
            };
            self.current_page = target;
            self.pdf_selection.clear();
            self.reset_scroll();
            self.anims.slide = Some(SlideAnim::new(dir));
            self.ensure_anim_loop(cx);
            self.prefetch_around_current(cx);
            self.emit_progress(cx);
            cx.notify();
        }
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
        self.reset_scroll();
        cx.notify();
    }

    /// Resets zoom to `FitPage`.
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        self.zoom = ZoomMode::FitPage;
        self.reset_scroll();
        cx.notify();
    }

    fn reset_scroll(&mut self) {
        self.anims.scroll = None;
        self.scroll_handle.set_offset(Point::default());
    }

    /// Copies currently selected PDF text (if any) to the OS clipboard.
    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.pdf_selection.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Smoothly scrolls the page viewport vertically by `dy` logical pixels.
    pub fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_y = self
            .anims
            .scroll
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| f32::from(self.scroll_handle.offset().y));
        let base_y = self.anims.scroll.map(|a| a.to_y).unwrap_or(current_y);
        let max_y = f32::from(self.scroll_handle.max_offset().height).max(0.0);
        let next_y = (base_y + dy).clamp(-max_y, 0.0);
        if (next_y - current_y).abs() < 0.5 {
            return;
        }
        self.anims.scroll = Some(ScrollAnim::new(current_y, next_y));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    fn zoom_scale(&self) -> f32 {
        match self.zoom {
            ZoomMode::Custom(s) => s,
            _ => 1.0,
        }
    }

    fn apply_zoom_factor(&mut self, factor: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_visual = self
            .anims
            .zoom
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| self.zoom_scale());
        let old = self.zoom_scale();
        let next = (old * factor).clamp(0.25, 4.0);
        let ratio = next / old;
        self.anims.scroll = None;
        let offset = self.scroll_handle.offset();
        self.scroll_handle.set_offset(Point::new(
            px(f32::from(offset.x) * ratio),
            px(f32::from(offset.y) * ratio),
        ));
        self.zoom = ZoomMode::Custom(next);
        self.anims.zoom = Some(ZoomAnim::new(current_visual, next));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    fn ensure_anim_loop(&mut self, cx: &mut Context<Self>) {
        if self.anims.task.is_some() {
            return;
        }
        let executor = cx.background_executor().clone();
        self.anims.task = Some(cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(ANIM_TICK_MS)).await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        cx.notify();
                        view.anims.is_active()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    let _ = this.update(cx, |view, _| {
                        view.anims.task = None;
                    });
                    break;
                }
            }
        }));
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
        } else {
            self.anims.scroll = None;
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

        let now = Instant::now();
        let effective_zoom = self.anims.eval_zoom(self.zoom, now);
        let slide_offset = self.anims.eval_slide(now);
        self.anims.eval_scroll(&self.scroll_handle, now);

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
        } else {
            let (page_el, (pw, ph)) = self.render_page_box(self.current_page, effective_zoom, cx);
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
                    .ml(px(slide_offset))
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
