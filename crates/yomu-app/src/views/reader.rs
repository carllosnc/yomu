//! Unified reader view delegating to image or text reader engines.

use gpui::{
    AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled, Window,
    div,
};
use yomu_core::{LibraryItem, MediaKind};
use yomu_shared::{AppSettings, ReadingProgress, Strings};

use crate::views::reader_image::{
    ImageProgressEvent, ImageReaderView, PdfThemeEvent, ReaderBackEvent,
};
use crate::views::reader_text::{ReaderPrefsEvent, TextProgressEvent, TextReaderView};

/// Emitted when either image or text reader updates progress.
#[derive(Debug, Clone)]
pub struct ProgressSavedEvent {
    /// Item key in `ProgressStore`.
    pub key: String,
    /// Updated reading progress.
    pub progress: ReadingProgress,
}

enum ActiveEngine {
    Image(Entity<ImageReaderView>),
    Text(Entity<TextReaderView>),
}

/// Wrapper view hosting either [`ImageReaderView`] or [`TextReaderView`].
pub struct ReaderView {
    engine: ActiveEngine,
}

impl EventEmitter<ReaderBackEvent> for ReaderView {}
impl EventEmitter<ProgressSavedEvent> for ReaderView {}
impl EventEmitter<ReaderPrefsEvent> for ReaderView {}
impl EventEmitter<PdfThemeEvent> for ReaderView {}

impl ReaderView {
    /// Opens a [`LibraryItem`] with the appropriate reader engine.
    pub fn open(
        item: LibraryItem,
        item_key: String,
        initial_progress: Option<ReadingProgress>,
        settings: &AppSettings,
        strings: Strings,
        cx: &mut Context<Self>,
    ) -> Self {
        let engine = match item.kind {
            MediaKind::Comic => {
                let entity = cx.new(|cx| {
                    ImageReaderView::new(item, item_key, initial_progress, settings, strings, cx)
                });
                cx.subscribe(&entity, |_, _, _: &ReaderBackEvent, cx| {
                    cx.emit(ReaderBackEvent);
                })
                .detach();
                cx.subscribe(&entity, |_, _, ev: &ImageProgressEvent, cx| {
                    cx.emit(ProgressSavedEvent {
                        key: ev.key.clone(),
                        progress: ev.progress.clone(),
                    });
                })
                .detach();
                cx.subscribe(&entity, |_, _, ev: &PdfThemeEvent, cx| {
                    cx.emit(*ev);
                })
                .detach();
                ActiveEngine::Image(entity)
            }
            MediaKind::Book => {
                let entity = cx.new(|cx| {
                    TextReaderView::new(item, item_key, initial_progress, settings, strings, cx)
                });
                cx.subscribe(&entity, |_, _, _: &ReaderBackEvent, cx| {
                    cx.emit(ReaderBackEvent);
                })
                .detach();
                cx.subscribe(&entity, |_, _, ev: &TextProgressEvent, cx| {
                    cx.emit(ProgressSavedEvent {
                        key: ev.key.clone(),
                        progress: ev.progress.clone(),
                    });
                })
                .detach();
                cx.subscribe(&entity, |_, _, ev: &ReaderPrefsEvent, cx| {
                    cx.emit(*ev);
                })
                .detach();
                ActiveEngine::Text(entity)
            }
        };

        Self { engine }
    }

    /// Advances to the next page or chapter.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.next_page(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.next_chapter(cx)),
        }
    }

    /// Returns to the previous page or chapter.
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.prev_page(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.prev_chapter(cx)),
        }
    }

    /// Toggles reading direction (image mode).
    pub fn toggle_direction(&mut self, cx: &mut Context<Self>) {
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.toggle_direction(cx));
        }
    }

    /// Toggles page layout (image mode).
    pub fn toggle_layout(&mut self, cx: &mut Context<Self>) {
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.toggle_layout(cx));
        }
    }

    /// Zooms in / increases font size.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.zoom_in(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.zoom_in(cx)),
        }
    }

    /// Zooms out / decreases font size.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.zoom_out(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.zoom_out(cx)),
        }
    }

    /// Resets zoom (image mode).
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.reset_zoom(cx));
        }
    }

    /// Copies selected text to clipboard (image/PDF or text reader mode).
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.copy_selection(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.copy_selection(cx)),
        }
    }

    /// Scrolls vertically by `dy` logical pixels (image/PDF mode).
    pub fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.scroll_by(dy, cx));
        }
    }
}

impl Render for ReaderView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match &self.engine {
            ActiveEngine::Image(e) => div().size_full().child(e.clone()),
            ActiveEngine::Text(e) => div().size_full().child(e.clone()),
        }
    }
}
