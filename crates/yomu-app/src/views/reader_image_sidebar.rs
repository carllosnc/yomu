//! Left pages sidebar for [`ImageReaderView`].

use std::time::Instant;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement, Point,
    StatefulInteractiveElement, Styled, StyledImage, div, img, px,
};

use crate::theme;
use crate::views::reader_anims::{ScrollAnim, SidebarAnim};
use crate::views::reader_image::ImageReaderView;

pub(super) const SIDEBAR_WIDTH: f32 = 220.0;
const SIDEBAR_PAD: f32 = 0.0;
const THUMB_HEIGHT: f32 = 160.0;
const ITEM_HEIGHT: f32 = 196.0;
const ITEM_GAP: f32 = 0.0;
const ITEM_STRIDE: f32 = ITEM_HEIGHT + ITEM_GAP;
const MAX_SIDEBAR_THUMBS: usize = 120;
const MAX_THUMB_IN_FLIGHT: usize = 3;

impl ImageReaderView {
    /// Toggles visibility of the left pages sidebar with a smooth slide animation.
    pub fn toggle_pages_sidebar(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_w = self
            .anims
            .eval_sidebar(self.show_pages_sidebar, SIDEBAR_WIDTH, now);
        self.show_pages_sidebar = !self.show_pages_sidebar;
        if self.show_pages_sidebar {
            self.center_sidebar_on_current(false, cx);
        }
        let target_w = if self.show_pages_sidebar {
            SIDEBAR_WIDTH
        } else {
            0.0
        };
        self.anims.sidebar = Some(SidebarAnim::new(current_w, target_w));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    pub(super) fn center_sidebar_on_current(&mut self, animate: bool, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        let list_h = self.viewport_size.get().1.max(200.0);
        let target_y = -centered_sidebar_scroll_top(self.current_page, self.total_pages, list_h);
        if !animate {
            self.anims.sidebar_scroll = None;
            self.sidebar_scroll_handle
                .set_offset(Point::new(px(0.0), px(target_y)));
            return;
        }
        let now = Instant::now();
        let current_y = self
            .anims
            .sidebar_scroll
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| f32::from(self.sidebar_scroll_handle.offset().y));
        if (target_y - current_y).abs() < 0.5 {
            return;
        }
        self.anims.sidebar_scroll = Some(ScrollAnim::new(current_y, target_y));
        self.ensure_anim_loop(cx);
    }

    fn request_sidebar_thumb(&mut self, index: usize, anchor: usize, cx: &mut Context<Self>) {
        if self.sidebar_thumbs.contains_key(&index)
            || self.thumb_in_flight.contains(&index)
            || self.thumb_in_flight.len() >= MAX_THUMB_IN_FLIGHT
        {
            return;
        }
        let Some(source) = self.source.clone() else {
            return;
        };
        self.thumb_in_flight.insert(index);
        let executor = cx.background_executor().clone();
        let pdf_theme = self.pdf_theme;

        cx.spawn(async move |this, cx| {
            let decoded = executor
                .spawn(async move { source.decode_thumbnail(index, pdf_theme) })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.thumb_in_flight.remove(&index);
                if view.pdf_theme == pdf_theme
                    && let Some(thumb) = decoded
                {
                    if view.sidebar_thumbs.len() >= MAX_SIDEBAR_THUMBS
                        && let Some(farthest) = view
                            .sidebar_thumbs
                            .keys()
                            .copied()
                            .max_by_key(|k| k.abs_diff(anchor))
                        && let Some(old) = view.sidebar_thumbs.remove(&farthest)
                    {
                        view.pending_drops.push(old);
                    }
                    view.sidebar_thumbs.insert(index, thumb);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn render_pages_sidebar(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut list = div()
            .id("pages-sidebar-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll_handle)
            .on_scroll_wheel(cx.listener(|this, _, _, _| {
                this.anims.sidebar_scroll = None;
            }))
            .flex()
            .flex_col();

        if self.total_pages > 0 {
            let vp_h = self.viewport_size.get().1.max(300.0);
            let scroll_top = (-f32::from(self.sidebar_scroll_handle.offset().y)).max(0.0);
            let (first_vis, last_vis) = sidebar_visible_range(self.total_pages, scroll_top, vp_h);

            let top_spacer = first_vis as f32 * ITEM_STRIDE;
            let bottom_spacer =
                (self.total_pages.saturating_sub(last_vis + 1)) as f32 * ITEM_STRIDE;

            if top_spacer > 0.0 {
                list = list.child(div().h(px(top_spacer)).flex_shrink_0());
            }

            for idx in first_vis..=last_vis {
                let thumb_img = self
                    .sidebar_thumbs
                    .get(&idx)
                    .or_else(|| self.pages_cache.get(&idx))
                    .cloned();
                if thumb_img.is_none() {
                    self.request_sidebar_thumb(idx, first_vis, cx);
                }

                let is_active = idx == self.current_page;
                let preview = if let Some(render_img) = thumb_img {
                    img(render_img)
                        .w_full()
                        .h(px(THUMB_HEIGHT))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else {
                    div()
                        .w_full()
                        .h(px(THUMB_HEIGHT))
                        .rounded(theme::radius_md())
                        .bg(theme::surface_med())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!("{}", idx + 1))
                        .into_any_element()
                };

                let base = div()
                    .id(("sidebar-page", idx))
                    .w_full()
                    .h(px(ITEM_HEIGHT))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .py_2()
                    .px_2()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.jump_to_page(idx, cx);
                    }))
                    .child(preview)
                    .child(
                        div()
                            .text_xs()
                            .text_center()
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                theme::text_primary()
                            } else {
                                theme::text_secondary()
                            })
                            .child(format!("Page {}", idx + 1)),
                    );

                let card = if is_active {
                    base.bg(theme::surface_high())
                } else {
                    base.hover(|s| s.bg(theme::surface_med()))
                };

                list = list.child(card);
            }

            if bottom_spacer > 0.0 {
                list = list.child(div().h(px(bottom_spacer)).flex_shrink_0());
            }
        }

        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(theme::surface_low())
            .border_r_1()
            .border_color(theme::border_subtle())
            .flex()
            .flex_col()
            .child(list)
    }
}

fn centered_sidebar_scroll_top(index: usize, total: usize, list_h: f32) -> f32 {
    if total == 0 {
        return 0.0;
    }
    let idx = index.min(total - 1);
    let item_center = SIDEBAR_PAD + idx as f32 * ITEM_STRIDE + ITEM_HEIGHT * 0.5;
    let total_h = SIDEBAR_PAD * 2.0
        + total as f32 * ITEM_HEIGHT
        + (total.saturating_sub(1)) as f32 * ITEM_GAP;
    let max_scroll = (total_h - list_h).max(0.0);
    (item_center - list_h * 0.5).clamp(0.0, max_scroll)
}

fn sidebar_visible_range(total: usize, scroll_top: f32, viewport_h: f32) -> (usize, usize) {
    if total == 0 {
        return (0, 0);
    }
    let first = ((scroll_top - ITEM_STRIDE).max(0.0) / ITEM_STRIDE).floor() as usize;
    let first = first.min(total - 1);
    let last = (((scroll_top + viewport_h + ITEM_STRIDE) / ITEM_STRIDE).ceil() as usize)
        .min(total - 1)
        .max(first);
    (first, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_visible_range_clamps_to_total_pages() {
        assert_eq!(sidebar_visible_range(10, 0.0, 300.0), (0, 3));
        assert_eq!(sidebar_visible_range(10, 1200.0, 300.0), (5, 9));
        assert_eq!(sidebar_visible_range(2, 0.0, 600.0), (0, 1));
    }

    #[test]
    fn centered_sidebar_scroll_centers_target_item() {
        let top_first = centered_sidebar_scroll_top(0, 20, 400.0);
        assert_eq!(top_first, 0.0);
        let top_mid = centered_sidebar_scroll_top(10, 20, 400.0);
        assert!(top_mid > 0.0);
        let expected_center = SIDEBAR_PAD + 10.0 * ITEM_STRIDE + ITEM_HEIGHT * 0.5;
        assert!((top_mid + 200.0 - expected_center).abs() < 0.01);
    }
}
