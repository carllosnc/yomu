//! Unified reader view delegating to image or text reader engines.

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Window, div,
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

    /// Returns `true` while a modal overlay (such as the quote preview) is active.
    pub fn has_modal_open(&self, cx: &App) -> bool {
        match &self.engine {
            ActiveEngine::Image(e) => e.read(cx).quote_overlay.modal.is_some(),
            ActiveEngine::Text(e) => e.read(cx).quote_overlay.modal.is_some(),
        }
    }

    /// Dismisses an open reader overlay (quote modal or context menu), returning `true` if handled.
    pub fn dismiss_overlay_if_open(&mut self, cx: &mut Context<Self>) -> bool {
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| {
                let dismissed = v.quote_overlay.dismiss_if_open(cx);
                if dismissed {
                    cx.notify();
                }
                dismissed
            }),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| {
                let dismissed = v.quote_overlay.dismiss_if_open(cx);
                if dismissed {
                    cx.notify();
                }
                dismissed
            }),
        }
    }

    /// Advances to the next page or chapter.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.next_page(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.next_chapter(cx)),
        }
    }

    /// Returns to the previous page or chapter.
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.prev_page(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.prev_chapter(cx)),
        }
    }

    /// Toggles reading direction (image mode).
    pub fn toggle_direction(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.toggle_direction(cx));
        }
    }

    /// Toggles page layout (image mode).
    pub fn toggle_layout(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.toggle_layout(cx));
        }
    }

    /// Zooms in / increases font size.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.zoom_in(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.zoom_in(cx)),
        }
    }

    /// Zooms out / decreases font size.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.zoom_out(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.zoom_out(cx)),
        }
    }

    /// Resets zoom (image mode).
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.reset_zoom(cx));
        }
    }

    /// Copies selected text to clipboard (image/PDF or text reader mode).
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| v.copy_selection(cx)),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| v.copy_selection(cx)),
        }
    }

    /// Scrolls vertically by `dy` logical pixels (image/PDF mode).
    pub fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        if self.has_modal_open(cx) {
            return;
        }
        if let ActiveEngine::Image(e) = &self.engine {
            e.update(cx, |v, cx| v.scroll_by(dy, cx));
        }
    }

    #[cfg(test)]
    pub(crate) fn open_test_context_menu_for_test(&mut self, cx: &mut Context<Self>) {
        let pos = gpui::Point::new(gpui::px(12.0), gpui::px(18.0));
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| {
                v.quote_overlay.context_menu_pos = Some(pos);
                cx.notify();
            }),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| {
                v.quote_overlay.context_menu_pos = Some(pos);
                cx.notify();
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn open_test_quote_modal_for_test(&mut self, cx: &mut Context<Self>) {
        let input = yomu_core::QuoteCardInput {
            quote: "Test quote".into(),
            book_title: "Book".into(),
            author: None,
            location: yomu_core::QuoteLocation {
                page: Some(1),
                chapter: None,
                page_label: "Page".into(),
                chapter_label: "Chapter".into(),
            },
            style: yomu_core::QuoteCardStyle::Dark,
        };
        let strings = Strings::for_language(yomu_core::Language::En);
        match &self.engine {
            ActiveEngine::Image(e) => e.update(cx, |v, cx| {
                let modal = crate::views::spawn_quote_modal(
                    input,
                    strings,
                    |view: &mut ImageReaderView| &mut view.quote_overlay,
                    cx,
                );
                v.quote_overlay.modal = Some(modal);
                cx.notify();
            }),
            ActiveEngine::Text(e) => e.update(cx, |v, cx| {
                let modal = crate::views::spawn_quote_modal(
                    input,
                    strings,
                    |view: &mut TextReaderView| &mut view.quote_overlay,
                    cx,
                );
                v.quote_overlay.modal = Some(modal);
                cx.notify();
            }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, Point, TestAppContext, px};
    use std::path::PathBuf;
    use yomu_core::{Language, MediaFormat};

    #[gpui::test]
    fn dismiss_overlay_and_modal_gates_work_on_reader_view(cx: &mut TestAppContext) {
        let item = LibraryItem {
            id: "comic.cbz".into(),
            title: "Test Comic".into(),
            path: PathBuf::from("nonexistent.cbz"),
            format: MediaFormat::Cbz,
            kind: MediaKind::Comic,
        };
        let settings = AppSettings::default();
        let strings = Strings::for_language(Language::En);

        let reader =
            cx.new(|cx| ReaderView::open(item, "comic.cbz".into(), None, &settings, strings, cx));

        reader.update(cx, |r, cx| {
            assert!(!r.dismiss_overlay_if_open(cx));
            if let ActiveEngine::Image(img) = &r.engine {
                img.update(cx, |v, _| {
                    v.total_pages = 5;
                    v.current_page = 1;
                    v.quote_overlay.context_menu_pos = Some(Point::new(px(10.0), px(20.0)));
                });
            }
            assert!(r.dismiss_overlay_if_open(cx));
            assert!(!r.dismiss_overlay_if_open(cx));

            if let ActiveEngine::Image(img) = &r.engine {
                let input = yomu_core::QuoteCardInput {
                    quote: "Hello".into(),
                    book_title: "Test Comic".into(),
                    author: None,
                    location: yomu_core::QuoteLocation {
                        page: Some(2),
                        chapter: None,
                        page_label: "Page".into(),
                        chapter_label: "Chapter".into(),
                    },
                    style: yomu_core::QuoteCardStyle::Dark,
                };
                let modal = cx.new(|cx| crate::views::QuoteModal::new(input, strings, cx));
                img.update(cx, |v, _| v.quote_overlay.modal = Some(modal));
            }
            assert!(r.has_modal_open(cx));
            r.next_page(cx);
            r.prev_page(cx);
            if let ActiveEngine::Image(img) = &r.engine {
                assert_eq!(img.read(cx).current_page, 1);
            }
        });
    }
}
