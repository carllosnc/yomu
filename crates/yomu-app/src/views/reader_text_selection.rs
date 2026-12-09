//! Interactive text selection state and selectable block rendering for [`TextReaderView`](super::reader_text::TextReaderView).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FontWeight, GlobalElementId, HighlightStyle,
    InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Point, RenderImage,
    SharedString, Styled, StyledText, TextLayout, Window, div, px, rgba,
};
use yomu_core::TextBlock;

use crate::theme::{self, ReaderColors};
use crate::views::reader_text_images::render_image_block;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct TextPosition {
    block_index: usize,
    byte_offset: usize,
}

#[derive(Clone)]
struct MeasuredBlock {
    layout: TextLayout,
    bounds: Bounds<Pixels>,
}

/// Rendering options for [`TextSelectionState::render_block`].
pub(super) struct BlockRenderOpts<'a> {
    pub font_size: f32,
    pub line_height: f32,
    pub images: &'a HashMap<String, Arc<RenderImage>>,
    pub max_img_size: (f32, f32),
    pub colors: &'a ReaderColors,
}

/// Tracks character-level text selection across blocks in a chapter.
#[derive(Default)]
pub(super) struct TextSelectionState {
    block_texts: Vec<Option<String>>,
    anchor: Option<TextPosition>,
    focus: Option<TextPosition>,
    dragging: bool,
    layouts: Rc<RefCell<BTreeMap<usize, MeasuredBlock>>>,
}

impl TextSelectionState {
    pub(super) fn set_blocks(&mut self, blocks: &[TextBlock]) {
        self.clear();
        self.layouts.borrow_mut().clear();
        self.block_texts = blocks
            .iter()
            .map(|block| match block {
                TextBlock::Heading { text, .. }
                | TextBlock::Paragraph(text)
                | TextBlock::Quote(text) => Some(text.clone()),
                TextBlock::ImageRef { .. } => None,
            })
            .collect();
    }

    #[cfg(test)]
    pub(super) fn set_plain_blocks(&mut self, texts: Vec<String>) {
        self.clear();
        self.layouts.borrow_mut().clear();
        self.block_texts = texts.into_iter().map(Some).collect();
    }

    pub(super) fn begin_frame_layout(&self) {
        self.layouts.borrow_mut().clear();
    }

    fn resolve_pos(&self, block_index: usize, byte_offset: usize) -> Option<TextPosition> {
        let text = self
            .block_texts
            .get(block_index)
            .and_then(Option::as_deref)?;
        Some(TextPosition {
            block_index,
            byte_offset: clamp_char_boundary(text, byte_offset),
        })
    }

    pub(super) fn begin_drag(&mut self, block_index: usize, byte_offset: usize) {
        let Some(pos) = self.resolve_pos(block_index, byte_offset) else {
            self.clear();
            return;
        };
        self.anchor = Some(pos);
        self.focus = Some(pos);
        self.dragging = true;
    }

    pub(super) fn update_drag(&mut self, block_index: usize, byte_offset: usize) -> bool {
        if !self.dragging {
            return false;
        }
        let Some(pos) = self.resolve_pos(block_index, byte_offset) else {
            return false;
        };
        if self.focus == Some(pos) {
            return false;
        }
        self.focus = Some(pos);
        true
    }

    pub(super) fn end_drag(&mut self) {
        self.dragging = false;
        if self.anchor == self.focus {
            self.anchor = None;
            self.focus = None;
        }
    }

    pub(super) fn clear(&mut self) {
        self.anchor = None;
        self.focus = None;
        self.dragging = false;
    }

    pub(super) fn block_highlight_range(&self, idx: usize) -> Option<Range<usize>> {
        let (start, end) = self.ordered_range()?;
        let text = self.block_texts.get(idx)?.as_deref()?;
        if idx < start.block_index || idx > end.block_index {
            return None;
        }
        let lo = if idx == start.block_index {
            clamp_char_boundary(text, start.byte_offset)
        } else {
            0
        };
        let hi = if idx == end.block_index {
            clamp_char_boundary(text, end.byte_offset)
        } else {
            text.len()
        };
        (lo < hi).then_some(lo..hi)
    }

    #[cfg(test)]
    pub(super) fn is_block_selected(&self, idx: usize) -> bool {
        self.block_highlight_range(idx).is_some()
    }

    pub(super) fn selected_text(&self) -> Option<String> {
        let (start, end) = self.ordered_range()?;
        let last_idx = self.block_texts.len().checked_sub(1)?;
        let end_idx = end.block_index.min(last_idx);
        let parts: Vec<&str> = (start.block_index..=end_idx)
            .filter_map(|idx| {
                let range = self.block_highlight_range(idx)?;
                self.block_texts.get(idx)?.as_deref()?.get(range)
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    pub(super) fn handle_mouse_down(&mut self, pos: Point<Pixels>) -> bool {
        let had_selection = self.selected_text().is_some();
        if let Some((idx, offset)) = self.hit_test_exact(pos) {
            self.begin_drag(idx, offset);
            had_selection
        } else {
            self.clear();
            had_selection
        }
    }

    pub(super) fn handle_mouse_move(&mut self, pos: Point<Pixels>, left_pressed: bool) -> bool {
        if !self.dragging {
            return false;
        }
        if !left_pressed {
            self.end_drag();
            return false;
        }
        self.hit_test_clamped(pos)
            .is_some_and(|(idx, offset)| self.update_drag(idx, offset))
    }

    pub(super) fn handle_mouse_up(&mut self, pos: Point<Pixels>) -> bool {
        if !self.dragging {
            return false;
        }
        let changed = self
            .hit_test_clamped(pos)
            .is_some_and(|(idx, offset)| self.update_drag(idx, offset));
        let had_selection = self.selected_text().is_some();
        self.end_drag();
        changed || (had_selection && self.selected_text().is_none())
    }

    pub(super) fn render_block(
        &self,
        idx: usize,
        block: &TextBlock,
        opts: &BlockRenderOpts<'_>,
    ) -> AnyElement {
        let font_size = opts.font_size;
        let line_height = opts.line_height;
        let colors = opts.colors;
        match block {
            TextBlock::Heading { level, text } => {
                let (size, weight, mt, mb, lh) = match level {
                    1 => (font_size * 1.65, FontWeight::BOLD, 8.0, 20.0, 1.25),
                    2 => (font_size * 1.35, FontWeight::SEMIBOLD, 24.0, 12.0, 1.3),
                    _ => (font_size * 1.15, FontWeight::SEMIBOLD, 20.0, 8.0, 1.35),
                };
                div()
                    .text_size(px(size))
                    .line_height(px(size * lh))
                    .font_weight(weight)
                    .text_color(colors.text)
                    .mt(px(mt))
                    .mb(px(mb))
                    .child(self.selectable_text_element(idx, text))
                    .into_any_element()
            }
            TextBlock::Paragraph(text) => div()
                .text_size(px(font_size))
                .line_height(px(font_size * line_height))
                .text_color(colors.text)
                .mb_4()
                .child(self.selectable_text_element(idx, text))
                .into_any_element(),
            TextBlock::Quote(text) => div()
                .my_4()
                .pl_5()
                .pr_4()
                .py_3()
                .border_l_2()
                .border_color(colors.quote_border)
                .bg(colors.surface)
                .rounded_r(theme::radius_md())
                .text_size(px(font_size * 0.96))
                .line_height(px(font_size * line_height))
                .text_color(colors.muted)
                .child(self.selectable_text_element(idx, text))
                .into_any_element(),
            TextBlock::ImageRef { alt, href } => render_image_block(
                href,
                alt,
                opts.images,
                opts.max_img_size.0,
                opts.max_img_size.1,
                colors,
            ),
        }
    }

    fn selectable_text_element(&self, block_idx: usize, text: &str) -> SelectableTextElement {
        let mut styled = StyledText::new(SharedString::from(text.to_string()));
        if let Some(range) = self.block_highlight_range(block_idx) {
            styled = styled.with_highlights([(
                range,
                HighlightStyle {
                    background_color: Some(rgba(0x3b82f648).into()),
                    ..Default::default()
                },
            )]);
        }
        SelectableTextElement {
            styled,
            block_idx,
            layouts: self.layouts.clone(),
        }
    }

    fn ordered_range(&self) -> Option<(TextPosition, TextPosition)> {
        let a = self.anchor?;
        let b = self.focus?;
        if a == b {
            return None;
        }
        if a <= b { Some((a, b)) } else { Some((b, a)) }
    }

    fn block_len(&self, idx: usize) -> usize {
        self.block_texts
            .get(idx)
            .and_then(Option::as_deref)
            .map(str::len)
            .unwrap_or(0)
    }

    fn hit_test_exact(&self, pos: Point<Pixels>) -> Option<(usize, usize)> {
        let layouts = self.layouts.borrow();
        layouts.iter().find_map(|(&idx, m)| {
            m.bounds.contains(&pos).then(|| {
                let offset = m.layout.index_for_position(pos).unwrap_or_else(|i| i);
                (idx, offset)
            })
        })
    }

    fn hit_test_clamped(&self, pos: Point<Pixels>) -> Option<(usize, usize)> {
        let layouts = self.layouts.borrow();
        let (&first_idx, first) = layouts.iter().next()?;
        if pos.y < first.bounds.top() {
            return Some((first_idx, 0));
        }

        let mut prev: Option<(usize, &MeasuredBlock)> = None;
        for (&idx, m) in layouts.iter() {
            if pos.y >= m.bounds.top() && pos.y <= m.bounds.bottom() {
                let offset = m.layout.index_for_position(pos).unwrap_or_else(|i| i);
                return Some((idx, offset));
            }
            if pos.y < m.bounds.top()
                && let Some((prev_idx, prev_m)) = prev
            {
                return if pos.y - prev_m.bounds.bottom() <= m.bounds.top() - pos.y {
                    Some((prev_idx, self.block_len(prev_idx)))
                } else {
                    Some((idx, 0))
                };
            }
            prev = Some((idx, m));
        }

        let (last_idx, _) = prev?;
        Some((last_idx, self.block_len(last_idx)))
    }
}

struct SelectableTextElement {
    styled: StyledText,
    block_idx: usize,
    layouts: Rc<RefCell<BTreeMap<usize, MeasuredBlock>>>,
}

impl Element for SelectableTextElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.styled.request_layout(None, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.styled
            .prepaint(None, inspector_id, bounds, state, window, cx);
        self.layouts.borrow_mut().insert(
            self.block_idx,
            MeasuredBlock {
                layout: self.styled.layout().clone(),
                bounds,
            },
        );
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.styled
            .paint(None, inspector_id, bounds, state, prepaint, window, cx);
    }
}

impl IntoElement for SelectableTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_range_within_single_block_and_across_blocks() {
        let mut sel = TextSelectionState::default();
        sel.set_plain_blocks(vec![
            "First paragraph here.".into(),
            "Second paragraph with café.".into(),
            "Third block.".into(),
        ]);

        // Single-block selection
        sel.begin_drag(0, 6);
        assert_eq!(sel.selected_text(), None);
        assert!(sel.update_drag(0, 15));
        sel.end_drag();
        assert_eq!(sel.selected_text().as_deref(), Some("paragraph"));
        assert!(sel.is_block_selected(0) && !sel.is_block_selected(1));

        // Forward multi-block selection across UTF-8 content
        sel.begin_drag(0, 6);
        assert!(sel.update_drag(1, "Second paragraph".len()));
        sel.end_drag();
        assert_eq!(
            sel.selected_text().as_deref(),
            Some("paragraph here.\n\nSecond paragraph")
        );
        assert!(sel.is_block_selected(0) && sel.is_block_selected(1) && !sel.is_block_selected(2));

        // Backward multi-block selection
        sel.begin_drag(2, 5);
        assert!(sel.update_drag(1, 7));
        sel.end_drag();
        assert_eq!(
            sel.selected_text().as_deref(),
            Some("paragraph with café.\n\nThird")
        );
        assert!(!sel.is_block_selected(0) && sel.is_block_selected(1) && sel.is_block_selected(2));
    }

    #[test]
    fn clears_selection_on_chapter_reset_without_panic() {
        let mut sel = TextSelectionState::default();
        sel.set_plain_blocks(vec!["Alpha".to_string(), "Beta".to_string()]);
        sel.begin_drag(0, 1);
        sel.update_drag(1, 2);
        assert_eq!(sel.selected_text().as_deref(), Some("lpha\n\nBe"));

        // Clearing resets selection cleanly
        sel.clear();
        assert_eq!(sel.selected_text(), None);
        assert!(!sel.is_block_selected(0));
        assert_eq!(sel.block_highlight_range(99), None);

        // Out-of-bounds drag indices do not panic
        sel.begin_drag(42, 100);
        assert!(!sel.update_drag(43, 5));
        sel.end_drag();
        assert_eq!(sel.selected_text(), None);

        // Chapter reset with fewer blocks clears previous selection safely
        sel.begin_drag(0, 0);
        sel.update_drag(1, 4);
        sel.set_plain_blocks(vec!["Only one".to_string()]);
        assert_eq!(sel.selected_text(), None);
        assert_eq!(sel.block_highlight_range(1), None);
    }

    #[test]
    fn set_blocks_skips_image_refs_and_selects_text_blocks() {
        let mut sel = TextSelectionState::default();
        sel.set_blocks(&[
            TextBlock::Heading {
                level: 1,
                text: "Title".into(),
            },
            TextBlock::ImageRef {
                href: "cover.png".into(),
                alt: "Cover".into(),
            },
            TextBlock::Quote("Quoted line.".into()),
        ]);

        sel.begin_drag(1, 0);
        assert_eq!(sel.selected_text(), None);

        sel.begin_drag(0, 0);
        assert!(sel.update_drag(2, 6));
        sel.end_drag();
        assert_eq!(sel.selected_text().as_deref(), Some("Title\n\nQuoted"));
        assert!(sel.is_block_selected(0));
        assert!(!sel.is_block_selected(1));
        assert!(sel.is_block_selected(2));
    }
}
