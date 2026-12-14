//! Text-based reader view for `.epub`, `.txt`, and `.md` books.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    RenderImage, ScrollHandle, SharedString, Styled, Window, div,
};
use yomu_core::{Chapter, LibraryItem, TextBookReader, TocEntry};
use yomu_shared::{AppSettings, ReaderTheme, ReadingPosition, ReadingProgress, Strings};

use crate::theme::{self, ReaderColors};
use crate::views::reader_image::ReaderBackEvent;
use crate::views::reader_text_images::decode_chapter_images;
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
    pub(super) chapter_images: HashMap<String, Arc<RenderImage>>,
    pub(super) pending_drops: Vec<Arc<RenderImage>>,
    pub(super) show_toc: bool,
    pub(super) toc_scroll_handle: ScrollHandle,
    pub(super) last_scrolled_toc_idx: Option<usize>,
    pub(super) font_size: f32,
    pub(super) line_height: f32,
    pub(super) reader_theme: ReaderTheme,
    error: Option<String>,
    pub(super) strings: Strings,
    pub(super) page_index: usize,
    pub(super) page_count: usize,
    pub(super) pending_last_page: bool,
    pub(super) pending_anchor: Option<String>,
    pub(super) pending_block: Option<usize>,
    pub(super) active_toc_override: Option<usize>,
    pub(super) current_page_first_block: usize,
    pub(super) last_emitted_pos: Option<(usize, usize)>,
    pub(super) selection: TextSelectionState,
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
        let (initial_chapter, initial_block) = initial_progress
            .as_ref()
            .map(|p| match p.position {
                ReadingPosition::Chapter {
                    chapter_index,
                    scroll_offset,
                } => (chapter_index, scroll_offset.max(0.0).round() as usize),
                ReadingPosition::Page { .. } => (0, 0),
            })
            .unwrap_or((0, 0));

        let view = Self {
            item_key,
            title: item.title,
            reader: None,
            toc: Vec::new(),
            chapter_index: initial_chapter,
            chapter_count: 0,
            chapter: None,
            chapter_images: HashMap::new(),
            pending_drops: Vec::new(),
            show_toc: false,
            toc_scroll_handle: ScrollHandle::new(),
            last_scrolled_toc_idx: None,
            font_size: settings.reader_font_size,
            line_height: settings.reader_line_height,
            reader_theme: settings.reader_theme,
            error: None,
            strings,
            page_index: 0,
            page_count: 1,
            pending_last_page: false,
            pending_anchor: None,
            pending_block: (initial_block > 0).then_some(initial_block),
            active_toc_override: None,
            current_page_first_block: 0,
            last_emitted_pos: None,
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

    /// Moves to the next page, advancing to the next chapter at the end of the current one.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        self.pending_anchor = None;
        self.pending_block = None;
        self.active_toc_override = None;
        if self.page_index + 1 < self.page_count {
            self.page_index += 1;
            self.selection.clear();
            self.quote_overlay.context_menu_pos = None;
            cx.notify();
        } else if self.chapter_index + 1 < self.chapter_count {
            self.pending_last_page = false;
            self.load_chapter(self.chapter_index + 1, cx);
        }
    }

    /// Moves to the previous page, returning to the previous chapter's last page at page 0.
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        self.pending_anchor = None;
        self.pending_block = None;
        self.active_toc_override = None;
        if self.page_index > 0 {
            self.page_index -= 1;
            self.selection.clear();
            self.quote_overlay.context_menu_pos = None;
            cx.notify();
        } else if self.chapter_index > 0 {
            self.pending_last_page = true;
            self.load_chapter(self.chapter_index - 1, cx);
        }
    }

    /// Moves to the next chapter.
    pub fn next_chapter(&mut self, cx: &mut Context<Self>) {
        if self.chapter_index + 1 < self.chapter_count {
            self.pending_last_page = false;
            self.pending_anchor = None;
            self.pending_block = None;
            self.active_toc_override = None;
            self.load_chapter(self.chapter_index + 1, cx);
        }
    }

    /// Moves to the previous chapter.
    pub fn prev_chapter(&mut self, cx: &mut Context<Self>) {
        if self.chapter_index > 0 {
            self.pending_last_page = false;
            self.pending_anchor = None;
            self.pending_block = None;
            self.active_toc_override = None;
            self.load_chapter(self.chapter_index - 1, cx);
        }
    }

    pub(super) fn navigate_to_toc_entry(&mut self, toc_idx: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.toc.get(toc_idx).cloned() else {
            return;
        };
        self.pending_last_page = false;
        self.pending_anchor = entry.fragment;
        self.pending_block = None;
        self.active_toc_override = Some(toc_idx);
        self.selection.clear();
        self.quote_overlay.context_menu_pos = None;

        if entry.chapter_index == self.chapter_index {
            if self.pending_anchor.is_none() {
                self.page_index = 0;
            }
            cx.notify();
        } else {
            self.load_chapter(entry.chapter_index, cx);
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
        self.page_index = 0;
        self.page_count = 1;
        self.error = None;
        for (_, img) in self.chapter_images.drain() {
            self.pending_drops.push(img);
        }
        self.selection.clear();
        self.quote_overlay.context_menu_pos = None;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = executor
                .spawn(async move {
                    let ch = reader.chapter(index)?;
                    let imgs = decode_chapter_images(&reader, &ch.blocks);
                    Ok::<_, yomu_core::YomuError>((ch, imgs))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.chapter_index != index {
                    return;
                }
                match res {
                    Ok((ch, imgs)) => {
                        view.selection.set_blocks(&ch.blocks);
                        view.chapter_images = imgs;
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

    pub(super) fn emit_progress(&mut self, cx: &mut Context<Self>) {
        let pos = (self.chapter_index, self.current_page_first_block);
        if self.last_emitted_pos == Some(pos) {
            return;
        }
        self.last_emitted_pos = Some(pos);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        cx.emit(TextProgressEvent {
            key: self.item_key.clone(),
            progress: ReadingProgress {
                position: ReadingPosition::Chapter {
                    chapter_index: self.chapter_index,
                    scroll_offset: self.current_page_first_block as f32,
                },
                total: self.chapter_count,
                completed: self.chapter_count > 0
                    && self.chapter_index + 1 >= self.chapter_count
                    && self.page_index + 1 >= self.page_count,
                last_opened_unix: now,
                reading_direction: None,
                page_layout: None,
            },
        });
    }
}

impl Render for TextReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for img in self.pending_drops.drain(..) {
            let _ = window.drop_image(img);
        }
        let colors = ReaderColors::for_theme(self.reader_theme);
        let content = if let Some(err) = &self.error {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme::text_muted())
                .child(SharedString::from(err.clone()))
                .into_any_element()
        } else if self.chapter.is_some() {
            self.render_paginated_page(window, &colors, cx)
        } else {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme::text_muted())
                .child("Loading...")
                .into_any_element()
        };

        let hud = self.render_hud(cx);
        let toc_drawer = self.render_toc_drawer(cx);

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
            .bg(theme::bg_base())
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
                anchors: HashMap::new(),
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
