//! HUD toolbar rendering for [`ImageReaderView`].

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};

use crate::assets::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_LAYOUT, ICON_MINUS, ICON_PLUS};
use crate::components::{hud_back_btn, hud_icon_btn, hud_pill_btn};
use crate::theme;
use crate::views::page_source::{direction_label, layout_label, zoom_label};
use crate::views::reader_image::{ImageReaderView, ReaderBackEvent};

impl ImageReaderView {
    pub(super) fn render_hud(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dir_label = direction_label(self.direction);
        let layout_label = layout_label(self.layout);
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
                    .child(hud_pill_btn(
                        "dir-btn",
                        dir_label,
                        None,
                        cx.listener(|this, _, _, cx| this.toggle_direction(cx)),
                    ))
                    .child(hud_pill_btn(
                        "layout-btn",
                        layout_label,
                        Some(ICON_LAYOUT),
                        cx.listener(|this, _, _, cx| this.toggle_layout(cx)),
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
                    )),
            )
    }
}
