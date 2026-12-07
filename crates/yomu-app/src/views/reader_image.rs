//! Image-based reader view for `.cbz` archives and image folders.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Render, RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window,
    div, img, px,
};
use image::Frame;
use smallvec::smallvec;
use yomu_core::{ImageArchiveReader, LibraryItem, PageLayout, ReadingDirection, ZoomMode};
use yomu_shared::{ReadingPosition, ReadingProgress, Strings};

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_LAYOUT, ICON_MINUS, ICON_PLUS, icon};
use crate::components::{hud_icon_btn, hud_pill_btn};
use crate::theme;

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

/// GPUI view for reading image-based comics and manga.
pub struct ImageReaderView {
    item_key: String,
    title: String,
    reader: Option<Arc<ImageArchiveReader>>,
    current_page: usize,
    total_pages: usize,
    direction: ReadingDirection,
    layout: PageLayout,
    zoom: ZoomMode,
    pages_cache: HashMap<usize, Arc<RenderImage>>,
    in_flight: HashSet<usize>,
    error: Option<String>,
    strings: Strings,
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
            reader: None,
            current_page: initial_page,
            total_pages: 0,
            direction,
            layout,
            zoom: ZoomMode::FitPage,
            pages_cache: HashMap::new(),
            in_flight: HashSet::new(),
            error: None,
            strings,
        };

        let path: PathBuf = item.path;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = executor
                .spawn(async move { ImageArchiveReader::open(&path).map(Arc::new) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok(reader) => {
                        view.total_pages = reader.page_count();
                        if view.total_pages > 0 {
                            view.current_page = view.current_page.min(view.total_pages - 1);
                        } else {
                            view.current_page = 0;
                        }
                        view.reader = Some(reader);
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

    /// Increases zoom factor.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        let next = (self.zoom_scale() + 0.15).min(3.0);
        self.zoom = ZoomMode::Custom(next);
        cx.notify();
    }

    /// Decreases zoom factor.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        let next = (self.zoom_scale() - 0.15).max(0.4);
        self.zoom = ZoomMode::Custom(next);
        cx.notify();
    }

    /// Resets zoom to `FitPage`.
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        self.zoom = ZoomMode::FitPage;
        cx.notify();
    }

    fn zoom_scale(&self) -> f32 {
        match self.zoom {
            ZoomMode::Custom(s) => s,
            _ => 1.0,
        }
    }

    fn emit_progress(&self, cx: &mut Context<Self>) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        cx.emit(ImageProgressEvent {
            key: self.item_key.clone(),
            progress: ReadingProgress {
                position: ReadingPosition::Page {
                    page: self.current_page,
                },
                total: self.total_pages,
                completed: self.total_pages > 0 && self.current_page + 1 >= self.total_pages,
                last_opened_unix: now,
                reading_direction: Some(self.direction),
                page_layout: Some(self.layout),
            },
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
        let Some(reader) = self.reader.clone() else {
            return;
        };
        self.in_flight.insert(index);
        let executor = cx.background_executor().clone();
        let current = self.current_page;

        cx.spawn(async move |this, cx| {
            let decoded = executor
                .spawn(async move {
                    let bytes = reader.page_bytes(index).ok()?;
                    let mut rgba = image::load_from_memory(&bytes).ok()?.into_rgba8();
                    for px_bytes in rgba.as_chunks_mut::<4>().0 {
                        px_bytes.swap(0, 2);
                    }
                    Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba)])))
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.in_flight.remove(&index);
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

    fn render_page_box(&self, index: usize) -> gpui::AnyElement {
        if let Some(render_img) = self.pages_cache.get(&index) {
            let scale = self.zoom_scale();
            let mut image_el = img(render_img.clone()).object_fit(ObjectFit::Contain);
            if let ZoomMode::Custom(_) = self.zoom {
                image_el = image_el.w(px(800.0 * scale)).h(px(1150.0 * scale));
            } else {
                image_el = image_el.max_w_full().max_h_full();
            }
            image_el.into_any_element()
        } else {
            div()
                .w(px(360.0))
                .h(px(520.0))
                .rounded(theme::radius_lg())
                .bg(theme::surface_low())
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme::text_muted())
                .child(format!("Loading page {}...", index + 1))
                .into_any_element()
        }
    }
}

impl Render for ImageReaderView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dir_label = match self.direction {
            ReadingDirection::Ltr => "LTR",
            ReadingDirection::Rtl => "RTL",
            ReadingDirection::Vertical => "VERT",
        };
        let layout_label = match self.layout {
            PageLayout::SinglePage => "1P",
            PageLayout::DoublePage => "2P",
            PageLayout::ContinuousScroll => "SCROLL",
        };
        let page_counter = if self.total_pages == 0 {
            "0 / 0".to_string()
        } else {
            format!("{} / {}", self.current_page + 1, self.total_pages)
        };

        let hud = div()
            .w_full()
            .h(px(48.0))
            .px_4()
            .bg(theme::surface_low())
            .border_b_1()
            .border_color(theme::border_subtle())
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("reader-back")
                            .cursor_pointer()
                            .px_2p5()
                            .py_1()
                            .rounded(theme::radius_md())
                            .bg(theme::surface_med())
                            .hover(|s| s.bg(theme::surface_high()))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReaderBackEvent)))
                            .child(icon(ICON_ARROW_LEFT, 14.0, theme::text_primary()))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme::text_primary())
                                    .child(self.strings.back_to_library),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .truncate()
                            .child(SharedString::from(self.title.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(hud_icon_btn(
                        "prev-page-btn",
                        ICON_ARROW_LEFT,
                        cx.listener(|this, _, _, cx| this.prev_page(cx)),
                    ))
                    .child(
                        div()
                            .px_2()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child(page_counter),
                    )
                    .child(hud_icon_btn(
                        "next-page-btn",
                        ICON_ARROW_RIGHT,
                        cx.listener(|this, _, _, cx| this.next_page(cx)),
                    ))
                    .child(hud_pill_btn(
                        "dir-btn",
                        dir_label,
                        None,
                        cx.listener(|this, _, _, cx| this.toggle_direction(cx)),
                    ))
                    .child(hud_pill_btn(
                        "layout-btn",
                        layout_label,
                        Some(ICON_LAYOUT),
                        cx.listener(|this, _, _, cx| this.toggle_layout(cx)),
                    ))
                    .child(hud_icon_btn(
                        "zoom-out-btn",
                        ICON_MINUS,
                        cx.listener(|this, _, _, cx| this.zoom_out(cx)),
                    ))
                    .child(hud_icon_btn(
                        "zoom-in-btn",
                        ICON_PLUS,
                        cx.listener(|this, _, _, cx| this.zoom_in(cx)),
                    )),
            );

        let body = if let Some(err) = &self.error {
            div()
                .flex_1()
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
            let pages = (start..end).map(|idx| self.render_page_box(idx));
            div()
                .id("continuous-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .p_4()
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
            div()
                .id("double-page-scroll")
                .flex_1()
                .overflow_scroll()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .child(self.render_page_box(left))
                .child(self.render_page_box(right))
                .into_any_element()
        } else {
            div()
                .id("single-page-scroll")
                .flex_1()
                .overflow_scroll()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .child(self.render_page_box(self.current_page))
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::bg_oled_black())
            .child(hud)
            .child(body)
    }
}
