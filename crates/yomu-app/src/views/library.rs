//! Library view: OS folder category sidebar, search, and cover grid.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::{
    Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use yomu_core::{CategoryNode, LibraryItem, LibraryScanner, LibraryTree};
use yomu_shared::{ProgressMap, Strings, item_key};

use crate::assets::{
    ICON_BOOK, ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_FOLDER, ICON_PLUS, icon,
};
use crate::components::{ButtonVariant, action_button, book_card};
use crate::cover_cache::CoverCache;
use crate::theme;

/// Emitted when the user clicks an item to open it in the reader.
#[derive(Debug, Clone)]
pub struct OpenItemEvent {
    /// Selected library item.
    pub item: LibraryItem,
    /// Root folder this item belongs to, if any.
    pub root: Option<PathBuf>,
}

/// Emitted when the user picks a new library root folder.
#[derive(Debug, Clone)]
pub struct AddRootEvent {
    /// Selected root directory path.
    pub root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LibraryFilter {
    All,
    Recent,
    Category(PathBuf),
}

/// Library browser displaying OS-folder categories and readable items.
pub struct LibraryView {
    tree: LibraryTree,
    progress: ProgressMap,
    cover_cache: CoverCache,
    covers: HashMap<String, PathBuf>,
    covers_in_flight: HashSet<String>,
    expanded: HashSet<PathBuf>,
    filter: LibraryFilter,
    scanning: bool,
    strings: Strings,
}

impl EventEmitter<OpenItemEvent> for LibraryView {}
impl EventEmitter<AddRootEvent> for LibraryView {}

impl LibraryView {
    /// Creates a new [`LibraryView`] and triggers an initial scan if `roots` is non-empty.
    pub fn new(
        roots: Vec<PathBuf>,
        progress: ProgressMap,
        cover_cache: CoverCache,
        strings: Strings,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            tree: LibraryTree::default(),
            progress,
            cover_cache,
            covers: HashMap::new(),
            covers_in_flight: HashSet::new(),
            expanded: HashSet::new(),
            filter: LibraryFilter::All,
            scanning: false,
            strings,
        };
        if !roots.is_empty() {
            view.scan_libraries(roots, cx);
        }
        view
    }

    /// Updates localized UI strings.
    pub fn set_strings(&mut self, strings: Strings, cx: &mut Context<Self>) {
        self.strings = strings;
        cx.notify();
    }

    /// Updates the in-memory progress map (e.g. after returning from reader).
    pub fn set_progress(&mut self, progress: ProgressMap, cx: &mut Context<Self>) {
        self.progress = progress;
        cx.notify();
    }

    /// Scans all configured library roots on a background thread.
    pub fn scan_libraries(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.scanning = true;
        cx.notify();

        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = executor
                .spawn(async move { LibraryScanner::scan(&roots) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.scanning = false;
                if let Ok(tree) = result {
                    for root in &tree.roots {
                        view.expanded.insert(root.path.clone());
                    }
                    view.tree = tree;
                    view.schedule_missing_covers(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn schedule_missing_covers(&mut self, cx: &mut Context<Self>) {
        let items = self.all_items_with_roots();
        for (item, root) in items {
            let key = item_key(root.as_deref(), &item.path);
            if self.covers.contains_key(&key) || self.covers_in_flight.contains(&key) {
                continue;
            }
            let cached = self.cover_cache.cached_path(&key);
            if cached.exists() {
                self.covers.insert(key, cached);
                continue;
            }
            self.covers_in_flight.insert(key.clone());
            let cache = self.cover_cache.clone();
            let path = item.path.clone();
            let format = item.format;
            let executor = cx.background_executor().clone();

            cx.spawn(async move |this, cx| {
                let generated = executor
                    .spawn(async move { cache.get_or_generate(&key, &path, format) })
                    .await;
                if let Some(thumb_path) = generated {
                    let _ = this.update(cx, |view, cx| {
                        let key_ref = item_key(root.as_deref(), &item.path);
                        view.covers_in_flight.remove(&key_ref);
                        view.covers.insert(key_ref, thumb_path);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    fn prompt_add_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.strings.add_folder.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |_, cx| {
                    cx.emit(AddRootEvent { root: dir });
                });
            }
        })
        .detach();
    }

    fn all_items_with_roots(&self) -> Vec<(LibraryItem, Option<PathBuf>)> {
        let mut out = Vec::new();
        for root in &self.tree.roots {
            collect_node_items(root, &root.path, &mut out);
        }
        out
    }

    fn visible_items(&self) -> Vec<(LibraryItem, Option<PathBuf>)> {
        let mut items = match &self.filter {
            LibraryFilter::All => self.all_items_with_roots(),
            LibraryFilter::Recent => {
                let mut all = self.all_items_with_roots();
                all.retain(|(item, root)| {
                    let key = item_key(root.as_deref(), &item.path);
                    self.progress.items.contains_key(&key)
                });
                all.sort_by(|(a, ra), (b, rb)| {
                    let ta = self
                        .progress
                        .items
                        .get(&item_key(ra.as_deref(), &a.path))
                        .map(|p| p.last_opened_unix)
                        .unwrap_or(0);
                    let tb = self
                        .progress
                        .items
                        .get(&item_key(rb.as_deref(), &b.path))
                        .map(|p| p.last_opened_unix)
                        .unwrap_or(0);
                    tb.cmp(&ta)
                });
                all
            }
            LibraryFilter::Category(cat_path) => {
                let mut out = Vec::new();
                for root in &self.tree.roots {
                    if let Some(node) = find_category(root, cat_path) {
                        collect_node_items(node, &root.path, &mut out);
                        break;
                    }
                }
                out
            }
        };
        if matches!(self.filter, LibraryFilter::All | LibraryFilter::Category(_)) {
            items.sort_by(|(a, _), (b, _)| yomu_core::natural_cmp(&a.title, &b.title));
        }
        items
    }

    fn render_category_node(
        &self,
        node: &CategoryNode,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let mut rows = Vec::new();
        let is_selected = self.filter == LibraryFilter::Category(node.path.clone());
        let is_expanded = self.expanded.contains(&node.path);
        let has_children = !node.subcategories.is_empty();
        let path_for_select = node.path.clone();
        let path_for_toggle = node.path.clone();
        let name: SharedString = node.name.clone().into();
        let indent = px((depth as f32) * 14.0 + 8.0);

        let chevron = if has_children {
            let icon_name = if is_expanded {
                ICON_CHEVRON_DOWN
            } else {
                ICON_CHEVRON_RIGHT
            };
            div()
                .id(SharedString::from(format!("chev-{}", node.path.display())))
                .cursor_pointer()
                .p_0p5()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.expanded.contains(&path_for_toggle) {
                        this.expanded.remove(&path_for_toggle);
                    } else {
                        this.expanded.insert(path_for_toggle.clone());
                    }
                    cx.notify();
                }))
                .child(icon(icon_name, 13.0, theme::text_muted()))
                .into_any_element()
        } else {
            div().w(px(14.0)).into_any_element()
        };

        let row = div()
            .id(SharedString::from(format!("cat-{}", node.path.display())))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_1p5()
            .pl(indent)
            .pr_2()
            .py_1p5()
            .rounded(theme::radius_md())
            .bg(if is_selected {
                theme::surface_med()
            } else {
                gpui::transparent_black()
            })
            .hover(|s| s.bg(theme::surface_med()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.filter = LibraryFilter::Category(path_for_select.clone());
                cx.notify();
            }))
            .child(chevron)
            .child(icon(ICON_FOLDER, 14.0, theme::text_secondary()))
            .child(
                div()
                    .text_sm()
                    .text_color(if is_selected {
                        theme::text_primary()
                    } else {
                        theme::text_secondary()
                    })
                    .truncate()
                    .child(name),
            )
            .into_any_element();

        rows.push(row);

        if is_expanded {
            for sub in &node.subcategories {
                rows.extend(self.render_category_node(sub, depth + 1, cx));
            }
        }
        rows
    }
}

impl Render for LibraryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings;
        let items = self.visible_items();

        let mut sidebar_categories = Vec::new();
        for root in &self.tree.roots {
            sidebar_categories.extend(self.render_category_node(root, 0, cx));
        }

        let sidebar = div()
            .w(px(248.0))
            .h_full()
            .flex_shrink_0()
            .bg(theme::surface_low())
            .border_r_1()
            .border_color(theme::border_subtle())
            .p_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child(s.library_title),
                    )
                    .child(action_button(
                        "add-folder-btn",
                        s.add_folder,
                        ICON_PLUS,
                        ButtonVariant::Secondary,
                        cx.listener(|this, _, _, cx| this.prompt_add_folder(cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .id("filter-all")
                            .cursor_pointer()
                            .px_2p5()
                            .py_1p5()
                            .rounded(theme::radius_md())
                            .bg(if self.filter == LibraryFilter::All {
                                theme::surface_med()
                            } else {
                                gpui::transparent_black()
                            })
                            .hover(|st| st.bg(theme::surface_med()))
                            .text_sm()
                            .text_color(theme::text_primary())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.filter = LibraryFilter::All;
                                cx.notify();
                            }))
                            .child(s.all_items),
                    )
                    .child(
                        div()
                            .id("filter-recent")
                            .cursor_pointer()
                            .px_2p5()
                            .py_1p5()
                            .rounded(theme::radius_md())
                            .bg(if self.filter == LibraryFilter::Recent {
                                theme::surface_med()
                            } else {
                                gpui::transparent_black()
                            })
                            .hover(|st| st.bg(theme::surface_med()))
                            .text_sm()
                            .text_color(theme::text_primary())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.filter = LibraryFilter::Recent;
                                cx.notify();
                            }))
                            .child(s.recent_items),
                    ),
            )
            .child(
                div()
                    .id("sidebar-tree")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .children(sidebar_categories),
            );

        let main_area = if self.tree.roots.is_empty() && !self.scanning {
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_8()
                .child(icon(ICON_BOOK, 44.0, theme::text_muted()))
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child(s.empty_library_title),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_sm()
                        .text_color(theme::text_secondary())
                        .child(s.empty_library_desc),
                )
                .child(action_button(
                    "empty-add-folder",
                    s.add_folder,
                    ICON_PLUS,
                    ButtonVariant::Primary,
                    cx.listener(|this, _, _, cx| this.prompt_add_folder(cx)),
                ))
                .into_any_element()
        } else {
            let cards = items.into_iter().enumerate().map(|(idx, (item, root))| {
                let key = item_key(root.as_deref(), &item.path);
                let cover = self.covers.get(&key).map(PathBuf::as_path);
                let prog = self.progress.items.get(&key);
                let item_clone = item.clone();
                let root_clone = root.clone();
                book_card(
                    SharedString::from(format!("card-{idx}-{}", item.id)),
                    &item,
                    cover,
                    prog,
                    cx.listener(move |_, _, _, cx| {
                        cx.emit(OpenItemEvent {
                            item: item_clone.clone(),
                            root: root_clone.clone(),
                        });
                    }),
                )
            });

            div()
                .id("library-grid-scroll")
                .flex_1()
                .h_full()
                .overflow_y_scroll()
                .p_5()
                .child(div().flex().flex_wrap().gap_4().children(cards))
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .bg(theme::bg_base())
            .child(sidebar)
            .child(main_area)
    }
}

fn collect_node_items(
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

fn find_category<'a>(node: &'a CategoryNode, target: &Path) -> Option<&'a CategoryNode> {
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
