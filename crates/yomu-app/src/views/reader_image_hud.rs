//! HUD toolbar, page box rendering, and quote modal launcher for [`ImageReaderView`].

use gpui::{
    Context, FontWeight, IntoElement, ObjectFit, ParentElement, SharedString, Styled, StyledImage,
    div, img, prelude::FluentBuilder, px,
};
use yomu_core::{PageLayout, QuoteCardInput, QuoteLocation, ReadingDirection, ZoomMode};
use yomu_shared::ReaderTheme;

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_MINUS, ICON_PLUS};
use crate::components::{hud_back_btn, hud_icon_btn, hud_pill_btn};
use crate::theme;
use crate::views::page_source::{compute_page_draw_size, loading_page_placeholder, zoom_label};
use crate::views::reader_image::{ImageReaderView, PdfThemeEvent, ReaderBackEvent};
use crate::views::{quote_style_for_theme, spawn_quote_modal};

impl ImageReaderView {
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

    /// Page layout is fixed to single-page for now.
    pub fn toggle_layout(&mut self, _cx: &mut Context<Self>) {}

    /// Cycles the PDF reading theme (`Light` -> `Dark` -> `Sepia`) and re-renders cached pages.
    pub fn toggle_pdf_theme(&mut self, cx: &mut Context<Self>) {
        if !self.is_pdf {
            return;
        }
        self.pdf_theme = match self.pdf_theme {
            ReaderTheme::Light => ReaderTheme::Dark,
            ReaderTheme::Dark => ReaderTheme::Sepia,
            ReaderTheme::Sepia => ReaderTheme::Light,
        };
        self.pages_cache.clear();
        self.in_flight.clear();
        cx.emit(PdfThemeEvent(self.pdf_theme));
        self.prefetch_around_current(cx);
        cx.notify();
    }

    pub(super) fn open_quote_modal(&mut self, cx: &mut Context<Self>) {
        let Some(quote) = self
            .pdf_selection
            .selected_text()
            .filter(|t| !t.trim().is_empty())
        else {
            return;
        };
        let input = QuoteCardInput {
            quote,
            book_title: self.title.clone(),
            author: None,
            location: QuoteLocation {
                page: Some(self.current_page + 1),
                chapter: None,
                page_label: self.strings.page_label.to_string(),
                chapter_label: self.strings.chapter_label.to_string(),
            },
            style: quote_style_for_theme(self.pdf_theme),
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

    pub(super) fn render_page_box(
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

    pub(super) fn render_hud(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page_counter = if self.total_pages == 0 {
            "0 / 0".to_string()
        } else {
            format!("{} / {}", self.current_page + 1, self.total_pages)
        };
        let theme_label = match self.pdf_theme {
            ReaderTheme::Light => "LIGHT",
            ReaderTheme::Dark => "DARK",
            ReaderTheme::Sepia => "SEPIA",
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
                    .gap_3()
                    .child(hud_back_btn(
                        "reader-back",
                        self.strings.back_to_library,
                        cx.listener(|_, _, _, cx| cx.emit(ReaderBackEvent)),
                    ))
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
                    .when_some(self.is_pdf.then_some(theme_label), |row, label| {
                        row.child(hud_pill_btn(
                            "pdf-theme-btn",
                            label,
                            None,
                            cx.listener(|this, _, _, cx| this.toggle_pdf_theme(cx)),
                        ))
                    })
                    .child(hud_icon_btn(
                        "zoom-out-btn",
                        ICON_MINUS,
                        cx.listener(|this, _, _, cx| this.zoom_out(cx)),
                    ))
                    .child(hud_pill_btn(
                        "zoom-mode-btn",
                        zoom_label(self.zoom),
                        None,
                        cx.listener(|this, _, _, cx| this.cycle_zoom_mode(cx)),
                    ))
                    .child(hud_icon_btn(
                        "zoom-in-btn",
                        ICON_PLUS,
                        cx.listener(|this, _, _, cx| this.zoom_in(cx)),
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};
    use std::sync::Arc;
    use yomu_core::{
        Language, LibraryItem, MediaFormat, MediaKind, PdfGlyphBox, PdfTextPage, QuoteCardStyle,
    };
    use yomu_shared::{AppSettings, Strings};

    #[gpui::test]
    fn pdf_reader_opens_and_closes_quote_modal_with_page_metadata(cx: &mut TestAppContext) {
        let item = LibraryItem {
            id: "doc.pdf".into(),
            title: "Sample PDF".into(),
            path: std::path::PathBuf::from("nonexistent-sample.pdf"),
            format: MediaFormat::Pdf,
            kind: MediaKind::Comic,
        };
        let settings = AppSettings {
            pdf_theme: ReaderTheme::Sepia,
            ..AppSettings::default()
        };
        let strings = Strings::for_language(Language::En);

        let view = cx.new(|cx| {
            let mut reader =
                ImageReaderView::new(item, "doc.pdf".into(), None, &settings, strings, cx);
            reader.current_page = 3;
            reader.pdf_selection.insert_text(
                3,
                Arc::new(PdfTextPage {
                    glyphs: vec![
                        PdfGlyphBox {
                            text: "Hello".into(),
                            x: 0.1,
                            y: 0.1,
                            width: 0.2,
                            height: 0.05,
                        },
                        PdfGlyphBox {
                            text: "world".into(),
                            x: 0.35,
                            y: 0.1,
                            width: 0.2,
                            height: 0.05,
                        },
                    ],
                }),
            );
            reader.pdf_selection.set_selected_for_test(3, vec![0, 1]);
            reader
        });

        view.update(cx, |v, cx| v.open_quote_modal(cx));
        cx.run_until_parked();

        let modal = view
            .read_with(cx, |v, _| v.quote_overlay.modal.clone())
            .expect("modal open");
        modal.read_with(cx, |m, _| {
            assert_eq!(m.input().book_title, "Sample PDF");
            assert_eq!(m.input().author, None);
            assert_eq!(m.input().location.page, Some(4));
            assert_eq!(m.input().location.chapter, None);
            assert_eq!(m.input().style, QuoteCardStyle::Sepia);
            assert_eq!(m.input().quote, "Hello world");
        });

        modal.update(cx, |m, cx| m.close(cx));
        view.read_with(cx, |v, _| {
            assert!(v.quote_overlay.modal.is_none());
            assert!(v.quote_overlay.needs_focus);
        });
    }

    #[gpui::test]
    fn pdf_reader_ignores_whitespace_only_selection_for_quote_modal(cx: &mut TestAppContext) {
        let item = LibraryItem {
            id: "ws.pdf".into(),
            title: "Blank".into(),
            path: std::path::PathBuf::from("nonexistent-ws.pdf"),
            format: MediaFormat::Pdf,
            kind: MediaKind::Comic,
        };
        let settings = AppSettings::default();
        let strings = Strings::for_language(Language::En);

        let view = cx.new(|cx| {
            let mut reader =
                ImageReaderView::new(item, "ws.pdf".into(), None, &settings, strings, cx);
            reader.pdf_selection.insert_text(
                0,
                Arc::new(PdfTextPage {
                    glyphs: vec![PdfGlyphBox {
                        text: "   ".into(),
                        x: 0.1,
                        y: 0.1,
                        width: 0.1,
                        height: 0.05,
                    }],
                }),
            );
            reader.pdf_selection.set_selected_for_test(0, vec![0]);
            reader
        });

        view.update(cx, |v, cx| v.open_quote_modal(cx));
        view.read_with(cx, |v, _| assert!(v.quote_overlay.modal.is_none()));
    }
}
