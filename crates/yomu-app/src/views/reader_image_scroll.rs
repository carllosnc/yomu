//! Continuous vertical scroll layout and virtualization for [`ImageReaderView`].

use std::time::{Duration, Instant};

use gpui::{
    Context, IntoElement, ParentElement, Point, ScrollWheelEvent, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use yomu_core::ZoomMode;

use crate::theme;
use crate::views::page_source::{compute_draw_size_for_dims, loading_page_placeholder};
use crate::views::reader_anims::{ANIM_TICK_MS, ScrollAnim, ZoomAnim};
use crate::views::reader_image::ImageReaderView;

const PAGE_GAP_PX: f32 = 12.0;
pub(super) const SCROLL_PAD_Y: f32 = 16.0;
pub(super) const DEFAULT_PAGE_RAW_W: f32 = 800.0;
pub(super) const DEFAULT_PAGE_RAW_H: f32 = 1130.0;
const VISIBLE_BUFFER_PX: f32 = 400.0;

#[derive(Debug, Clone, Copy)]
pub(super) struct PageSlot {
    pub(super) y_top: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

pub(super) struct CachedSlots {
    total_pages: usize,
    vp: (f32, f32),
    zoom: ZoomMode,
    dims_version: u64,
    slots: Vec<PageSlot>,
}

impl ImageReaderView {
    /// Smoothly scrolls the page viewport vertically by `dy` logical pixels.
    pub fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_y = self
            .anims
            .scroll
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| f32::from(self.scroll_handle.offset().y));
        let base_y = self.anims.scroll.map(|a| a.to_y).unwrap_or(current_y);
        let max_y = f32::from(self.scroll_handle.max_offset().height).max(0.0);
        let next_y = (base_y + dy).clamp(-max_y, 0.0);
        if (next_y - current_y).abs() < 0.5 {
            return;
        }
        self.anims.scroll = Some(ScrollAnim::new(current_y, next_y));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    pub(super) fn zoom_scale(&self) -> f32 {
        match self.zoom {
            ZoomMode::Custom(s) => s,
            _ => 1.0,
        }
    }

    pub(super) fn apply_zoom_factor(&mut self, factor: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_visual = self
            .anims
            .zoom
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| self.zoom_scale());
        let old = self.zoom_scale();
        let next = (old * factor).clamp(0.25, 4.0);
        let ratio = next / old;
        self.anims.scroll = None;
        let offset = self.scroll_handle.offset();
        self.scroll_handle.set_offset(Point::new(
            px(f32::from(offset.x) * ratio),
            px(f32::from(offset.y) * ratio),
        ));
        self.zoom = ZoomMode::Custom(next);
        self.anims.zoom = Some(ZoomAnim::new(current_visual, next));
        self.ensure_anim_loop(cx);
        cx.notify();
    }

    pub(super) fn ensure_anim_loop(&mut self, cx: &mut Context<Self>) {
        if self.anims.task.is_some() {
            return;
        }
        let executor = cx.background_executor().clone();
        self.anims.task = Some(cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(ANIM_TICK_MS)).await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        cx.notify();
                        view.anims.is_active()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    let _ = this.update(cx, |view, _| {
                        view.anims.task = None;
                    });
                    break;
                }
            }
        }));
    }

    pub(super) fn on_wheel(
        &mut self,
        ev: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.modifiers.control || ev.modifiers.platform {
            let delta = ev.delta.pixel_delta(px(24.0));
            let dy = f32::from(delta.y);
            if dy > 0.0 {
                self.apply_zoom_factor(1.08, cx);
            } else if dy < 0.0 {
                self.apply_zoom_factor(1.0 / 1.08, cx);
            }
        } else if ev.modifiers.shift {
            self.anims.scroll = None;
            let delta = ev.delta.pixel_delta(px(32.0));
            let dx = if delta.x != px(0.0) {
                f32::from(delta.x)
            } else {
                f32::from(delta.y)
            };
            let max_w = f32::from(self.scroll_handle.max_offset().width).max(0.0);
            let offset = self.scroll_handle.offset();
            let next_x = (f32::from(offset.x) + dx).clamp(-max_w, 0.0);
            self.scroll_handle
                .set_offset(Point::new(px(next_x), offset.y));
            cx.notify();
        } else {
            self.anims.scroll = None;
        }
    }

    pub(super) fn compute_continuous_layout(
        &self,
        vp: (f32, f32),
        effective_zoom: ZoomMode,
    ) -> Vec<PageSlot> {
        let fallback_dims = self
            .page_dimensions
            .values()
            .next()
            .copied()
            .unwrap_or((DEFAULT_PAGE_RAW_W, DEFAULT_PAGE_RAW_H));

        let mut slots = Vec::with_capacity(self.total_pages);
        let mut y = SCROLL_PAD_Y;

        for idx in 0..self.total_pages {
            let (raw_w, raw_h) = self
                .page_dimensions
                .get(&idx)
                .copied()
                .unwrap_or(fallback_dims);
            let (width, height) = compute_draw_size_for_dims(raw_w, raw_h, vp, effective_zoom);
            slots.push(PageSlot {
                y_top: y,
                width,
                height,
            });
            y += height + PAGE_GAP_PX;
        }

        slots
    }

    pub(super) fn ensure_continuous_layout(
        &mut self,
        vp: (f32, f32),
        effective_zoom: ZoomMode,
    ) -> &[PageSlot] {
        let valid = self.cached_slots.as_ref().is_some_and(|c| {
            c.total_pages == self.total_pages
                && c.vp == vp
                && c.zoom == effective_zoom
                && c.dims_version == self.dims_version
        });
        if !valid {
            let slots = self.compute_continuous_layout(vp, effective_zoom);
            let entry = self.cached_slots.insert(CachedSlots {
                total_pages: self.total_pages,
                vp,
                zoom: effective_zoom,
                dims_version: self.dims_version,
                slots,
            });
            return &entry.slots;
        }
        match self.cached_slots.as_ref() {
            Some(c) => &c.slots,
            None => &[],
        }
    }

    pub(super) fn continuous_page_offset_y(&mut self, target: usize) -> f32 {
        if self.total_pages == 0 {
            return 0.0;
        }
        let target = target.min(self.total_pages - 1);
        let vp = self.viewport_size.get();
        let zoom = self.zoom;
        self.ensure_continuous_layout(vp, zoom)
            .get(target)
            .map(|slot| -(slot.y_top - SCROLL_PAD_Y).max(0.0))
            .unwrap_or(0.0)
    }

    pub(super) fn scroll_to_page_continuous(&mut self, target: usize) {
        if self.total_pages == 0 {
            return;
        }
        let offset_y = self.continuous_page_offset_y(target);
        self.anims.scroll = None;
        let current_x = self.scroll_handle.offset().x;
        self.scroll_handle
            .set_offset(Point::new(current_x, px(offset_y)));
    }

    pub(super) fn render_continuous_body(
        &mut self,
        vp: (f32, f32),
        effective_zoom: ZoomMode,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if self.total_pages == 0 {
            return loading_page_placeholder(0);
        }

        let scroll_top = (-f32::from(self.scroll_handle.offset().y)).max(0.0);
        let vis_start = (scroll_top - VISIBLE_BUFFER_PX).max(0.0);
        let vis_end = scroll_top + vp.1 + VISIBLE_BUFFER_PX;

        let (active_page, first_vis, last_vis, max_pw, top_spacer_h, bottom_spacer_h, vis_slots) = {
            let slots = self.ensure_continuous_layout(vp, effective_zoom);
            let active_page = find_active_page(slots, scroll_top + vp.1 * 0.35);
            let (first_vis, last_vis) = find_visible_range(slots, vis_start, vis_end);
            let max_pw = slots.iter().map(|s| s.width).fold(0.0_f32, f32::max);
            let total_inner_h = slots
                .last()
                .map(|s| (s.y_top + s.height) - SCROLL_PAD_Y)
                .unwrap_or(0.0);
            let top_spacer_h = (slots[first_vis].y_top - SCROLL_PAD_Y).max(0.0);
            let last_vis_bottom = (slots[last_vis].y_top + slots[last_vis].height) - SCROLL_PAD_Y;
            let bottom_spacer_h = (total_inner_h - last_vis_bottom).max(0.0);
            let vis_slots = slots[first_vis..=last_vis].to_vec();
            (
                active_page,
                first_vis,
                last_vis,
                max_pw,
                top_spacer_h,
                bottom_spacer_h,
                vis_slots,
            )
        };

        if active_page != self.current_page {
            self.current_page = active_page;
            if self.show_pages_sidebar {
                self.center_sidebar_on_current(true, cx);
            }
            self.prefetch_around_current(cx);
            self.emit_progress(cx);
        }

        for idx in first_vis..=last_vis {
            self.request_page(idx, cx);
        }

        let container_w = vp.0.max(max_pw + 32.0);

        let mut col = div()
            .w(px(container_w))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .pt(px(SCROLL_PAD_Y))
            .pb(px(SCROLL_PAD_Y));

        if top_spacer_h > 0.0 {
            col = col.child(div().h(px(top_spacer_h)));
        }

        for (offset, &slot) in vis_slots.iter().enumerate() {
            let idx = first_vis + offset;
            let page_el = if self.pages_cache.contains_key(&idx) {
                let (el, _) = self.render_page_box(idx, effective_zoom, cx);
                el
            } else {
                div()
                    .w(px(slot.width))
                    .h(px(slot.height))
                    .bg(theme::surface_low())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(format!("Page {}", idx + 1))
                    .into_any_element()
            };

            let pad_x = ((vp.0 - slot.width) * 0.5).max(16.0);
            col = col.child(
                div()
                    .pl(px(pad_x))
                    .pr_4()
                    .when(idx < last_vis, |d| d.mb(px(PAGE_GAP_PX)))
                    .child(page_el),
            );
        }

        if bottom_spacer_h > 0.0 {
            col = col.child(div().h(px(bottom_spacer_h)));
        }

        col.into_any_element()
    }
}

pub(super) fn find_active_page(slots: &[PageSlot], probe_y: f32) -> usize {
    for (idx, slot) in slots.iter().enumerate() {
        if slot.y_top + slot.height > probe_y {
            return idx;
        }
    }
    slots.len().saturating_sub(1)
}

fn find_visible_range(slots: &[PageSlot], vis_start: f32, vis_end: f32) -> (usize, usize) {
    let first = slots
        .iter()
        .position(|s| s.y_top + s.height >= vis_start)
        .unwrap_or(0);
    let last = slots
        .iter()
        .rposition(|s| s.y_top <= vis_end)
        .unwrap_or(slots.len().saturating_sub(1))
        .max(first);
    (first, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_slots() -> Vec<PageSlot> {
        vec![
            PageSlot {
                y_top: 16.0,
                width: 400.0,
                height: 100.0,
            },
            PageSlot {
                y_top: 128.0,
                width: 400.0,
                height: 100.0,
            },
            PageSlot {
                y_top: 240.0,
                width: 400.0,
                height: 100.0,
            },
        ]
    }

    #[test]
    fn active_page_tracks_scroll_probe() {
        let slots = sample_slots();
        assert_eq!(find_active_page(&slots, 20.0), 0);
        assert_eq!(find_active_page(&slots, 150.0), 1);
        assert_eq!(find_active_page(&slots, 500.0), 2);
    }

    #[test]
    fn visible_range_finds_overlapping_pages() {
        let slots = sample_slots();
        assert_eq!(find_visible_range(&slots, 0.0, 120.0), (0, 0));
        assert_eq!(find_visible_range(&slots, 100.0, 250.0), (0, 2));
        assert_eq!(find_visible_range(&slots, 230.0, 400.0), (2, 2));
    }
}
