//! Panel-by-panel guided navigation helpers for [`ImageReaderView`].

use std::time::Instant;

use gpui::Context;
use yomu_core::ZoomMode;

use crate::views::page_source::{SlideAnim, compute_panel_camera};
use crate::views::reader_image::ImageReaderView;

impl ImageReaderView {
    /// Advances forward one panel (in panel mode) or one page.
    pub fn next_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        if self.panel_mode {
            let count = self
                .panels_cache
                .get(&self.current_page)
                .map_or(0, Vec::len);
            if self.panel_index + 1 < count {
                self.panel_index += 1;
                self.focus_current_panel(cx);
                return;
            }
        }
        let next = (self.current_page + 1).min(self.total_pages - 1);
        if next != self.current_page {
            self.current_page = next;
            self.panel_index = 0;
            self.pdf_selection.clear();
            self.reset_scroll();
            self.anims.slide = Some(SlideAnim::new(1.0));
            self.ensure_anim_loop(cx);
            self.prefetch_around_current(cx);
            if self.panel_mode {
                self.focus_current_panel(cx);
            }
            self.emit_progress(cx);
            cx.notify();
        }
    }

    /// Moves backward one panel (in panel mode) or one page.
    pub fn prev_page(&mut self, cx: &mut Context<Self>) {
        if self.total_pages == 0 {
            return;
        }
        if self.panel_mode && self.panel_index > 0 {
            let count = self
                .panels_cache
                .get(&self.current_page)
                .map_or(0, Vec::len);
            if count > 0 {
                self.panel_index = (self.panel_index - 1).min(count - 1);
                self.focus_current_panel(cx);
                return;
            }
        }
        let prev = self.current_page.saturating_sub(1);
        if prev != self.current_page {
            self.current_page = prev;
            self.panel_index = self
                .panels_cache
                .get(&prev)
                .map_or(usize::MAX, |p| p.len().saturating_sub(1));
            self.pdf_selection.clear();
            self.reset_scroll();
            self.anims.slide = Some(SlideAnim::new(-1.0));
            self.ensure_anim_loop(cx);
            self.prefetch_around_current(cx);
            if self.panel_mode {
                self.focus_current_panel(cx);
            }
            self.emit_progress(cx);
            cx.notify();
        }
    }
    /// Page layout is fixed to single-page for now.
    pub fn toggle_layout(&mut self, _cx: &mut Context<Self>) {}

    /// Toggles panel-by-panel zoom navigation mode.
    pub fn toggle_panel_mode(&mut self, cx: &mut Context<Self>) {
        self.panel_mode = !self.panel_mode;
        if self.panel_mode {
            self.panel_index = 0;
            self.focus_current_panel(cx);
        } else {
            let now = Instant::now();
            let cur_z = self.anims.current_zoom(self.zoom_scale(), now);
            let cur_pos = self.anims.current_scroll(&self.scroll_handle, now);
            self.zoom = ZoomMode::FitPage;
            self.anims.animate_camera(cur_z, 1.0, cur_pos, (0.0, 0.0));
            self.ensure_anim_loop(cx);
            cx.notify();
        }
    }

    pub(super) fn focus_current_panel(&mut self, cx: &mut Context<Self>) {
        let Some(render_img) = self.pages_cache.get(&self.current_page) else {
            return;
        };
        let Some(panels) = self.panels_cache.get(&self.current_page) else {
            return;
        };
        if panels.is_empty() {
            return;
        }
        self.panel_index = self.panel_index.min(panels.len() - 1);
        let panel = panels[self.panel_index];
        let (target_scale, target_x, target_y) =
            compute_panel_camera(render_img, self.viewport_size.get(), panel);

        let now = Instant::now();
        let cur_z = self.anims.current_zoom(self.zoom_scale(), now);
        let cur_pos = self.anims.current_scroll(&self.scroll_handle, now);
        self.zoom = ZoomMode::Custom(target_scale);
        self.anims
            .animate_camera(cur_z, target_scale, cur_pos, (target_x, target_y));
        self.ensure_anim_loop(cx);
        cx.notify();
    }
}
