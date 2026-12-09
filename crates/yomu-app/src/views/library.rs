//! Library view: OS folder category sidebar, search, and cover grid.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use gpui::{
    Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div, px,
};
use yomu_core::{LibraryItem, LibraryScanner, LibraryTree, MediaFormat};
use yomu_shared::{ProgressMap, Strings, item_key};

use crate::assets::{ICON_BOOK, ICON_PLUS, icon};
use crate::components::{
    BOOK_CARD_WIDTH, ButtonVariant, action_button, book_card, responsive_grid_metrics,
};
use crate::cover_cache::CoverCache;
use crate::theme;
use crate::views::reader_anims::ScrollAnim;
use crate::views::{collect_node_items, find_category};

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

/// Emitted when the user removes a configured library root folder.
#[derive(Debug, Clone)]
pub struct RemoveRootEvent {
    /// Removed root directory path.
    pub root: PathBuf,
}

/// Emitted when the user requests reloading all configured library folders.
#[derive(Debug, Clone, Copy)]
pub struct ReloadAllEvent;

#[derive(Debug, Clone)]
pub(super) struct FolderContextMenu {
    pub(super) position: Point<Pixels>,
    pub(super) root_path: PathBuf,
    pub(super) is_root: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LibraryFilter {
    All,
    Category(PathBuf),
}

/// Library browser displaying OS-folder categories and readable items.
pub struct LibraryView {
    pub(super) tree: LibraryTree,
    pub(super) progress: ProgressMap,
    pub(super) cover_cache: CoverCache,
    pub(super) covers: HashMap<String, PathBuf>,
    pub(super) page_counts: HashMap<String, usize>,
    pub(super) cover_scan_gen: u64,
    pub(super) cover_scan_task: Option<Task<()>>,
    pub(super) expanded: HashSet<PathBuf>,
    pub(super) filter: LibraryFilter,
    pub(super) cached_visible: Vec<(LibraryItem, Option<PathBuf>)>,
    pub(super) visible_dirty: bool,
    pub(super) selected_index: Option<usize>,
    pub(super) last_grid_cols: usize,
    pub(super) last_grid_cover_h: f32,
    pub(super) grid_scroll_handle: ScrollHandle,
    pub(super) grid_scroll_anim: Option<ScrollAnim>,
    pub(super) grid_anim_task: Option<Task<()>>,
    pub(super) scanning: bool,
    pub(super) folder_context_menu: Option<FolderContextMenu>,
    pub(super) strings: Strings,
}

impl EventEmitter<OpenItemEvent> for LibraryView {}
impl EventEmitter<AddRootEvent> for LibraryView {}
impl EventEmitter<RemoveRootEvent> for LibraryView {}
impl EventEmitter<ReloadAllEvent> for LibraryView {}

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
            page_counts: HashMap::new(),
            cover_scan_gen: 0,
            cover_scan_task: None,
            expanded: HashSet::new(),
            filter: LibraryFilter::All,
            cached_visible: Vec::new(),
            visible_dirty: true,
            selected_index: None,
            last_grid_cols: 1,
            last_grid_cover_h: 290.0,
            grid_scroll_handle: ScrollHandle::new(),
            grid_scroll_anim: None,
            grid_anim_task: None,
            scanning: false,
            folder_context_menu: None,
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
                    view.invalidate_visible();
                    view.schedule_missing_covers(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn schedule_missing_covers(&mut self, cx: &mut Context<Self>) {
        const BATCH_SIZE: usize = 4;

        self.cover_scan_gen = self.cover_scan_gen.wrapping_add(1);
        let gen_id = self.cover_scan_gen;

        let work: Vec<(String, PathBuf, MediaFormat)> = self
            .all_items_with_roots()
            .into_iter()
            .filter_map(|(item, root)| {
                let key = item_key(root.as_deref(), &item.path);
                let is_paged = matches!(
                    item.format,
                    MediaFormat::Pdf
                        | MediaFormat::Cbz
                        | MediaFormat::Cbr
                        | MediaFormat::Cb7
                        | MediaFormat::Cbt
                        | MediaFormat::ImageFolder
                );
                let needs_cover = !self.covers.contains_key(&key);
                let needs_count = is_paged && !self.page_counts.contains_key(&key);
                (needs_cover || needs_count).then_some((key, item.path, item.format))
            })
            .collect();

        if work.is_empty() {
            self.cover_scan_task = None;
            return;
        }

        let cache = self.cover_cache.clone();
        let executor = cx.background_executor().clone();
        self.cover_scan_task = Some(cx.spawn(async move |this, cx| {
            for chunk in work.chunks(BATCH_SIZE) {
                let mut tasks = Vec::with_capacity(chunk.len());
                for (key, path, format) in chunk {
                    let cache = cache.clone();
                    let key = key.clone();
                    let path = path.clone();
                    let format = *format;
                    tasks.push(executor.spawn(async move {
                        let (cover, count) = cache.load_or_generate_metadata(&key, &path, format);
                        (key, cover, count)
                    }));
                }

                let mut batch_results = Vec::with_capacity(tasks.len());
                for task in tasks {
                    batch_results.push(task.await);
                }

                let keep_going = this
                    .update(cx, |view, cx| {
                        if view.cover_scan_gen != gen_id {
                            return false;
                        }
                        let mut changed = false;
                        for (key, cover, count) in batch_results {
                            if let Some(thumb_path) = cover {
                                view.covers.insert(key.clone(), thumb_path);
                                changed = true;
                            }
                            if let Some(n) = count {
                                view.page_counts.insert(key, n);
                                changed = true;
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        }));
    }

    pub(super) fn prompt_add_folder(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn all_items_with_roots(&self) -> Vec<(LibraryItem, Option<PathBuf>)> {
        let mut out = Vec::new();
        for root in &self.tree.roots {
            collect_node_items(root, &root.path, &mut out);
        }
        out
    }

    pub(super) fn invalidate_visible(&mut self) {
        self.visible_dirty = true;
    }

    pub(super) fn set_filter(&mut self, filter: LibraryFilter) {
        if self.filter != filter {
            self.filter = filter;
            self.visible_dirty = true;
        }
    }

    fn ensure_visible_items(&mut self) -> &[(LibraryItem, Option<PathBuf>)] {
        if !self.visible_dirty {
            return &self.cached_visible;
        }
        let mut items = match &self.filter {
            LibraryFilter::All => self.all_items_with_roots(),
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
        items.sort_by(|(a, _), (b, _)| yomu_core::natural_cmp(&a.title, &b.title));
        self.cached_visible = items;
        self.visible_dirty = false;
        &self.cached_visible
    }

    /// Moves the keyboard selection in the library grid by `(dx, dy)` cells.
    pub fn move_selection(&mut self, dx: isize, dy: isize, cx: &mut Context<Self>) {
        let item_count = self.ensure_visible_items().len();
        if item_count == 0 {
            self.selected_index = None;
            return;
        }

        let (cols, cover_h) = if self.last_grid_cols > 0 {
            (self.last_grid_cols, self.last_grid_cover_h)
        } else {
            let bounds = self.grid_scroll_handle.bounds();
            let view_w = f32::from(bounds.size.width);
            let avail_w = (view_w - 40.0).max(BOOK_CARD_WIDTH);
            let (cols, _, cover_h) = responsive_grid_metrics(avail_w);
            (cols, cover_h)
        };
        let cols_i = cols as isize;

        let next = match self.selected_index {
            None => 0,
            Some(idx) => {
                let cur = idx.min(item_count - 1) as isize;
                let max_idx = item_count as isize - 1;
                if dy != 0 {
                    let target = cur + dy * cols_i;
                    if (0..=max_idx).contains(&target) {
                        target as usize
                    } else if dy > 0 && (cur / cols_i) < (max_idx / cols_i) {
                        max_idx as usize
                    } else {
                        cur as usize
                    }
                } else {
                    (cur + dx).clamp(0, max_idx) as usize
                }
            }
        };

        self.selected_index = Some(next);
        self.ensure_selected_visible(next, item_count, cols, cover_h, cx);
        cx.notify();
    }

    /// Opens the currently keyboard-selected item, if any.
    pub fn open_selected(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected_index;
        let items = self.ensure_visible_items();
        if let Some(idx) = selected
            && let Some((item, root)) = items.get(idx)
        {
            cx.emit(OpenItemEvent {
                item: item.clone(),
                root: root.clone(),
            });
        }
    }
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.eval_grid_scroll();
        let s = self.strings;
        let _ = self.ensure_visible_items();
        let sidebar = self.render_sidebar(cx);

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
                        .text_center()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child(s.empty_library_title),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_center()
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
            let grid_avail_w = (f32::from(window.viewport_size().width) - 256.0 - 40.0).max(200.0);
            let (cols, card_w, cover_h) = responsive_grid_metrics(grid_avail_w);
            self.last_grid_cols = cols;
            self.last_grid_cover_h = cover_h;
            let cards = self
                .cached_visible
                .iter()
                .enumerate()
                .map(|(idx, (item, root))| {
                    let key = item_key(root.as_deref(), &item.path);
                    let cover = self.covers.get(&key).map(PathBuf::as_path);
                    let prog = self.progress.items.get(&key);
                    let is_paged = matches!(
                        item.format,
                        MediaFormat::Pdf
                            | MediaFormat::Cbz
                            | MediaFormat::Cbr
                            | MediaFormat::Cb7
                            | MediaFormat::Cbt
                            | MediaFormat::ImageFolder
                    );
                    let page_count = if is_paged {
                        prog.filter(|p| p.total > 0)
                            .map(|p| p.total)
                            .or_else(|| self.page_counts.get(&key).copied())
                    } else {
                        None
                    };
                    let item_clone = item.clone();
                    let root_clone = root.clone();
                    let is_selected = self.selected_index == Some(idx);
                    book_card(
                        SharedString::from(format!("card-{idx}-{}", item.id)),
                        item,
                        cover,
                        prog,
                        page_count,
                        is_selected,
                        card_w,
                        cover_h,
                        cx.listener(move |this, _, _, cx| {
                            this.selected_index = Some(idx);
                            cx.emit(OpenItemEvent {
                                item: item_clone.clone(),
                                root: root_clone.clone(),
                            });
                        }),
                    )
                });

            div()
                .id("library-grid-scroll")
                .track_scroll(&self.grid_scroll_handle)
                .on_scroll_wheel(cx.listener(Self::on_grid_wheel))
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .p_5()
                .child(div().w_full().flex().flex_wrap().gap_4().children(cards))
                .into_any_element()
        };

        div()
            .size_full()
            .relative()
            .flex()
            .bg(theme::bg_base())
            .child(sidebar)
            .child(main_area)
            .children(self.render_folder_context_menu(window.viewport_size(), cx))
    }
}
