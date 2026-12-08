//! Text-based reader view for `.epub`, `.txt`, and `.md` books.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    ClipboardItem, Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use yomu_core::{Chapter, LibraryItem, TextBookReader, TocEntry};
use yomu_shared::{AppSettings, ReaderTheme, ReadingPosition, ReadingProgress, Strings};

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_BOOK, ICON_MINUS, ICON_PLUS, icon};
use crate::components::{hud_icon_btn, hud_pill_btn};
use crate::theme::{self, ReaderColors};
use crate::views::reader_image::ReaderBackEvent;
use crate::views::reader_text_selection::TextSelectionState;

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
    title: String,
    reader: Option<Arc<TextBookReader>>,
    toc: Vec<TocEntry>,
    chapter_index: usize,
    chapter_count: usize,
    chapter: Option<Chapter>,
    show_toc: bool,
    font_size: f32,
    line_height: f32,
    reader_theme: ReaderTheme,
    error: Option<String>,
    strings: Strings,
    selection: TextSelectionState,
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

    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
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

    fn load_chapter(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(reader) = self.reader.clone() else {
            return;
        };
        self.chapter_index = index;
        self.selection.clear();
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ReaderColors::for_theme(self.reader_theme);
        let theme_label = match self.reader_theme {
            ReaderTheme::Dark => "DARK",
            ReaderTheme::Light => "LIGHT",
            ReaderTheme::Sepia => "SEPIA",
        };
        let ch_counter = if self.chapter_count == 0 {
            "0 / 0".to_string()
        } else {
            format!("{} / {}", self.chapter_index + 1, self.chapter_count)
        };

        let hud = div()
            .w_full()
            .h(px(48.0))
            .px_4()
            .bg(colors.surface)
            .border_b_1()
            .border_color(colors.quote_border)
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
                            .id("text-reader-back")
                            .cursor_pointer()
                            .px_2p5()
                            .py_1()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReaderBackEvent)))
                            .child(icon(ICON_ARROW_LEFT, 14.0, colors.text))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(colors.text)
                                    .child(self.strings.back_to_library),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text)
                            .truncate()
                            .child(SharedString::from(self.title.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(hud_pill_btn(
                        "toc-toggle-btn",
                        self.strings.toc_label,
                        Some(ICON_BOOK),
                        cx.listener(|this, _, _, cx| {
                            this.show_toc = !this.show_toc;
                            cx.notify();
                        }),
                    ))
                    .child(hud_icon_btn(
                        "prev-ch-btn",
                        ICON_ARROW_LEFT,
                        cx.listener(|this, _, _, cx| this.prev_chapter(cx)),
                    ))
                    .child(div().text_xs().text_color(colors.muted).child(ch_counter))
                    .child(hud_icon_btn(
                        "next-ch-btn",
                        ICON_ARROW_RIGHT,
                        cx.listener(|this, _, _, cx| this.next_chapter(cx)),
                    ))
                    .child(hud_icon_btn(
                        "font-dec-btn",
                        ICON_MINUS,
                        cx.listener(|this, _, _, cx| this.zoom_out(cx)),
                    ))
                    .child(hud_icon_btn(
                        "font-inc-btn",
                        ICON_PLUS,
                        cx.listener(|this, _, _, cx| this.zoom_in(cx)),
                    ))
                    .child(hud_pill_btn(
                        "reader-theme-btn",
                        theme_label,
                        None,
                        cx.listener(|this, _, _, cx| this.cycle_theme(cx)),
                    )),
            );

        let toc_drawer = if self.show_toc {
            let entries = self.toc.iter().map(|entry| {
                let idx = entry.chapter_index;
                let active = idx == self.chapter_index;
                let label: SharedString = entry.title.clone().into();
                div()
                    .id(SharedString::from(format!("toc-{idx}")))
                    .cursor_pointer()
                    .px_3()
                    .py_1p5()
                    .rounded(theme::radius_md())
                    .bg(if active {
                        colors.bg
                    } else {
                        gpui::transparent_black()
                    })
                    .text_sm()
                    .text_color(if active { colors.text } else { colors.muted })
                    .truncate()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.load_chapter(idx, cx);
                        this.show_toc = false;
                    }))
                    .child(label)
            });

            Some(
                div()
                    .id("toc-drawer")
                    .w(px(240.0))
                    .h_full()
                    .overflow_y_scroll()
                    .bg(colors.surface)
                    .border_r_1()
                    .border_color(colors.quote_border)
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(entries),
            )
        } else {
            None
        };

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
                        if this.selection.handle_mouse_down(ev.position) {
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

        div()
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
    }
}
