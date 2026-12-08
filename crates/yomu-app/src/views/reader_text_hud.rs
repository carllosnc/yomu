//! HUD toolbar, table-of-contents drawer, and quote modal launcher for [`TextReaderView`].

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use yomu_core::{QuoteCardInput, QuoteLocation};
use yomu_shared::ReaderTheme;

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_BOOK, ICON_MINUS, ICON_PLUS, icon};
use crate::components::{hud_icon_btn, hud_pill_btn};
use crate::theme::{self, ReaderColors};
use crate::views::reader_image::ReaderBackEvent;
use crate::views::reader_text::TextReaderView;
use crate::views::{quote_style_for_theme, spawn_quote_modal};

impl TextReaderView {
    pub(super) fn open_quote_modal(&mut self, cx: &mut Context<Self>) {
        let Some(quote) = self.selected_text().filter(|t| !t.trim().is_empty()) else {
            return;
        };
        let input = QuoteCardInput {
            quote,
            book_title: self.title.clone(),
            author: self
                .reader
                .as_ref()
                .and_then(|r| r.metadata().author.clone()),
            location: QuoteLocation {
                page: None,
                chapter: self.chapter.as_ref().map(|c| c.title.clone()),
                page_label: self.strings.page_label.to_string(),
                chapter_label: self.strings.chapter_label.to_string(),
            },
            style: quote_style_for_theme(self.reader_theme),
        };
        let modal = spawn_quote_modal(
            input,
            self.strings,
            |view: &mut Self| &mut view.quote_overlay,
            cx,
        );
        self.quote_overlay.modal = Some(modal);
        cx.notify();
    }

    pub(super) fn render_hud(
        &self,
        colors: &ReaderColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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

        div()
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
            )
    }

    pub(super) fn render_toc_drawer(
        &self,
        colors: &ReaderColors,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.show_toc {
            return None;
        }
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
    }
}
