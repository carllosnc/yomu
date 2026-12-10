//! Folder removal and reload operations for [`LibraryView`].

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{Context, ScrollWheelEvent, Window, point, px};
use yomu_core::{LibraryScanner, LibraryTree};
use yomu_shared::item_key;

use crate::views::find_category;
use crate::views::library::{LibraryFilter, LibraryView};
use crate::views::reader_anims::{ANIM_TICK_MS, ScrollAnim};

impl LibraryView {
    /// Dismisses the sidebar folder context menu if open.
    pub fn dismiss_context_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.folder_context_menu.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    /// Scans all configured library roots on a background thread, updating progressively.
    pub fn scan_libraries(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.tree = LibraryTree::default();
        self.invalidate_visible();
        if roots.is_empty() {
            self.scanning = false;
            cx.notify();
            return;
        }
        self.scan_roots_incremental(roots, cx);
    }

    /// Scans newly added library roots and appends them without clearing existing roots.
    pub fn scan_additional_roots(&mut self, new_roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        if !new_roots.is_empty() {
            self.scan_roots_incremental(new_roots, cx);
        }
    }

    fn scan_roots_incremental(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.scanning = true;
        cx.notify();

        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            for root in roots {
                let result = executor
                    .spawn(async move { LibraryScanner::scan_one(&root) })
                    .await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        if let Ok(Some(node)) = result
                            && !view.tree.roots.iter().any(|r| r.path == node.path)
                        {
                            view.expanded.insert(node.path.clone());
                            view.tree.roots.push(node);
                            view.invalidate_visible();
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
            let _ = this.update(cx, |view, cx| {
                view.scanning = false;
                view.schedule_missing_covers(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Removes a library root from the in-memory tree and clears its cached view state.
    pub fn remove_root(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.folder_context_menu = None;
        self.clear_item_caches(&self.collect_root_item_keys(root));
        self.tree.roots.retain(|r| r.path != root);
        self.expanded.retain(|p| p != root && !p.starts_with(root));
        if matches!(&self.filter, LibraryFilter::Category(cat) if cat == root || cat.starts_with(root))
        {
            self.set_filter(LibraryFilter::All);
            self.selected_index = None;
        }
        self.invalidate_visible();
        cx.notify();
    }

    /// Re-scans a single library root folder and refreshes its covers and page counts.
    pub fn reload_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.folder_context_menu = None;
        let keys = self.collect_root_item_keys(&root);
        self.clear_item_caches(&keys);
        self.scanning = true;
        cx.notify();

        let cache = self.cover_cache.clone();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = executor
                .spawn(async move {
                    for key in &keys {
                        cache.invalidate(key);
                    }
                    LibraryScanner::scan(std::slice::from_ref(&root)).map(|t| (root, t))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.scanning = false;
                if let Ok((root_path, mut scanned)) = result {
                    if let Some(updated) = scanned.roots.pop() {
                        if let Some(slot) = view.tree.roots.iter_mut().find(|r| r.path == root_path)
                        {
                            *slot = updated;
                        } else {
                            view.tree.roots.push(updated);
                        }
                        view.expanded.insert(root_path);
                    } else {
                        view.tree.roots.retain(|r| r.path != root_path);
                    }
                    view.invalidate_visible();
                    view.reset_filter_if_missing();
                    view.schedule_missing_covers(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Re-scans all configured library roots and invalidates their cached covers and page counts.
    pub fn reload_libraries(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.folder_context_menu = None;
        let keys: Vec<String> = self
            .all_items_with_roots()
            .into_iter()
            .map(|(item, root)| item_key(root.as_deref(), &item.path))
            .collect();
        self.clear_item_caches(&keys);
        self.scanning = true;
        cx.notify();

        let cache = self.cover_cache.clone();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = executor
                .spawn(async move {
                    for key in &keys {
                        cache.invalidate(key);
                    }
                    LibraryScanner::scan(&roots)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.scanning = false;
                if let Ok(tree) = result {
                    for root in &tree.roots {
                        view.expanded.insert(root.path.clone());
                    }
                    view.tree = tree;
                    view.invalidate_visible();
                    view.reset_filter_if_missing();
                    view.schedule_missing_covers(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn collect_root_item_keys(&self, root: &Path) -> Vec<String> {
        let Some(node) = self.tree.roots.iter().find(|r| r.path == root) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        crate::views::collect_node_items(node, &node.path, &mut items);
        items
            .into_iter()
            .map(|(item, r)| item_key(r.as_deref(), &item.path))
            .collect()
    }

    fn clear_item_caches(&mut self, keys: &[String]) {
        for key in keys {
            self.covers.remove(key);
            self.page_counts.remove(key);
        }
    }

    fn reset_filter_if_missing(&mut self) {
        if let LibraryFilter::Category(cat) = &self.filter
            && !self
                .tree
                .roots
                .iter()
                .any(|r| find_category(r, cat).is_some())
        {
            self.set_filter(LibraryFilter::All);
            self.selected_index = None;
        }
    }

    pub(super) fn ensure_selected_visible(
        &mut self,
        idx: usize,
        total_items: usize,
        cols: usize,
        cover_h: f32,
        cx: &mut Context<Self>,
    ) {
        let view_h = f32::from(self.grid_scroll_handle.bounds().size.height);
        if view_h <= 0.0 || cols == 0 || total_items == 0 {
            return;
        }
        let row_step = cover_h + 100.0;
        const PAD_Y: f32 = 20.0;
        let row = idx / cols;
        let last_row = (total_items - 1) / cols;
        let item_top = PAD_Y + (row as f32) * row_step;
        let item_bottom = item_top + row_step - 16.0;
        let cur_scroll_y = -f32::from(self.grid_scroll_handle.offset().y);
        let max_y = f32::from(self.grid_scroll_handle.max_offset().height).max(0.0);

        if row == 0 && cur_scroll_y > 0.0 {
            self.smooth_scroll_to(0.0, cx);
        } else if item_top - PAD_Y < cur_scroll_y {
            self.smooth_scroll_to(-(item_top - PAD_Y), cx);
        } else if row == last_row && item_bottom + PAD_Y > cur_scroll_y + view_h {
            self.smooth_scroll_to(-max_y, cx);
        } else if item_bottom + PAD_Y > cur_scroll_y + view_h {
            self.smooth_scroll_to(-(item_bottom + PAD_Y - view_h), cx);
        }
    }

    pub(super) fn on_grid_wheel(
        &mut self,
        ev: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = ev.delta.pixel_delta(px(40.0));
        let dy = f32::from(delta.y);
        if dy.abs() < 0.1 {
            return;
        }
        let now = Instant::now();
        let current_y = self
            .grid_scroll_anim
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| f32::from(self.grid_scroll_handle.offset().y));
        let base_y = self.grid_scroll_anim.map(|a| a.to_y).unwrap_or(current_y);
        let max_y = f32::from(self.grid_scroll_handle.max_offset().height).max(0.0);
        let next_y = (base_y + dy).clamp(-max_y, 0.0);
        self.smooth_scroll_to(next_y, cx);
        cx.stop_propagation();
    }

    pub(super) fn smooth_scroll_to(&mut self, target_y: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let current_y = self
            .grid_scroll_anim
            .map(|a| a.value_at(now).0)
            .unwrap_or_else(|| f32::from(self.grid_scroll_handle.offset().y));
        let max_y = f32::from(self.grid_scroll_handle.max_offset().height).max(0.0);
        let clamped_y = target_y.clamp(-max_y, 0.0);
        if (clamped_y - current_y).abs() < 0.5 {
            self.grid_scroll_handle
                .set_offset(point(px(0.0), px(clamped_y)));
            self.grid_scroll_anim = None;
            return;
        }
        self.grid_scroll_anim = Some(ScrollAnim::new(current_y, clamped_y));
        self.ensure_grid_anim_loop(cx);
        cx.notify();
    }

    pub(super) fn eval_grid_scroll(&mut self) {
        let Some(anim) = self.grid_scroll_anim else {
            return;
        };
        let (y, done) = anim.value_at(Instant::now());
        self.grid_scroll_handle.set_offset(point(px(0.0), px(y)));
        if done {
            self.grid_scroll_anim = None;
        }
    }

    fn ensure_grid_anim_loop(&mut self, cx: &mut Context<Self>) {
        if self.grid_anim_task.is_some() {
            return;
        }
        let executor = cx.background_executor().clone();
        self.grid_anim_task = Some(cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(ANIM_TICK_MS)).await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        cx.notify();
                        view.grid_scroll_anim.is_some()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    let _ = this.update(cx, |view, _| {
                        view.grid_anim_task = None;
                    });
                    break;
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui::{AppContext, TestAppContext};
    use tempfile::TempDir;
    use yomu_core::Language;
    use yomu_shared::{ProgressMap, Strings};

    use super::*;
    use crate::cover_cache::CoverCache;

    #[gpui::test]
    fn remove_root_updates_tree_and_resets_active_filter(cx: &mut TestAppContext) {
        let dir = TempDir::new().expect("tempdir");
        let root_a = dir.path().join("Books");
        let root_b = dir.path().join("Comics");
        fs::create_dir_all(root_a.join("SciFi")).expect("mkdir a");
        fs::create_dir_all(&root_b).expect("mkdir b");
        fs::write(root_a.join("SciFi/Dune.txt"), b"dune").expect("write a");
        fs::write(root_b.join("Issue1.txt"), b"comic").expect("write b");

        let cache = CoverCache::at_dir(dir.path().join("cache"));
        let strings = Strings::for_language(Language::En);
        let view = cx.new(|cx| {
            LibraryView::new(
                vec![root_a.clone(), root_b.clone()],
                ProgressMap::default(),
                cache,
                strings,
                cx,
            )
        });
        cx.run_until_parked();

        view.update(cx, |v, cx| {
            assert_eq!(v.tree.roots.len(), 2);
            v.filter = LibraryFilter::Category(root_a.join("SciFi"));
            v.remove_root(&root_a, cx);
            assert_eq!(v.tree.roots.len(), 1);
            assert_eq!(v.tree.roots[0].path, root_b);
            assert_eq!(v.filter, LibraryFilter::All);
            assert!(!v.expanded.contains(&root_a));
        });
    }

    #[gpui::test]
    fn reload_root_picks_up_added_and_removed_files(cx: &mut TestAppContext) {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path().join("Library");
        let sub = root.join("Fantasy");
        fs::create_dir_all(&sub).expect("mkdir");
        let first_book = sub.join("Book1.txt");
        fs::write(&first_book, b"one").expect("write book1");

        let cache = CoverCache::at_dir(dir.path().join("cache"));
        let strings = Strings::for_language(Language::En);
        let view = cx.new(|cx| {
            LibraryView::new(
                vec![root.clone()],
                ProgressMap::default(),
                cache,
                strings,
                cx,
            )
        });
        cx.run_until_parked();

        view.read_with(cx, |v, _| {
            assert_eq!(v.all_items_with_roots().len(), 1);
        });

        fs::remove_file(&first_book).expect("remove book1");
        fs::write(sub.join("Book2.txt"), b"two").expect("write book2");
        fs::write(root.join("Book3.txt"), b"three").expect("write book3");

        view.update(cx, |v, cx| {
            v.filter = LibraryFilter::Category(sub.clone());
            v.reload_root(root.clone(), cx);
        });
        cx.run_until_parked();

        view.read_with(cx, |v, _| {
            let titles: Vec<_> = v
                .all_items_with_roots()
                .into_iter()
                .map(|(item, _)| item.title)
                .collect();
            assert_eq!(titles.len(), 2);
            assert!(titles.contains(&"Book2".to_string()));
            assert!(titles.contains(&"Book3".to_string()));
            assert_eq!(v.filter, LibraryFilter::Category(sub));
        });
    }
}
