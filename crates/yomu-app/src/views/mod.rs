//! Application views for Yomu.

pub mod library;
mod page_source;
mod pdf_overlay;
pub mod quote_modal;
mod quote_modal_export;
pub mod reader;
pub mod reader_image;
mod reader_image_hud;
pub mod reader_text;
mod reader_text_hud;
mod reader_text_selection;

pub use library::{AddRootEvent, LibraryView, OpenItemEvent};
pub use quote_modal::{QuoteModal, QuoteModalCloseEvent};
pub use reader::{ProgressSavedEvent, ReaderView};
pub use reader_image::{PdfThemeEvent, ReaderBackEvent};
pub use reader_text::ReaderPrefsEvent;

use std::path::{Path, PathBuf};

use gpui::{AppContext, Context, Entity, IntoElement, Pixels, Point, Size};
use yomu_core::{CategoryNode, LibraryItem, QuoteCardInput, QuoteCardStyle};
use yomu_shared::{ReaderTheme, Strings};

use crate::components::context_menu;

/// Shared state for hosting the selection context menu and quote modal in reader views.
#[derive(Default)]
pub(super) struct QuoteOverlayState {
    pub(super) context_menu_pos: Option<Point<Pixels>>,
    pub(super) modal: Option<Entity<QuoteModal>>,
}

/// Maps a reader color theme to the matching quote card preset.
pub(super) fn quote_style_for_theme(theme: ReaderTheme) -> QuoteCardStyle {
    match theme {
        ReaderTheme::Light => QuoteCardStyle::Light,
        ReaderTheme::Dark => QuoteCardStyle::Dark,
        ReaderTheme::Sepia => QuoteCardStyle::Sepia,
    }
}

/// Creates a [`QuoteModal`] entity and wires its close event to clear the host slot.
pub(super) fn spawn_quote_modal<V: 'static>(
    input: QuoteCardInput,
    strings: Strings,
    clear_modal: impl Fn(&mut V) + 'static,
    cx: &mut Context<V>,
) -> Entity<QuoteModal> {
    let modal = cx.new(|cx| QuoteModal::new(input, strings, cx));
    cx.subscribe(&modal, move |view, _, _: &QuoteModalCloseEvent, cx| {
        clear_modal(view);
        cx.notify();
    })
    .detach();
    modal
}

/// Renders the floating selection context menu and active quote modal overlays for a reader view.
pub(super) fn render_quote_overlays<V: 'static>(
    state: &QuoteOverlayState,
    viewport_size: Size<Pixels>,
    strings: Strings,
    get_state: impl Fn(&mut V) -> &mut QuoteOverlayState + Copy + 'static,
    on_copy: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_quote: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> (Option<gpui::AnyElement>, Option<Entity<QuoteModal>>) {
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
