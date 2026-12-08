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
mod reader_text_selection;

pub use library::{AddRootEvent, LibraryView, OpenItemEvent};
#[allow(unused_imports)]
pub use quote_modal::{QuoteModal, QuoteModalCloseEvent};
pub use reader::{ProgressSavedEvent, ReaderView};
pub use reader_image::{PdfThemeEvent, ReaderBackEvent};
pub use reader_text::ReaderPrefsEvent;

use std::path::{Path, PathBuf};
use yomu_core::{CategoryNode, LibraryItem};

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
