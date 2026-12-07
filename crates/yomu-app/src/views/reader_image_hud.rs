//! HUD toolbar rendering for [`ImageReaderView`].

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::assets::{
    self, ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_MINUS, ICON_PANEL_VIEW, ICON_PLUS,
};
use crate::components::{hud_back_btn, hud_icon_btn, hud_pill_btn};
use crate::theme;
use crate::views::page_source::zoom_label;
use crate::views::reader_image::{ImageReaderView, ReaderBackEvent};

impl ImageReaderView {
    pub(super) fn render_hud(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page_counter = if self.total_pages == 0 {
            "0 / 0".to_string()
        } else {
            format!("{} / {}", self.current_page + 1, self.total_pages)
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
                    ))
                    .child(
                        div()
                            .id("panel-mode-btn")
                            .w(px(32.0))
                            .h(px(32.0))
                            .rounded(theme::radius_md())
                            .bg(if self.panel_mode {
                                theme::text_primary()
                            } else {
                                theme::surface_high()
                            })
                            .border_1()
                            .border_color(if self.panel_mode {
                                theme::text_primary()
                            } else {
                                theme::border_subtle()
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(if self.panel_mode {
                                    theme::text_secondary()
                                } else {
                                    theme::surface_med()
                                })
                            })
                            .child(assets::icon(
                                ICON_PANEL_VIEW,
                                15.0,
                                if self.panel_mode {
                                    theme::text_on_accent()
                                } else {
                                    theme::text_primary()
                                },
                            ))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_panel_mode(cx))),
                    ),
            )
    }
}
