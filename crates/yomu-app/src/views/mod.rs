//! Application views for Yomu.

pub mod library;
mod library_folders;
mod library_sidebar;
mod page_source;
mod pdf_overlay;
pub mod quote_modal;
mod quote_modal_export;
pub mod reader;
mod reader_anims;
pub mod reader_image;
mod reader_image_hud;
mod reader_image_pan;
mod reader_image_scroll;
mod reader_image_sidebar;
pub mod reader_text;
mod reader_text_hud;
mod reader_text_images;
mod reader_text_pagination;
mod reader_text_selection;
mod reader_text_styling;

pub use library::{AddRootsEvent, LibraryView, OpenItemEvent, ReloadAllEvent, RemoveRootEvent};
pub use quote_modal::{QuoteModal, QuoteModalCloseEvent};
pub use reader::{ProgressSavedEvent, ReaderView};
pub use reader_image::{PdfThemeEvent, ReaderBackEvent};
pub use reader_text::ReaderPrefsEvent;

use std::path::{Path, PathBuf};

use gpui::{App, AppContext, Context, Entity, FocusHandle, IntoElement, Pixels, Point, Window};
use yomu_core::{CategoryNode, LibraryItem, QuoteCardInput, QuoteCardStyle};
use yomu_shared::{ReaderTheme, Strings};

use crate::components::context_menu;

/// Shared state for hosting the selection context menu and quote modal in reader views.
pub(super) struct QuoteOverlayState {
    pub(super) focus_handle: FocusHandle,
    pub(super) context_menu_pos: Option<Point<Pixels>>,
    pub(super) modal: Option<Entity<QuoteModal>>,
    pub(super) needs_focus: bool,
}

impl QuoteOverlayState {
    /// Creates overlay state with a reader focus handle that takes focus on first render.
    pub(super) fn new<V: 'static>(cx: &mut Context<V>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            context_menu_pos: None,
            modal: None,
            needs_focus: true,
        }
    }

    /// Dismisses an open quote modal or context menu, returning `true` if one was active.
    pub(super) fn dismiss_if_open(&mut self, cx: &mut App) -> bool {
        if let Some(modal) = self.modal.clone() {
            modal.update(cx, |m, cx| m.close(cx));
            return true;
        }
        self.context_menu_pos.take().is_some()
    }
}

/// Maps a reader color theme to the matching quote card preset.
pub(super) fn quote_style_for_theme(theme: ReaderTheme) -> QuoteCardStyle {
    match theme {
        ReaderTheme::Light => QuoteCardStyle::Light,
        ReaderTheme::Dark => QuoteCardStyle::Dark,
        ReaderTheme::Sepia => QuoteCardStyle::Sepia,
    }
}

/// Creates a [`QuoteModal`] entity and wires its close event to clear the host slot and restore reader focus.
pub(super) fn spawn_quote_modal<V: 'static>(
    input: QuoteCardInput,
    strings: Strings,
    get_state: impl Fn(&mut V) -> &mut QuoteOverlayState + 'static,
    cx: &mut Context<V>,
) -> Entity<QuoteModal> {
    let modal = cx.new(|cx| QuoteModal::new(input, strings, cx));
    cx.subscribe(&modal, move |view, _, _: &QuoteModalCloseEvent, cx| {
        let state = get_state(view);
        state.modal = None;
        state.needs_focus = true;
        cx.notify();
    })
    .detach();
    modal
}

/// Renders the floating selection context menu and active quote modal overlays for a reader view.
pub(super) fn render_quote_overlays<V: 'static>(
    state: &mut QuoteOverlayState,
    window: &mut Window,
    strings: Strings,
    get_state: impl Fn(&mut V) -> &mut QuoteOverlayState + Copy + 'static,
    on_copy: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_quote: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> (Option<gpui::AnyElement>, Option<Entity<QuoteModal>>) {
    if state.modal.is_none() && state.needs_focus {
        state.needs_focus = false;
        state.focus_handle.focus(window);
    }

    let viewport_size = window.viewport_size();
    let menu = state.context_menu_pos.map(|pos| {
        let dismiss = cx.listener(move |view, _: &(), _, cx| {
            get_state(view).context_menu_pos = None;
            cx.notify();
        });
        context_menu(
            pos,
            viewport_size,
            strings.copy_text,
            strings.generate_quote_image,
            cx.listener(move |view, _, _, cx| {
                get_state(view).context_menu_pos = None;
                on_copy(view, cx);
                cx.notify();
            }),
            cx.listener(move |view, _, _, cx| {
                get_state(view).context_menu_pos = None;
                on_quote(view, cx);
            }),
            move |window, cx| dismiss(&(), window, cx),
        )
        .into_any_element()
    });
    (menu, state.modal.clone())
}

pub(super) fn collect_node_items(
    node: &CategoryNode,
    root: &Path,
    out: &mut Vec<(LibraryItem, Option<PathBuf>)>,
) {
    for item in &node.items {
        out.push((item.clone(), Some(root.to_path_buf())));
    }
    for sub in &node.subcategories {
        collect_node_items(sub, root, out);
    }
}

pub(super) fn find_category<'a>(node: &'a CategoryNode, target: &Path) -> Option<&'a CategoryNode> {
    if node.path == target {
        return Some(node);
    }
    for sub in &node.subcategories {
        if let Some(found) = find_category(sub, target) {
            return Some(found);
        }
    }
    None
}
