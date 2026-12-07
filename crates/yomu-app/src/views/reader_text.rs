//! Text-based reader view for `.epub`, `.txt`, and `.md` books.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use yomu_core::{Chapter, LibraryItem, TextBlock, TextBookReader, TocEntry};
use yomu_shared::{AppSettings, ReaderTheme, ReadingPosition, ReadingProgress, Strings};

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_BOOK, ICON_MINUS, ICON_PLUS, icon};
use crate::theme::{self, ReaderColors};
use crate::views::reader_image::ReaderBackEvent;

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
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let res = executor.spawn(async move { reader.chapter(index) }).await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok(ch) => {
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
                    .child(
                        div()
                            .id("toc-toggle-btn")
                            .cursor_pointer()
                            .px_2()
                            .py_1()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .text_color(colors.text)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_toc = !this.show_toc;
                                cx.notify();
                            }))
                            .child(icon(ICON_BOOK, 13.0, colors.text))
                            .child(self.strings.toc_label),
                    )
                    .child(
                        div()
                            .id("prev-ch-btn")
                            .cursor_pointer()
                            .p_1p5()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .on_click(cx.listener(|this, _, _, cx| this.prev_chapter(cx)))
                            .child(icon(ICON_ARROW_LEFT, 14.0, colors.text)),
                    )
                    .child(div().text_xs().text_color(colors.muted).child(ch_counter))
                    .child(
                        div()
                            .id("next-ch-btn")
                            .cursor_pointer()
                            .p_1p5()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .on_click(cx.listener(|this, _, _, cx| this.next_chapter(cx)))
                            .child(icon(ICON_ARROW_RIGHT, 14.0, colors.text)),
                    )
                    .child(
                        div()
                            .id("font-dec-btn")
                            .cursor_pointer()
                            .p_1p5()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_out(cx)))
                            .child(icon(ICON_MINUS, 13.0, colors.text)),
                    )
                    .child(
                        div()
                            .id("font-inc-btn")
                            .cursor_pointer()
                            .p_1p5()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_in(cx)))
                            .child(icon(ICON_PLUS, 13.0, colors.text)),
                    )
                    .child(
                        div()
                            .id("reader-theme-btn")
                            .cursor_pointer()
                            .px_2()
                            .py_1()
                            .rounded(theme::radius_md())
                            .bg(colors.bg)
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors.text)
                            .on_click(cx.listener(|this, _, _, cx| this.cycle_theme(cx)))
                            .child(theme_label),
                    ),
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
            let blocks = ch.blocks.iter().map(|block| match block {
                TextBlock::Heading { level, text } => {
                    let size = match level {
                        1 => self.font_size * 1.6,
                        2 => self.font_size * 1.35,
                        _ => self.font_size * 1.15,
                    };
                    div()
                        .text_size(px(size))
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.text)
                        .mt_4()
                        .mb_2()
                        .child(SharedString::from(text.clone()))
                        .into_any_element()
                }
                TextBlock::Paragraph(text) => div()
                    .text_size(px(self.font_size))
                    .line_height(px(self.font_size * self.line_height))
                    .text_color(colors.text)
                    .mb_3()
                    .child(SharedString::from(text.clone()))
                    .into_any_element(),
                TextBlock::Quote(text) => div()
                    .pl_4()
                    .border_l_2()
                    .border_color(colors.quote_border)
                    .text_size(px(self.font_size))
                    .line_height(px(self.font_size * self.line_height))
                    .text_color(colors.muted)
                    .mb_3()
                    .child(SharedString::from(text.clone()))
                    .into_any_element(),
                TextBlock::ImageRef { alt, href } => div()
                    .my_2()
                    .p_3()
                    .rounded(theme::radius_md())
                    .bg(colors.surface)
                    .text_xs()
                    .text_color(colors.muted)
                    .child(SharedString::from(if alt.is_empty() {
                        format!("[Image: {href}]")
                    } else {
                        format!("[Image: {alt}]")
                    }))
                    .into_any_element(),
            });

            div()
                .id("text-scroll")
                .flex_1()
                .h_full()
                .overflow_y_scroll()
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
