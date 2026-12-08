//! Text-based reader view for `.epub`, `.txt`, and `.md` books.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use yomu_core::{Chapter, LibraryItem, TextBookReader, TocEntry};
use yomu_shared::{AppSettings, ReaderTheme, ReadingPosition, ReadingProgress, Strings};

use crate::theme::ReaderColors;
use crate::views::reader_image::ReaderBackEvent;
use crate::views::reader_text_selection::TextSelectionState;
use crate::views::{QuoteOverlayState, render_quote_overlays};

/// Emitted when text reading progress changes.
#[derive(Debug, Clone)]
pub struct TextProgressEvent {
    /// Item key in `ProgressStore`.
    pub key: String,
    /// Updated progress snapshot.
    pub progress: ReadingProgress,
}

/// Emitted when the user changes font size or reader color theme.
#[derive(Debug, Clone, Copy)]
pub struct ReaderPrefsEvent {
    /// Updated font size in logical pixels.
    pub font_size: f32,
    /// Updated reader color theme.
    pub reader_theme: ReaderTheme,
}

/// GPUI view for reading EPUB, TXT, and Markdown books.
pub struct TextReaderView {
    item_key: String,
    pub(super) title: String,
    pub(super) reader: Option<Arc<TextBookReader>>,
    pub(super) toc: Vec<TocEntry>,
    pub(super) chapter_index: usize,
    pub(super) chapter_count: usize,
    pub(super) chapter: Option<Chapter>,
    pub(super) show_toc: bool,
    font_size: f32,
    line_height: f32,
    pub(super) reader_theme: ReaderTheme,
    error: Option<String>,
    pub(super) strings: Strings,
    selection: TextSelectionState,
    pub(super) quote_overlay: QuoteOverlayState,
}

impl EventEmitter<TextProgressEvent> for TextReaderView {}
impl EventEmitter<ReaderPrefsEvent> for TextReaderView {}
impl EventEmitter<ReaderBackEvent> for TextReaderView {}

impl TextReaderView {
    /// Opens a book file and restores `initial_progress`.
    pub fn new(
        item: LibraryItem,
        item_key: String,
        initial_progress: Option<ReadingProgress>,
        settings: &AppSettings,
        strings: Strings,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_chapter = initial_progress
            .as_ref()
            .map(|p| match p.position {
                ReadingPosition::Chapter { chapter_index, .. } => chapter_index,
                ReadingPosition::Page { .. } => 0,
            })
            .unwrap_or(0);

        let view = Self {
            item_key,
            title: item.title,
            reader: None,
            toc: Vec::new(),
            chapter_index: initial_chapter,
            chapter_count: 0,
            chapter: None,
            show_toc: false,
            font_size: settings.reader_font_size,
            line_height: settings.reader_line_height,
            reader_theme: settings.reader_theme,
            error: None,
            strings,
            selection: TextSelectionState::default(),
            quote_overlay: QuoteOverlayState::new(cx),
        };

        let path: PathBuf = item.path;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = executor
                .spawn(async move { TextBookReader::open(&path).map(Arc::new) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok(reader) => {
                        view.chapter_count = reader.chapter_count();
                        view.toc = reader.toc().to_vec();
                        if let Some(meta_title) = &reader.metadata().title {
                            view.title = meta_title.clone();
                        }
                        if view.chapter_count > 0 {
                            view.chapter_index = view.chapter_index.min(view.chapter_count - 1);
                        } else {
                            view.chapter_index = 0;
                        }
                        view.reader = Some(reader);
                        view.load_chapter(view.chapter_index, cx);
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

    /// Moves to the next chapter.
    pub fn next_chapter(&mut self, cx: &mut Context<Self>) {
        if self.chapter_index + 1 < self.chapter_count {
            self.load_chapter(self.chapter_index + 1, cx);
        }
    }

    /// Moves to the previous chapter.
    pub fn prev_chapter(&mut self, cx: &mut Context<Self>) {
        if self.chapter_index > 0 {
            self.load_chapter(self.chapter_index - 1, cx);
        }
    }

    /// Increases reading font size.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.font_size = (self.font_size + 1.5).min(30.0);
        cx.emit(ReaderPrefsEvent {
            font_size: self.font_size,
            reader_theme: self.reader_theme,
        });
        cx.notify();
    }

    /// Decreases reading font size.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.font_size = (self.font_size - 1.5).max(12.0);
        cx.emit(ReaderPrefsEvent {
            font_size: self.font_size,
            reader_theme: self.reader_theme,
        });
        cx.notify();
    }

    /// Returns the currently selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        self.selection.selected_text()
    }

    /// Copies currently selected text (if any) to the OS clipboard.
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(super) fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        self.reader_theme = match self.reader_theme {
            ReaderTheme::Dark => ReaderTheme::Sepia,
            ReaderTheme::Sepia => ReaderTheme::Light,
            ReaderTheme::Light => ReaderTheme::Dark,
        };
        cx.emit(ReaderPrefsEvent {
            font_size: self.font_size,
            reader_theme: self.reader_theme,
        });
        cx.notify();
    }

    pub(super) fn load_chapter(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(reader) = self.reader.clone() else {
            return;
        };
        self.chapter_index = index;
        self.selection.clear();
        self.quote_overlay.context_menu_pos = None;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = executor.spawn(async move { reader.chapter(index) }).await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok(ch) => {
                        view.selection.set_blocks(&ch.blocks);
                        view.chapter = Some(ch);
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
    }

    fn emit_progress(&self, cx: &mut Context<Self>) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        cx.emit(TextProgressEvent {
            key: self.item_key.clone(),
            progress: ReadingProgress {
                position: ReadingPosition::Chapter {
                    chapter_index: self.chapter_index,
                    scroll_offset: 0.0,
                },
                total: self.chapter_count,
                completed: self.chapter_count > 0 && self.chapter_index + 1 >= self.chapter_count,
                last_opened_unix: now,
                reading_direction: None,
                page_layout: None,
            },
        });
    }
}

impl Render for TextReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ReaderColors::for_theme(self.reader_theme);
        let hud = self.render_hud(&colors, cx);
        let toc_drawer = self.render_toc_drawer(&colors, cx);

        let content = if let Some(err) = &self.error {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(colors.muted)
                .child(SharedString::from(err.clone()))
                .into_any_element()
        } else if let Some(ch) = &self.chapter {
            self.selection.begin_frame_layout();
            let blocks = ch.blocks.iter().enumerate().map(|(idx, block)| {
                self.selection
                    .render_block(idx, block, self.font_size, self.line_height, &colors)
            });

            div()
                .id("text-scroll")
                .flex_1()
                .h_full()
                .overflow_y_scroll()
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                        this.quote_overlay.context_menu_pos = None;
                        if this.selection.handle_mouse_down(ev.position) {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                        if this.quote_overlay.modal.is_none()
                            && this
                                .selection
                                .selected_text()
                                .is_some_and(|t| !t.trim().is_empty())
                        {
                            this.quote_overlay.context_menu_pos = Some(ev.position);
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                    let left_pressed = ev.pressed_button == Some(MouseButton::Left);
                    if this.selection.handle_mouse_move(ev.position, left_pressed) {
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                        if this.selection.handle_mouse_up(ev.position) {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                        if this.selection.handle_mouse_up(ev.position) {
                            cx.notify();
                        }
                    }),
                )
                .flex()
                .justify_center()
                .px_8()
                .py_6()
                .child(
                    div()
                        .w_full()
                        .max_w(px(720.0))
                        .flex()
                        .flex_col()
                        .children(blocks),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(colors.muted)
                .child("Loading...")
                .into_any_element()
        };

        let (menu_el, modal_el) = render_quote_overlays(
            &mut self.quote_overlay,
            window,
            self.strings,
            |view: &mut Self| &mut view.quote_overlay,
            |view, cx| view.copy_selection(cx),
            |view, cx| view.open_quote_modal(cx),
            cx,
        );

        div()
            .track_focus(&self.quote_overlay.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.bg)
            .child(hud)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children(toc_drawer)
                    .child(content),
            )
            .children(menu_el)
            .children(modal_el)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};
    use yomu_core::{Language, MediaFormat, MediaKind, QuoteCardStyle};

    #[gpui::test]
    fn text_reader_opens_and_closes_quote_modal_with_chapter_metadata(cx: &mut TestAppContext) {
        let item = LibraryItem {
            id: "book.txt".into(),
            title: "Meditations".into(),
            path: PathBuf::from("nonexistent-book.txt"),
            format: MediaFormat::Txt,
            kind: MediaKind::Book,
        };
        let settings = AppSettings {
            reader_theme: ReaderTheme::Light,
            ..AppSettings::default()
        };
        let strings = Strings::for_language(Language::En);

        let view = cx.new(|cx| {
            let mut reader =
                TextReaderView::new(item, "book.txt".into(), None, &settings, strings, cx);
            reader.chapter = Some(Chapter {
                title: "Book IV".into(),
                blocks: Vec::new(),
            });
            reader
                .selection
                .set_plain_blocks(vec!["Waste no more time.".into()]);
            reader.selection.begin_drag(0, 0);
            reader.selection.update_drag(0, 19);
            reader.selection.end_drag();
            reader
        });

        view.update(cx, |v, cx| v.open_quote_modal(cx));
        cx.run_until_parked();

        let modal = view
            .read_with(cx, |v, _| v.quote_overlay.modal.clone())
            .expect("modal open");
        modal.read_with(cx, |m, _| {
            assert_eq!(m.input().book_title, "Meditations");
            assert_eq!(m.input().location.page, None);
            assert_eq!(m.input().location.chapter.as_deref(), Some("Book IV"));
            assert_eq!(m.input().style, QuoteCardStyle::Light);
            assert_eq!(m.input().quote, "Waste no more time.");
        });

        modal.update(cx, |m, cx| m.close(cx));
        view.read_with(cx, |v, _| {
            assert!(v.quote_overlay.modal.is_none());
            assert!(v.quote_overlay.needs_focus);
        });
    }

    #[gpui::test]
    fn text_reader_ignores_whitespace_only_selection_for_quote_modal(cx: &mut TestAppContext) {
        let item = LibraryItem {
            id: "ws.txt".into(),
            title: "Whitespace".into(),
            path: PathBuf::from("nonexistent-ws.txt"),
            format: MediaFormat::Txt,
            kind: MediaKind::Book,
        };
        let settings = AppSettings::default();
        let strings = Strings::for_language(Language::En);

        let view = cx.new(|cx| {
            let mut reader =
                TextReaderView::new(item, "ws.txt".into(), None, &settings, strings, cx);
            reader.selection.set_plain_blocks(vec!["   \t  ".into()]);
            reader.selection.begin_drag(0, 0);
            reader.selection.update_drag(0, 6);
            reader.selection.end_drag();
            reader
        });

        view.update(cx, |v, cx| v.open_quote_modal(cx));
        view.read_with(cx, |v, _| assert!(v.quote_overlay.modal.is_none()));
    }
}
