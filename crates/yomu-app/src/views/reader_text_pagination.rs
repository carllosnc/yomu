//! Viewport-aware pagination for [`TextReaderView`](super::reader_text::TextReaderView).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::RenderImage;
use yomu_core::TextBlock;

/// Splits `blocks` into page index ranges that fit within `(content_w, content_h)`.
pub(super) fn paginate_blocks(
    blocks: &[TextBlock],
    images: &HashMap<String, Arc<RenderImage>>,
    font_size: f32,
    line_height: f32,
    content_w: f32,
    content_h: f32,
) -> Vec<Range<usize>> {
    if blocks.is_empty() {
        return Vec::new();
    }

    let safe_w = content_w.max(200.0);
    let safe_h = content_h.max(160.0);
    let mut pages = Vec::new();
    let mut start = 0usize;
    let mut used_h = 0.0f32;

    for (idx, block) in blocks.iter().enumerate() {
        let block_h = estimate_block_height(block, images, font_size, line_height, safe_w, safe_h);
        if idx > start && used_h + block_h > safe_h {
            pages.push(start..idx);
            start = idx;
            used_h = block_h;
        } else {
            used_h += block_h;
        }
    }

    pages.push(start..blocks.len());
    pages
}

fn estimate_block_height(
    block: &TextBlock,
    images: &HashMap<String, Arc<RenderImage>>,
    font_size: f32,
    line_height: f32,
    content_w: f32,
    content_h: f32,
) -> f32 {
    match block {
        TextBlock::Heading { level, text } => {
            let (size, mt, mb, lh) = match level {
                1 => (font_size * 1.65, 8.0, 20.0, 1.25),
                2 => (font_size * 1.35, 24.0, 12.0, 1.3),
                _ => (font_size * 1.15, 20.0, 8.0, 1.35),
            };
            let lines = estimate_wrapped_lines(text, size, content_w);
            mt + mb + (lines as f32) * (size * lh)
        }
        TextBlock::Paragraph(text) | TextBlock::RichParagraph { text, .. } => {
            let lines = estimate_wrapped_lines(text, font_size, content_w);
            16.0 + (lines as f32) * (font_size * line_height)
        }
        TextBlock::Quote(text) => {
            let quote_w = (content_w - 38.0).max(120.0);
            let lines = estimate_wrapped_lines(text, font_size * 0.96, quote_w);
            32.0 + 24.0 + (lines as f32) * (font_size * line_height)
        }
        TextBlock::ListItem { text, .. } => {
            let item_w = (content_w - 50.0).max(120.0);
            let lines = estimate_wrapped_lines(text, font_size, item_w);
            8.0 + (lines as f32) * (font_size * line_height)
        }
        TextBlock::Separator => 41.0,
        TextBlock::ImageRef { href, .. } => {
            let max_img_h = (content_h - 40.0).max(120.0);
            if let Some(img) = images.get(href) {
                let sz = img.size(0);
                let raw_w = (sz.width.0 as f32).max(1.0);
                let raw_h = (sz.height.0 as f32).max(1.0);
                let scale = (content_w / raw_w).min(max_img_h / raw_h).min(1.0);
                40.0 + raw_h * scale
            } else {
                56.0
            }
        }
    }
}

fn estimate_wrapped_lines(text: &str, font_size: f32, max_width: f32) -> usize {
    let avg_char_w = (font_size * 0.54).max(1.0);
    let chars_per_line = (max_width / avg_char_w).floor().max(1.0) as usize;
    let mut lines = 1usize;
    let mut col = 0usize;

    for word in text.split_whitespace() {
        let wlen = word.chars().count();
        if col == 0 {
            if wlen > chars_per_line {
                lines += (wlen - 1) / chars_per_line;
                col = ((wlen - 1) % chars_per_line) + 1;
            } else {
                col = wlen;
            }
        } else if col + 1 + wlen <= chars_per_line {
            col += 1 + wlen;
        } else {
            lines += 1;
            if wlen > chars_per_line {
                lines += (wlen - 1) / chars_per_line;
                col = ((wlen - 1) % chars_per_line) + 1;
            } else {
                col = wlen;
            }
        }
    }

    lines
}

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    ScrollWheelEvent, Styled, Window, div, px,
};

use crate::theme::{self, ReaderColors};
use crate::views::reader_text::TextReaderView;
use crate::views::reader_text_selection::BlockRenderOpts;

impl TextReaderView {
    pub(super) fn render_paginated_page(
        &mut self,
        window: &mut Window,
        colors: &ReaderColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vp = window.viewport_size();
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);
        let toc_w = if self.show_toc { 260.0 } else { 0.0 };
        let content_w = (vp_w - toc_w - 48.0 - 96.0).clamp(240.0, 664.0);
        let content_h = (vp_h - 184.0).max(160.0);

        let pages = self
            .chapter
            .as_ref()
            .map(|ch| {
                paginate_blocks(
                    &ch.blocks,
                    &self.chapter_images,
                    self.font_size,
                    self.line_height,
                    content_w,
                    content_h,
                )
            })
            .unwrap_or_default();

        self.page_count = pages.len().max(1);
        if let Some(frag) = self.pending_anchor.take()
            && let Some(ch) = &self.chapter
            && let Some(&block_idx) = ch.anchors.get(&frag)
        {
            if let Some(target_page) = page_for_block(&pages, block_idx) {
                self.page_index = target_page;
            }
        } else if let Some(block_idx) = self.pending_block.take() {
            if let Some(target_page) = page_for_block(&pages, block_idx) {
                self.page_index = target_page;
            }
        } else if self.pending_last_page {
            self.page_index = self.page_count - 1;
            self.pending_last_page = false;
        } else {
            self.page_index = self.page_index.min(self.page_count - 1);
        }
        let max_img_size = (content_w, (content_h - 40.0).max(120.0));

        self.selection.begin_frame_layout();
        let blocks: Vec<_> = if let Some(ch) = &self.chapter {
            let range = pages
                .get(self.page_index)
                .cloned()
                .unwrap_or(0..ch.blocks.len());
            self.current_page_first_block = range.start;
            let opts = BlockRenderOpts {
                font_size: self.font_size,
                line_height: self.line_height,
                images: &self.chapter_images,
                max_img_size,
                colors,
            };
            ch.blocks[range.clone()]
                .iter()
                .enumerate()
                .map(|(offset, block)| {
                    self.selection
                        .render_block(range.start + offset, block, &opts)
                })
                .collect()
        } else {
            Vec::new()
        };
        if self.chapter.is_some() {
            self.emit_progress(cx);
        }

        let eyebrow = self.render_page_eyebrow(self.page_count, colors);

        div()
            .size_full()
            .overflow_hidden()
            .bg(theme::bg_base())
            .px_6()
            .py_4()
            .flex()
            .justify_center()
            .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
                if this.quote_overlay.modal.is_some()
                    || this.quote_overlay.context_menu_pos.is_some()
                {
                    return;
                }
                let dy = f32::from(ev.delta.pixel_delta(px(36.0)).y);
                if dy < -12.0 {
                    this.next_page(cx);
                } else if dy > 12.0 {
                    this.prev_page(cx);
                }
            }))
            .child(div().flex_1().h_full().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.quote_overlay.modal.is_none() {
                        this.prev_page(cx);
                    }
                }),
            ))
            .child(
                div()
                    .id("text-page")
                    .w_full()
                    .max_w(px(760.0))
                    .h_full()
                    .overflow_hidden()
                    .bg(colors.page_bg)
                    .border_1()
                    .border_color(colors.page_border)
                    .rounded(px(12.0))
                    .px(px(48.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                            this.quote_overlay.context_menu_pos = None;
                            if this.selection.handle_mouse_down(ev.position) {
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                            if this.quote_overlay.modal.is_none()
                                && this
                                    .selection
                                    .selected_text()
                                    .is_some_and(|t| !t.trim().is_empty())
                            {
                                this.quote_overlay.context_menu_pos = Some(ev.position);
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let left_pressed = ev.pressed_button == Some(MouseButton::Left);
                        if this.selection.handle_mouse_move(ev.position, left_pressed) {
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                            if this.selection.handle_mouse_up(ev.position) {
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                            if this.selection.handle_mouse_up(ev.position) {
                                cx.notify();
                            }
                        }),
                    )
                    .children(eyebrow)
                    .child(
                        div()
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .children(blocks),
                    ),
            )
            .child(div().flex_1().h_full().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.quote_overlay.modal.is_none() {
                        this.next_page(cx);
                    }
                }),
            ))
            .into_any_element()
    }
}

fn page_for_block(pages: &[Range<usize>], block_idx: usize) -> Option<usize> {
    pages
        .iter()
        .position(|r| r.contains(&block_idx))
        .or_else(|| pages.iter().rposition(|r| r.start <= block_idx))
}
