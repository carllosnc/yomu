//! Interactive PDF text selection overlay and clipboard helper.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    SharedString, Styled, canvas, div, relative, rgba,
};
use yomu_core::PdfTextPage;

use crate::views::reader_image::ImageReaderView;

#[derive(Clone, Copy)]
struct DragState {
    page: usize,
    start: (f32, f32),
    active: bool,
}

/// Tracks per-page PDF text boxes, mouse drag state, and active selection.
#[derive(Default)]
pub(super) struct PdfSelectionState {
    bounds_by_page: HashMap<usize, Rc<Cell<Option<Bounds<Pixels>>>>>,
    text_cache: HashMap<usize, Arc<PdfTextPage>>,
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

    pub(super) fn clear(&mut self) {
        self.drag = None;
        self.selected = None;
    }

    pub(super) fn selected_text(&self) -> Option<String> {
        let (page, indices) = self.selected.as_ref()?;
        if indices.is_empty() {
            return None;
        }
        let text_page = self.text_cache.get(page)?;
        let out = text_page.selected_string(indices);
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

    pub(super) fn handle_mouse_up(&mut self) {
        if let Some(drag) = self.drag {
            self.drag = Some(DragState {
                active: false,
                ..drag
            });
        }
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
            indices
                .iter()
                .filter_map(|&idx| text_page.glyphs.get(idx))
                .map(|g| {
                    div()
                        .absolute()
                        .left(relative(g.x))
                        .top(relative(g.y))
                        .w(relative(g.width))
                        .h(relative(g.height))
                        .bg(rgba(0x3b82f655))
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };

        div()
            .id(SharedString::from(format!("pdf-overlay-{page}")))
            .absolute()
            .inset_0()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, ev: &gpui::MouseDownEvent, _, cx| {
                    view.pdf_selection.handle_mouse_down(page, ev.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |view, ev: &gpui::MouseMoveEvent, _, cx| {
                if view.pdf_selection.handle_mouse_move(page, ev.position) {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _: &gpui::MouseUpEvent, _, _| {
                    view.pdf_selection.handle_mouse_up();
                }),
            )
            .child(bounds_tracker)
            .children(highlights)
            .into_any_element()
    }
}
