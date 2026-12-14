//! HUD toolbar, table-of-contents drawer, and quote modal launcher for [`TextReaderView`].

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use yomu_core::{QuoteCardInput, QuoteLocation};
use yomu_shared::ReaderTheme;

use crate::assets::{
    ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_BOOK, ICON_CONTRAST, ICON_FILE_TEXT, ICON_MINUS,
    ICON_MOON, ICON_PLUS, ICON_SUN, icon,
};
use crate::components::{
    hud_back_btn, hud_divider, hud_icon_btn, hud_pill_btn, hud_toggle_pill_btn,
};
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

    pub(super) fn render_hud(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (theme_label, theme_icon) = match self.reader_theme {
            ReaderTheme::Dark => ("dark", ICON_MOON),
            ReaderTheme::Light => ("light", ICON_SUN),
            ReaderTheme::Sepia => ("sepia", ICON_CONTRAST),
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
                    .gap_2()
                    .child(hud_back_btn(
                        "text-reader-back",
                        self.strings.back_to_library,
                        cx.listener(|this, _, window, cx| {
                            for (_, img) in this.chapter_images.drain() {
                                let _ = window.drop_image(img);
                            }
                            for img in this.pending_drops.drain(..) {
                                let _ = window.drop_image(img);
                            }
                            cx.emit(ReaderBackEvent);
                        }),
                    ))
                    .child(hud_divider())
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
                    .child(hud_toggle_pill_btn(
                        "toc-toggle-btn",
                        self.strings.toc_label,
                        Some(ICON_BOOK),
                        self.show_toc,
                        cx.listener(|this, _, _, cx| {
                            this.show_toc = !this.show_toc;
                            if this.show_toc {
                                this.last_scrolled_toc_idx = None;
                            }
                            cx.notify();
                        }),
                    ))
                    .child(hud_divider())
                    .child(hud_icon_btn(
                        "prev-ch-btn",
                        ICON_ARROW_LEFT,
                        cx.listener(|this, _, _, cx| this.prev_chapter(cx)),
                    ))
                    .child(
                        div()
                            .px_2()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child(ch_counter),
                    )
                    .child(hud_icon_btn(
                        "next-ch-btn",
                        ICON_ARROW_RIGHT,
                        cx.listener(|this, _, _, cx| this.next_chapter(cx)),
                    ))
                    .child(hud_divider())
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
                    .child(hud_divider())
                    .child(hud_pill_btn(
                        "reader-theme-btn",
                        theme_label,
                        Some(theme_icon),
                        cx.listener(|this, _, _, cx| this.cycle_theme(cx)),
                    )),
            )
    }

    pub(super) fn render_toc_drawer(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.show_toc {
            return None;
        }
        let has_nesting = self.toc.iter().any(|e| e.depth > 0);
        let active_toc_idx = self.active_toc_entry_index();
        if let Some(idx) = active_toc_idx
            && self.last_scrolled_toc_idx != Some(idx)
        {
            self.toc_scroll_handle.scroll_to_item(idx);
            self.last_scrolled_toc_idx = Some(idx);
        }

        let entries = self.toc.iter().enumerate().map(|(toc_idx, entry)| {
            let active = active_toc_idx == Some(toc_idx);
            let label: SharedString = entry.title.clone().into();
            let indent = 10.0 + (entry.depth.min(3) as f32) * 14.0;
            let item_icon = if has_nesting && entry.depth == 0 {
                ICON_BOOK
            } else {
                ICON_FILE_TEXT
            };
            let icon_color = if active {
                theme::text_primary()
            } else {
                theme::text_muted()
            };
            let weight = if has_nesting && entry.depth == 0 {
                FontWeight::SEMIBOLD
            } else if active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            };

            div()
                .id(SharedString::from(format!("toc-{toc_idx}")))
                .cursor_pointer()
                .pl(px(indent))
                .pr_3()
                .py_1p5()
                .rounded(theme::radius_md())
                .bg(if active {
                    theme::surface_high()
                } else {
                    gpui::transparent_black()
                })
                .hover(|s| {
                    if active {
                        s
                    } else {
                        s.bg(theme::surface_med()).text_color(theme::text_primary())
                    }
                })
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_weight(weight)
                .text_color(if active {
                    theme::text_primary()
                } else {
                    theme::text_muted()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.navigate_to_toc_entry(toc_idx, cx);
                }))
                .child(icon(item_icon, 14.0, icon_color))
                .child(div().flex_1().truncate().child(label))
        });

        Some(
            div()
                .id("toc-drawer")
                .w(px(260.0))
                .h_full()
                .bg(theme::surface_low())
                .border_r_1()
                .border_color(theme::border_subtle())
                .flex()
                .flex_col()
                .child(
                    div()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(theme::border_subtle())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_muted())
                        .child(self.strings.toc_label),
                )
                .child(
                    div()
                        .id("toc-drawer-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.toc_scroll_handle)
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .children(entries),
                ),
        )
    }

    fn active_toc_entry_index(&self) -> Option<usize> {
        let anchors = self.chapter.as_ref().map(|c| &c.anchors);
        resolve_active_toc_entry(
            &self.toc,
            self.chapter_index,
            anchors,
            self.current_page_first_block,
            self.active_toc_override,
        )
    }

    pub(super) fn render_page_eyebrow(
        &self,
        page_count: usize,
        colors: &ReaderColors,
    ) -> Option<gpui::AnyElement> {
        if self.chapter_count <= 1 && page_count <= 1 {
            return None;
        }
        let total_pages = page_count.max(1);
        let current_page = (self.page_index + 1).min(total_pages);
        let ratio = chapter_progress_ratio(self.page_index, total_pages);

        Some(
            div()
                .w_full()
                .max_w(px(760.0))
                .mb_4()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.muted)
                                .child(SharedString::from(format!(
                                    "{} {} / {}",
                                    self.strings.section_label,
                                    self.chapter_index + 1,
                                    self.chapter_count
                                ))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.muted)
                                .child(SharedString::from(format!(
                                    "{} {} / {}",
                                    self.strings.page_label, current_page, total_pages
                                ))),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(3.0))
                        .rounded(px(2.0))
                        .bg(colors.page_border)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(ratio))
                                .rounded(px(2.0))
                                .bg(colors.progress_fill),
                        ),
                )
                .into_any_element(),
        )
    }
}

fn resolve_active_toc_entry(
    toc: &[yomu_core::TocEntry],
    chapter_index: usize,
    anchors: Option<&std::collections::HashMap<String, usize>>,
    current_page_first_block: usize,
    active_toc_override: Option<usize>,
) -> Option<usize> {
    if let Some(idx) = active_toc_override
        && toc
            .get(idx)
            .is_some_and(|e| e.chapter_index == chapter_index)
    {
        return Some(idx);
    }

    let by_anchor = toc
        .iter()
        .enumerate()
        .filter(|(_, e)| e.chapter_index == chapter_index)
        .filter_map(|(idx, e)| {
            let start_block = match e.fragment.as_deref() {
                Some(f) => anchors.and_then(|a| a.get(f).copied())?,
                None => 0,
            };
            (start_block <= current_page_first_block).then_some(idx)
        })
        .next_back();

    by_anchor.or_else(|| toc.iter().position(|e| e.chapter_index == chapter_index))
}

fn chapter_progress_ratio(page_index: usize, page_count: usize) -> f32 {
    if page_count == 0 {
        return 0.0;
    }
    let current = (page_index + 1).min(page_count) as f32;
    (current / page_count as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use yomu_core::TocEntry;

    use super::{chapter_progress_ratio, resolve_active_toc_entry};

    #[test]
    fn chapter_progress_ratio_tracks_pages_and_clamps() {
        assert_eq!(chapter_progress_ratio(0, 0), 0.0);
        assert_eq!(chapter_progress_ratio(0, 1), 1.0);
        assert!((chapter_progress_ratio(0, 4) - 0.25).abs() < f32::EPSILON);
        assert!((chapter_progress_ratio(1, 4) - 0.5).abs() < f32::EPSILON);
        assert_eq!(chapter_progress_ratio(10, 4), 1.0);
    }

    #[test]
    fn active_toc_entry_skips_unresolved_fragments_and_honors_override() {
        let toc = vec![
            TocEntry {
                title: "Part I - I".into(),
                chapter_index: 4,
                fragment: Some("p1_c1".into()),
                depth: 1,
            },
            TocEntry {
                title: "Part II - II".into(),
                chapter_index: 4,
                fragment: Some("p2_c2".into()),
                depth: 1,
            },
            TocEntry {
                title: "Part III - II (missing anchor)".into(),
                chapter_index: 4,
                fragment: Some("missing".into()),
                depth: 1,
            },
        ];
        let mut anchors = HashMap::new();
        anchors.insert("p1_c1".into(), 0);
        anchors.insert("p2_c2".into(), 50);

        // Should match Part II - II (block 50 <= 60), NOT fall back to 0 for "missing".
        assert_eq!(
            resolve_active_toc_entry(&toc, 4, Some(&anchors), 60, None),
            Some(1)
        );
        // Explicit click override wins while in the same chapter_index.
        assert_eq!(
            resolve_active_toc_entry(&toc, 4, Some(&anchors), 40, Some(1)),
            Some(1)
        );
    }
}
