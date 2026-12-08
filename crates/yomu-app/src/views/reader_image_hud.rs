//! HUD toolbar rendering for [`ImageReaderView`].

use gpui::{
    Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};
use yomu_core::{PageLayout, ReadingDirection};
use yomu_shared::ReaderTheme;

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_MINUS, ICON_PLUS};
use crate::components::{hud_back_btn, hud_icon_btn, hud_pill_btn};
use crate::theme;
use crate::views::page_source::zoom_label;
use crate::views::reader_image::{ImageReaderView, PdfThemeEvent, ReaderBackEvent};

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
