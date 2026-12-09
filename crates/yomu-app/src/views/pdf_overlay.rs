//! Interactive PDF text selection overlay and clipboard helper.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    SharedString, Styled, canvas, div, px, relative, rgba,
};
use yomu_core::{PdfLink, PdfLinkTarget, PdfTextPage};

use crate::views::reader_image::ImageReaderView;

#[derive(Clone, Copy)]
struct DragState {
    page: usize,
    start: (f32, f32),
    active: bool,
}

/// Tracks per-page PDF text boxes, links, mouse drag state, and active selection.
#[derive(Default)]
pub(super) struct PdfSelectionState {
    bounds_by_page: HashMap<usize, Rc<Cell<Option<Bounds<Pixels>>>>>,
    text_cache: HashMap<usize, Arc<PdfTextPage>>,
    links_cache: HashMap<usize, Vec<PdfLink>>,
    drag: Option<DragState>,
    selected: Option<(usize, Vec<usize>)>,
}

impl PdfSelectionState {
    pub(super) fn insert_text(&mut self, page: usize, text: Arc<PdfTextPage>) {
        self.text_cache.insert(page, text);
    }

    pub(super) fn has_text(&self, page: usize) -> bool {
        self.text_cache.contains_key(&page)
    }

    pub(super) fn insert_links(&mut self, page: usize, links: Vec<PdfLink>) {
        self.links_cache.insert(page, links);
    }

    pub(super) fn has_links(&self, page: usize) -> bool {
        self.links_cache.contains_key(&page)
    }

    pub(super) fn clear(&mut self) {
        self.drag = None;
        self.selected = None;
    }

    fn reflow_pdf_lines(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(trimmed);
        }
        out
    }

    #[cfg(test)]
    pub(super) fn set_selected_for_test(&mut self, page: usize, indices: Vec<usize>) {
        self.selected = Some((page, indices));
    }

    pub(super) fn selected_text(&self) -> Option<String> {
        let (page, indices) = self.selected.as_ref()?;
        if indices.is_empty() {
            return None;
        }
        let text_page = self.text_cache.get(page)?;
        let out = Self::reflow_pdf_lines(&text_page.selected_string(indices));
        if out.is_empty() { None } else { Some(out) }
    }

    fn bounds_cell(&mut self, page: usize) -> Rc<Cell<Option<Bounds<Pixels>>>> {
        self.bounds_by_page
            .entry(page)
            .or_insert_with(|| Rc::new(Cell::new(None)))
            .clone()
    }

    fn normalize(&self, page: usize, pos: Point<Pixels>) -> Option<(f32, f32)> {
        let bounds = self.bounds_by_page.get(&page)?.get()?;
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let nx = ((f32::from(pos.x) - f32::from(bounds.origin.x)) / w).clamp(0.0, 1.0);
        let ny = ((f32::from(pos.y) - f32::from(bounds.origin.y)) / h).clamp(0.0, 1.0);
        Some((nx, ny))
    }

    pub(super) fn handle_mouse_down(&mut self, page: usize, pos: Point<Pixels>) {
        if let Some(norm) = self.normalize(page, pos) {
            self.drag = Some(DragState {
                page,
                start: norm,
                active: true,
            });
            self.selected = None;
        }
    }

    pub(super) fn handle_mouse_move(&mut self, page: usize, pos: Point<Pixels>) -> bool {
        let Some(drag) = self.drag else {
            return false;
        };
        if !drag.active || drag.page != page {
            return false;
        }
        let Some(end) = self.normalize(page, pos) else {
            return false;
        };
        if let Some(text_page) = self.text_cache.get(&page) {
            let indices = text_page.select_range(drag.start, end);
            self.selected = Some((page, indices));
        }
        true
    }

    pub(super) fn handle_mouse_up(
        &mut self,
        page: usize,
        pos: Point<Pixels>,
    ) -> Option<PdfLinkTarget> {
        let drag = self.drag?;
        self.drag = Some(DragState {
            active: false,
            ..drag
        });
        if drag.page != page {
            return None;
        }
        let end = self.normalize(page, pos)?;
        let is_click = (end.0 - drag.start.0).abs() < 0.005 && (end.1 - drag.start.1).abs() < 0.005;
        if !is_click {
            return None;
        }
        let target = self
            .links_cache
            .get(&page)?
            .iter()
            .find(|l| end.0 >= l.x0 && end.0 <= l.x1 && end.1 >= l.y0 && end.1 <= l.y1)
            .map(|l| l.target.clone());
        if target.is_some() {
            self.selected = None;
        }
        target
    }

    pub(super) fn render_overlay(
        &mut self,
        page: usize,
        cx: &mut Context<ImageReaderView>,
    ) -> gpui::AnyElement {
        let bounds_cell = self.bounds_cell(page);
        let bounds_tracker = canvas(
            move |bounds, _, _| {
                bounds_cell.set(Some(bounds));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let highlights: Vec<gpui::AnyElement> = if let (Some((sel_page, indices)), Some(text_page)) =
            (&self.selected, self.text_cache.get(&page))
            && *sel_page == page
        {
            merge_selection_rects(text_page, indices)
                .into_iter()
                .map(|r| {
                    div()
                        .absolute()
                        .left(relative(r.x0))
                        .top(relative(r.y0))
                        .w(relative(r.x1 - r.x0))
                        .h(relative(r.y1 - r.y0))
                        .rounded(px(2.0))
                        .bg(rgba(0x3b82f648))
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };

        let link_hotspots: Vec<gpui::AnyElement> = self
            .links_cache
            .get(&page)
            .map(|links| {
                links
                    .iter()
                    .map(|l| {
                        div()
                            .absolute()
                            .left(relative(l.x0))
                            .top(relative(l.y0))
                            .w(relative(l.x1 - l.x0))
                            .h(relative(l.y1 - l.y0))
                            .rounded(px(2.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba(0x3b82f620)))
                            .into_any_element()
                    })
                    .collect()
            })
            .unwrap_or_default();

        div()
            .id(SharedString::from(format!("pdf-overlay-{page}")))
            .absolute()
            .inset_0()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, ev: &gpui::MouseDownEvent, _, cx| {
                    view.quote_overlay.context_menu_pos = None;
                    if ev.modifiers.control || ev.modifiers.platform || ev.modifiers.alt {
                        return;
                    }
                    view.pdf_selection.handle_mouse_down(page, ev.position);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, ev: &gpui::MouseDownEvent, _, cx| {
                    if view.quote_overlay.modal.is_none()
                        && view
                            .pdf_selection
                            .selected_text()
                            .is_some_and(|t| !t.trim().is_empty())
                    {
                        view.quote_overlay.context_menu_pos = Some(ev.position);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |view, ev: &gpui::MouseMoveEvent, _, cx| {
                if view.pan_drag.is_some() {
                    return;
                }
                if view.pdf_selection.handle_mouse_move(page, ev.position) {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |view, ev: &gpui::MouseUpEvent, _, cx| {
                    if view.pan_drag.is_some() {
                        return;
                    }
                    if let Some(target) = view.pdf_selection.handle_mouse_up(page, ev.position) {
                        match target {
                            PdfLinkTarget::Uri(url) => cx.open_url(&url),
                            PdfLinkTarget::Page(target_page) => view.jump_to_page(target_page, cx),
                        }
                    }
                }),
            )
            .child(bounds_tracker)
            .children(highlights)
            .children(link_hotspots)
            .into_any_element()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct HighlightRect {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

fn merge_selection_rects(text_page: &PdfTextPage, indices: &[usize]) -> Vec<HighlightRect> {
    let mut rects: Vec<HighlightRect> = Vec::new();
    for &idx in indices {
        let Some(g) = text_page.glyphs.get(idx) else {
            continue;
        };
        if g.width <= 0.0 || g.height <= 0.0 {
            continue;
        }
        let gx0 = g.x;
        let gx1 = g.x + g.width;
        let gy0 = g.y;
        let gy1 = g.y + g.height;
        let g_mid_y = (gy0 + gy1) * 0.5;

        if let Some(last) = rects.last_mut() {
            let l_h = (last.y1 - last.y0).max(g.height);
            let l_mid_y = (last.y0 + last.y1) * 0.5;
            let same_line = (g_mid_y - l_mid_y).abs() <= l_h * 0.65;
            let close_x = gx0 >= last.x0 - l_h * 0.5 && gx0 <= last.x1 + l_h * 3.0;
            if same_line && close_x {
                last.x0 = last.x0.min(gx0);
                last.x1 = last.x1.max(gx1);
                last.y0 = last.y0.min(gy0);
                last.y1 = last.y1.max(gy1);
                continue;
            }
        }
        rects.push(HighlightRect {
            x0: gx0,
            y0: gy0,
            x1: gx1,
            y1: gy1,
        });
    }

    for r in &mut rects {
        let pad_y = (r.y1 - r.y0) * 0.08;
        r.y0 = (r.y0 - pad_y).max(0.0);
        r.y1 = (r.y1 + pad_y).min(1.0);
    }
    rects
}

#[cfg(test)]
mod tests {
    use super::*;
    use yomu_core::PdfGlyphBox;

    fn glyph(text: &str, x: f32, y: f32, w: f32, h: f32) -> PdfGlyphBox {
        PdfGlyphBox {
            text: text.to_string(),
            x,
            y,
            width: w,
            height: h,
        }
    }

    #[test]
    fn merges_same_line_glyphs_into_uniform_bands() {
        let page = PdfTextPage {
            glyphs: vec![
                glyph("H", 0.10, 0.20, 0.02, 0.020),
                glyph("i", 0.12, 0.205, 0.01, 0.015),
                // word space
                glyph("y", 0.15, 0.204, 0.015, 0.018),
                // second line
                glyph("O", 0.10, 0.25, 0.02, 0.020),
                glyph("k", 0.12, 0.25, 0.015, 0.020),
            ],
        };
        let merged = merge_selection_rects(&page, &[0, 1, 2, 3, 4]);
        assert_eq!(merged.len(), 2);
        assert!((merged[0].x0 - 0.10).abs() < 1e-5);
        assert!((merged[0].x1 - 0.165).abs() < 1e-5);
        assert!((merged[1].x0 - 0.10).abs() < 1e-5);
        assert!((merged[1].x1 - 0.135).abs() < 1e-5);
    }

    #[test]
    fn selected_text_reflows_pdf_line_breaks() {
        let mut state = PdfSelectionState::default();
        let page = PdfTextPage {
            glyphs: vec![
                glyph("H", 0.10, 0.10, 0.02, 0.03),
                glyph("i", 0.12, 0.10, 0.01, 0.03),
                glyph("O", 0.10, 0.20, 0.02, 0.03),
                glyph("K", 0.12, 0.20, 0.02, 0.03),
            ],
        };
        state.insert_text(0, Arc::new(page));
        state.set_selected_for_test(0, vec![0, 1, 2, 3]);
        assert_eq!(state.selected_text().as_deref(), Some("Hi OK"));
    }
}
