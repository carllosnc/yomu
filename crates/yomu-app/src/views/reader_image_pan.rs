//! Mouse drag panning and Ctrl+Click region zoom for [`ImageReaderView`].

use std::time::Instant;

use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, px,
};
use yomu_core::{PageLayout, ReadingDirection, ZoomMode};

use crate::views::page_source::compute_draw_size_for_dims;
use crate::views::reader_anims::{ScrollAnim, ZoomAnim};
use crate::views::reader_image::ImageReaderView;
use crate::views::reader_image_scroll::{
    DEFAULT_PAGE_RAW_H, DEFAULT_PAGE_RAW_W, SCROLL_PAD_Y, find_active_page,
};

#[derive(Debug, Clone, Copy)]
pub(super) struct PanDragState {
    button: MouseButton,
    start_pos: Point<Pixels>,
    start_offset: Point<Pixels>,
}

impl ImageReaderView {
    /// Increases zoom factor smoothly.
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.apply_zoom_factor(1.12, cx);
    }

    /// Decreases zoom factor smoothly.
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.apply_zoom_factor(1.0 / 1.12, cx);
    }

    /// Cycles between `FitPage`, `FitWidth`, and `100%`.
    pub fn cycle_zoom_mode(&mut self, cx: &mut Context<Self>) {
        self.zoom = match self.zoom {
            ZoomMode::FitPage => ZoomMode::FitWidth,
            ZoomMode::FitWidth => ZoomMode::Custom(1.0),
            _ => ZoomMode::FitPage,
        };
        if self.layout == PageLayout::ContinuousScroll {
            self.scroll_to_page_continuous(self.current_page);
        } else {
            self.reset_scroll();
        }
        cx.notify();
    }

    /// Resets zoom to `FitPage` with a smooth transition animation.
    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_visual = self
            .anims
            .zoom
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| self.zoom_scale());
        let current_offset = self.scroll_handle.offset();
        let from_xy = (f32::from(current_offset.x), f32::from(current_offset.y));

        self.zoom = ZoomMode::FitPage;
        if (current_visual - 1.0).abs() > 0.01 {
            self.anims.zoom = Some(ZoomAnim::new(current_visual, 1.0));
        }
        let target_y = if self.layout == PageLayout::ContinuousScroll {
            self.continuous_page_offset_y(self.current_page)
        } else {
            0.0
        };
        self.anims.scroll = Some(ScrollAnim::new_xy(from_xy, (0.0, target_y)));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    pub(super) fn on_pan_start(
        &mut self,
        ev: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_pdf = self.source.as_ref().is_some_and(|s| s.is_pdf());
        let allow_left_pan = !is_pdf || ev.modifiers.control || ev.modifiers.platform;
        let can_pan =
            ev.button == MouseButton::Middle || (ev.button == MouseButton::Left && allow_left_pan);
        if !can_pan {
            return;
        }
        self.anims.scroll = None;
        self.pan_drag = Some(PanDragState {
            button: ev.button,
            start_pos: ev.position,
            start_offset: self.scroll_handle.offset(),
        });
        cx.notify();
    }

    pub(super) fn on_pan_move(
        &mut self,
        ev: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.pan_drag else {
            return;
        };
        if ev.pressed_button != Some(drag.button) {
            self.pan_drag = None;
            cx.notify();
            return;
        }
        let dx = f32::from(ev.position.x - drag.start_pos.x);
        let dy = f32::from(ev.position.y - drag.start_pos.y);
        let max = self.scroll_handle.max_offset();
        let next_x =
            (f32::from(drag.start_offset.x) + dx).clamp(-f32::from(max.width).max(0.0), 0.0);
        let next_y =
            (f32::from(drag.start_offset.y) + dy).clamp(-f32::from(max.height).max(0.0), 0.0);
        self.scroll_handle
            .set_offset(Point::new(px(next_x), px(next_y)));
        cx.notify();
    }

    pub(super) fn on_pan_end(&mut self, ev: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.pan_drag.take() {
            let is_click = drag.button == MouseButton::Left
                && f32::from(ev.position.x - drag.start_pos.x).abs() <= 4.0
                && f32::from(ev.position.y - drag.start_pos.y).abs() <= 4.0;
            if is_click && (ev.modifiers.control || ev.modifiers.platform) {
                self.zoom_to_click(ev.position, cx);
                return;
            }
            if is_click
                && !self.is_pdf
                && self.layout != PageLayout::ContinuousScroll
                && self.quote_overlay.modal.is_none()
            {
                let vp_w = self.viewport_size.get().0;
                let rel_x = f32::from(ev.position.x) - self.viewport_origin.get().0;
                match page_turn_for_click(rel_x, vp_w, self.direction) {
                    Some(-1) => {
                        self.prev_page(cx);
                        return;
                    }
                    Some(1) => {
                        self.next_page(cx);
                        return;
                    }
                    _ => {}
                }
            }
            cx.notify();
        }
    }

    fn zoom_to_click(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if matches!(self.zoom, ZoomMode::Custom(s) if s > 1.2) {
            self.reset_zoom(cx);
            return;
        }
        let now = Instant::now();
        let old_visual = self
            .anims
            .zoom
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| self.zoom_scale());
        let target_scale = 2.2_f32;
        let target_zoom = ZoomMode::Custom(target_scale);
        let vp = self.viewport_size.get();
        let origin = self.viewport_origin.get();
        let click_x = (f32::from(pos.x) - origin.0).clamp(0.0, vp.0);
        let click_y = (f32::from(pos.y) - origin.1).clamp(0.0, vp.1);
        let offset = self.scroll_handle.offset();
        let from_xy = (f32::from(offset.x), f32::from(offset.y));

        let (next_x, next_y) = if self.layout == PageLayout::ContinuousScroll {
            self.continuous_zoom_target(vp, (click_x, click_y), from_xy, target_zoom)
        } else if self.layout == PageLayout::DoublePage {
            self.double_page_zoom_target(vp, (click_x, click_y), from_xy, target_zoom)
        } else {
            self.single_page_zoom_target(vp, (click_x, click_y), from_xy, target_zoom)
        };

        self.zoom = target_zoom;
        self.anims.zoom = Some(ZoomAnim::new(old_visual, target_scale));
        self.anims.scroll = Some(ScrollAnim::new_xy(from_xy, (next_x, next_y)));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    fn single_page_zoom_target(
        &self,
        vp: (f32, f32),
        click: (f32, f32),
        offset: (f32, f32),
        target_zoom: ZoomMode,
    ) -> (f32, f32) {
        let (raw_w, raw_h) = self
            .page_dimensions
            .get(&self.current_page)
            .copied()
            .unwrap_or((DEFAULT_PAGE_RAW_W, DEFAULT_PAGE_RAW_H));
        let (old_pw, old_ph) = compute_draw_size_for_dims(raw_w, raw_h, vp, self.zoom);
        let old_pad_x = ((vp.0 - old_pw) * 0.5).max(16.0);
        let old_pad_y = ((vp.1 - old_ph) * 0.5).max(16.0);
        let u = ((click.0 - offset.0 - old_pad_x) / old_pw.max(1.0)).clamp(0.0, 1.0);
        let v = ((click.1 - offset.1 - old_pad_y) / old_ph.max(1.0)).clamp(0.0, 1.0);

        let (new_pw, new_ph) = compute_draw_size_for_dims(raw_w, raw_h, vp, target_zoom);
        let new_pad_x = ((vp.0 - new_pw) * 0.5).max(16.0);
        let new_pad_y = ((vp.1 - new_ph) * 0.5).max(16.0);
        let max_w = (new_pw + new_pad_x + 16.0 - vp.0).max(0.0);
        let max_h = (new_ph + new_pad_y + 16.0 - vp.1).max(0.0);
        let next_x = -((new_pad_x + u * new_pw) - vp.0 * 0.5).clamp(0.0, max_w);
        let next_y = -((new_pad_y + v * new_ph) - vp.1 * 0.5).clamp(0.0, max_h);
        (next_x, next_y)
    }

    fn double_page_zoom_target(
        &self,
        vp: (f32, f32),
        click: (f32, f32),
        offset: (f32, f32),
        target_zoom: ZoomMode,
    ) -> (f32, f32) {
        let (left_idx, right_idx) =
            double_page_pair(self.current_page, self.total_pages, self.direction);
        let (raw_w1, raw_h1) = self
            .page_dimensions
            .get(&left_idx)
            .copied()
            .unwrap_or((DEFAULT_PAGE_RAW_W, DEFAULT_PAGE_RAW_H));
        let (old_pw1, old_ph1) = compute_draw_size_for_dims(raw_w1, raw_h1, vp, self.zoom);
        let (new_pw1, new_ph1) = compute_draw_size_for_dims(raw_w1, raw_h1, vp, target_zoom);

        let gap = 12.0;
        let (old_total_w, old_max_h, new_total_w, new_max_h) = if let Some(r_idx) = right_idx {
            let (raw_w2, raw_h2) = self
                .page_dimensions
                .get(&r_idx)
                .copied()
                .unwrap_or((DEFAULT_PAGE_RAW_W, DEFAULT_PAGE_RAW_H));
            let (old_pw2, old_ph2) = compute_draw_size_for_dims(raw_w2, raw_h2, vp, self.zoom);
            let (new_pw2, new_ph2) = compute_draw_size_for_dims(raw_w2, raw_h2, vp, target_zoom);
            (
                old_pw1 + gap + old_pw2,
                old_ph1.max(old_ph2),
                new_pw1 + gap + new_pw2,
                new_ph1.max(new_ph2),
            )
        } else {
            (old_pw1, old_ph1, new_pw1, new_ph1)
        };

        let old_pad_x = ((vp.0 - old_total_w) * 0.5).max(16.0);
        let old_pad_y = ((vp.1 - old_max_h) * 0.5).max(16.0);
        let u = ((click.0 - offset.0 - old_pad_x) / old_total_w.max(1.0)).clamp(0.0, 1.0);
        let v = ((click.1 - offset.1 - old_pad_y) / old_max_h.max(1.0)).clamp(0.0, 1.0);

        let new_pad_x = ((vp.0 - new_total_w) * 0.5).max(16.0);
        let new_pad_y = ((vp.1 - new_max_h) * 0.5).max(16.0);
        let max_w = (new_total_w + new_pad_x + 16.0 - vp.0).max(0.0);
        let max_h = (new_max_h + new_pad_y + 16.0 - vp.1).max(0.0);
        let next_x = -((new_pad_x + u * new_total_w) - vp.0 * 0.5).clamp(0.0, max_w);
        let next_y = -((new_pad_y + v * new_max_h) - vp.1 * 0.5).clamp(0.0, max_h);
        (next_x, next_y)
    }

    fn continuous_zoom_target(
        &mut self,
        vp: (f32, f32),
        click: (f32, f32),
        offset: (f32, f32),
        target_zoom: ZoomMode,
    ) -> (f32, f32) {
        let content_y = click.1 - offset.1;
        let (hit_idx, u, v) = {
            let old_slots = self.ensure_continuous_layout(vp, self.zoom);
            let hit_idx = find_active_page(old_slots, content_y);
            if let Some(slot) = old_slots.get(hit_idx) {
                let pad_x = ((vp.0 - slot.width) * 0.5).max(16.0);
                let u = ((click.0 - offset.0 - pad_x) / slot.width.max(1.0)).clamp(0.0, 1.0);
                let v = ((content_y - slot.y_top) / slot.height.max(1.0)).clamp(0.0, 1.0);
                (hit_idx, u, v)
            } else {
                (0, 0.5, 0.5)
            }
        };
        let new_slots = self.compute_continuous_layout(vp, target_zoom);
        let max_pw = new_slots.iter().map(|s| s.width).fold(0.0_f32, f32::max);
        let total_h = new_slots
            .last()
            .map(|s| s.y_top + s.height + SCROLL_PAD_Y)
            .unwrap_or(0.0);
        let max_w = (vp.0.max(max_pw + 32.0) - vp.0).max(0.0);
        let max_h = (total_h - vp.1).max(0.0);
        if let Some(slot) = new_slots.get(hit_idx) {
            let pad_x = ((vp.0 - slot.width) * 0.5).max(16.0);
            let next_x = -((pad_x + u * slot.width) - vp.0 * 0.5).clamp(0.0, max_w);
            let next_y = -((slot.y_top + v * slot.height) - vp.1 * 0.5).clamp(0.0, max_h);
            (next_x, next_y)
        } else {
            (0.0, 0.0)
        }
    }
}

fn page_turn_for_click(rel_x: f32, viewport_w: f32, direction: ReadingDirection) -> Option<isize> {
    if viewport_w <= 0.0 || rel_x < 0.0 || rel_x > viewport_w {
        return None;
    }
    let left_zone = rel_x < viewport_w / 3.0;
    let right_zone = rel_x > viewport_w * 2.0 / 3.0;
    match (direction, left_zone, right_zone) {
        (ReadingDirection::Rtl, true, false) => Some(1),
        (ReadingDirection::Rtl, false, true) => Some(-1),
        (_, true, false) => Some(-1),
        (_, false, true) => Some(1),
        _ => None,
    }
}

pub(super) fn page_step(layout: PageLayout) -> usize {
    if layout == PageLayout::DoublePage {
        2
    } else {
        1
    }
}

pub(super) fn double_page_pair(
    current_page: usize,
    total_pages: usize,
    direction: ReadingDirection,
) -> (usize, Option<usize>) {
    if current_page + 1 < total_pages {
        if direction == ReadingDirection::Rtl {
            (current_page + 1, Some(current_page))
        } else {
            (current_page, Some(current_page + 1))
        }
    } else {
        (current_page, None)
    }
}

pub(super) fn center_page_container(
    vp: (f32, f32),
    content_w: f32,
    content_h: f32,
    child: gpui::AnyElement,
) -> gpui::AnyElement {
    use gpui::{IntoElement, ParentElement, Styled, div, px};

    let pad_x = ((vp.0 - content_w) * 0.5).max(16.0);
    let pad_y = ((vp.1 - content_h) * 0.5).max(16.0);
    div()
        .w(px(content_w + pad_x + 16.0))
        .h(px(content_h + pad_y + 16.0))
        .flex_shrink_0()
        .pl(px(pad_x))
        .pt(px(pad_y))
        .pr_4()
        .pb_4()
        .child(child)
        .into_any_element()
}

impl ImageReaderView {
    pub(super) fn render_paged_body(
        &mut self,
        vp: (f32, f32),
        effective_zoom: ZoomMode,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use gpui::{IntoElement, ParentElement, Styled, div, px};

        if self.layout == PageLayout::DoublePage {
            let (left_idx, right_idx) =
                double_page_pair(self.current_page, self.total_pages, self.direction);
            let (left_el, (pw1, ph1)) = self.render_page_box(left_idx, effective_zoom, cx);
            if let Some(r_idx) = right_idx {
                let (right_el, (pw2, ph2)) = self.render_page_box(r_idx, effective_zoom, cx);
                if pw1 == 0.0 && pw2 == 0.0 {
                    return left_el;
                }
                let gap = 12.0;
                let row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(gap))
                    .child(left_el)
                    .child(right_el)
                    .into_any_element();
                return center_page_container(vp, pw1 + gap + pw2, ph1.max(ph2), row);
            }
            if pw1 == 0.0 {
                return left_el;
            }
            return center_page_container(vp, pw1, ph1, left_el);
        }

        let (page_el, (pw, ph)) = self.render_page_box(self.current_page, effective_zoom, cx);
        if pw == 0.0 {
            page_el
        } else {
            center_page_container(vp, pw, ph, page_el)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_zones_respect_ltr_and_rtl_directions() {
        assert_eq!(
            page_turn_for_click(100.0, 900.0, ReadingDirection::Ltr),
            Some(-1)
        );
        assert_eq!(
            page_turn_for_click(450.0, 900.0, ReadingDirection::Ltr),
            None
        );
        assert_eq!(
            page_turn_for_click(800.0, 900.0, ReadingDirection::Ltr),
            Some(1)
        );

        assert_eq!(
            page_turn_for_click(100.0, 900.0, ReadingDirection::Rtl),
            Some(1)
        );
        assert_eq!(
            page_turn_for_click(450.0, 900.0, ReadingDirection::Rtl),
            None
        );
        assert_eq!(
            page_turn_for_click(800.0, 900.0, ReadingDirection::Rtl),
            Some(-1)
        );

        assert_eq!(
            page_turn_for_click(-10.0, 900.0, ReadingDirection::Ltr),
            None
        );
        assert_eq!(page_turn_for_click(100.0, 0.0, ReadingDirection::Ltr), None);
    }

    #[test]
    fn page_step_matches_layout() {
        assert_eq!(page_step(PageLayout::SinglePage), 1);
        assert_eq!(page_step(PageLayout::ContinuousScroll), 1);
        assert_eq!(page_step(PageLayout::DoublePage), 2);
    }

    #[test]
    fn double_page_pair_ltr_and_rtl() {
        assert_eq!(double_page_pair(0, 5, ReadingDirection::Ltr), (0, Some(1)));
        assert_eq!(double_page_pair(0, 5, ReadingDirection::Rtl), (1, Some(0)));
        assert_eq!(double_page_pair(4, 5, ReadingDirection::Ltr), (4, None));
    }
}
