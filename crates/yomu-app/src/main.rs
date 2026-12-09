#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assets;
#[allow(dead_code)]
mod components;
mod cover_cache;
mod keybindings;
mod logging;
mod theme;
mod views;

use std::time::Duration;

use gpui::{
    App, AppContext, Application, Bounds, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Point, Render, Size, Styled, Subscription,
    Task, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use tracing::{error, warn};
use yomu_shared::{AppSettings, ProgressMap, ProgressStore, SettingsStore, Strings, item_key};

use crate::actions::{
    ActivateSelected, BackToLibrary, CopySelection, NextFolder, NextPage, PrevFolder, PrevPage,
    QuitApp, ResetZoom, ScrollDown, ScrollUp, ToggleDirection, ToggleFullscreen, ToggleLanguage,
    ToggleLayout, ZoomIn, ZoomOut,
};
use crate::assets::{UI_FONT_FAMILY, YomuAssets};
use crate::cover_cache::CoverCache;
use crate::views::{
    AddRootEvent, LibraryView, OpenItemEvent, PdfThemeEvent, ProgressSavedEvent, ReaderBackEvent,
    ReaderPrefsEvent, ReaderView, ReloadAllEvent, RemoveRootEvent,
};

const BOUNDS_SAVE_DEBOUNCE: Duration = Duration::from_millis(350);

struct YomuApp {
    settings_store: SettingsStore,
    settings: AppSettings,
    progress_store: ProgressStore,
    progress_map: ProgressMap,
    library_view: Entity<LibraryView>,
    reader_view: Option<Entity<ReaderView>>,
    focus_handle: FocusHandle,
    needs_focus: bool,
    _bounds_sub: Subscription,
    save_task: Option<Task<()>>,
    progress_save_task: Option<Task<()>>,
}

impl YomuApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_stores(
            SettingsStore::default_location(),
            ProgressStore::default_location(),
            CoverCache::default_location(),
            window,
            cx,
        )
    }

    fn with_stores(
        settings_store: SettingsStore,
        progress_store: ProgressStore,
        cover_cache: CoverCache,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = settings_store.load();
        let progress_map = progress_store.load();
        let strings = Strings::for_language(settings.language);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);

        let bounds_sub = cx.observe_window_bounds(window, |this, window, cx| {
            let bounds = window.bounds();
            this.settings.window_x = Some(f32::from(bounds.origin.x));
            this.settings.window_y = Some(f32::from(bounds.origin.y));
            this.settings.window_width = f32::from(bounds.size.width).max(480.0);
            this.settings.window_height = f32::from(bounds.size.height).max(360.0);
            this.schedule_settings_save(cx);
        });

        let roots = settings.library_roots.clone();
        let progress_clone = progress_map.clone();
        let library_view =
            cx.new(|cx| LibraryView::new(roots, progress_clone, cover_cache, strings, cx));

        cx.subscribe(&library_view, |this, _, ev: &OpenItemEvent, cx| {
            this.open_reader(ev, cx);
        })
        .detach();

        cx.subscribe(&library_view, |this, _, ev: &AddRootEvent, cx| {
            if !this.settings.library_roots.contains(&ev.root) {
                this.settings.library_roots.push(ev.root.clone());
                this.schedule_settings_save(cx);
                let roots = this.settings.library_roots.clone();
                this.library_view
                    .update(cx, |lib, cx| lib.scan_libraries(roots, cx));
            }
        })
        .detach();

        cx.subscribe(&library_view, |this, _, ev: &RemoveRootEvent, cx| {
            this.settings.library_roots.retain(|r| r != &ev.root);
            this.schedule_settings_save(cx);
            let root = ev.root.clone();
            this.library_view
                .update(cx, |lib, cx| lib.remove_root(&root, cx));
        })
        .detach();

        cx.subscribe(&library_view, |this, _, _: &ReloadAllEvent, cx| {
            let roots = this.settings.library_roots.clone();
            this.library_view
                .update(cx, |lib, cx| lib.reload_libraries(roots, cx));
        })
        .detach();

        Self {
            settings_store,
            settings,
            progress_store,
            progress_map,
            library_view,
            reader_view: None,
            focus_handle,
            needs_focus: false,
            _bounds_sub: bounds_sub,
            save_task: None,
            progress_save_task: None,
        }
    }

    fn open_reader(&mut self, ev: &OpenItemEvent, cx: &mut Context<Self>) {
        let key = item_key(ev.root.as_deref(), &ev.item.path);
        let initial = self.progress_map.items.get(&key).cloned();
        let strings = Strings::for_language(self.settings.language);
        let settings_snapshot = self.settings.clone();
        let item = ev.item.clone();

        let reader =
            cx.new(|cx| ReaderView::open(item, key, initial, &settings_snapshot, strings, cx));

        cx.subscribe(&reader, |this, _, _: &ReaderBackEvent, cx| {
            this.close_reader(cx);
        })
        .detach();

        cx.subscribe(&reader, |this, _, ev: &ProgressSavedEvent, cx| {
            this.progress_map
                .items
                .insert(ev.key.clone(), ev.progress.clone());
            this.schedule_progress_save(cx);
        })
        .detach();

        cx.subscribe(&reader, |this, _, ev: &ReaderPrefsEvent, cx| {
            this.settings.reader_font_size = ev.font_size;
            this.settings.reader_theme = ev.reader_theme;
            this.schedule_settings_save(cx);
        })
        .detach();

        cx.subscribe(&reader, |this, _, ev: &PdfThemeEvent, cx| {
            this.settings.pdf_theme = ev.0;
            this.schedule_settings_save(cx);
        })
        .detach();

        self.reader_view = Some(reader);
        cx.notify();
    }

    fn close_reader(&mut self, cx: &mut Context<Self>) {
        if self.reader_view.take().is_some() {
            self.needs_focus = true;
            let progress = self.progress_map.clone();
            self.library_view
                .update(cx, |lib, cx| lib.set_progress(progress, cx));
            cx.notify();
        }
    }

    fn schedule_settings_save(&mut self, cx: &mut Context<Self>) {
        let store = self.settings_store.clone();
        let snapshot = self.settings.clone();
        let executor = cx.background_executor().clone();

        self.save_task = Some(cx.spawn(async move |_, _| {
            executor.timer(BOUNDS_SAVE_DEBOUNCE).await;
            let result = executor.spawn(async move { store.save(&snapshot) }).await;
            if let Err(err) = result {
                warn!("Failed to persist settings: {err}");
            }
        }));
    }

    fn schedule_progress_save(&mut self, cx: &mut Context<Self>) {
        let store = self.progress_store.clone();
        let snapshot = self.progress_map.clone();
        let executor = cx.background_executor().clone();

        self.progress_save_task = Some(cx.spawn(async move |_, _| {
            executor.timer(BOUNDS_SAVE_DEBOUNCE).await;
            let result = executor.spawn(async move { store.save(&snapshot) }).await;
            if let Err(err) = result {
                warn!("Failed to persist reading progress: {err}");
            }
        }));
    }

    fn on_quit(&mut self, _: &QuitApp, _: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }

    fn on_back(&mut self, _: &BackToLibrary, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            if reader.update(cx, |r, cx| r.dismiss_overlay_if_open(cx)) {
                return;
            }
            self.close_reader(cx);
        } else {
            self.library_view
                .update(cx, |lib, cx| lib.dismiss_context_menu(cx));
        }
    }

    fn on_toggle_fullscreen(
        &mut self,
        _: &ToggleFullscreen,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.toggle_fullscreen();
    }

    fn on_toggle_language(&mut self, _: &ToggleLanguage, _: &mut Window, cx: &mut Context<Self>) {
        self.settings.language = self.settings.language.toggle();
        let strings = Strings::for_language(self.settings.language);
        self.library_view
            .update(cx, |lib, cx| lib.set_strings(strings, cx));
        self.schedule_settings_save(cx);
        cx.notify();
    }

    fn on_next_page(&mut self, _: &NextPage, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.next_page(cx));
        } else {
            self.library_view
                .update(cx, |lib, cx| lib.move_selection(1, 0, cx));
        }
    }

    fn on_prev_page(&mut self, _: &PrevPage, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.prev_page(cx));
        } else {
            self.library_view
                .update(cx, |lib, cx| lib.move_selection(-1, 0, cx));
        }
    }

    fn on_toggle_direction(&mut self, _: &ToggleDirection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.toggle_direction(cx));
        }
    }

    fn on_toggle_layout(&mut self, _: &ToggleLayout, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.toggle_layout(cx));
        }
    }

    fn on_zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.zoom_in(cx));
        }
    }

    fn on_zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.zoom_out(cx));
        }
    }

    fn on_reset_zoom(&mut self, _: &ResetZoom, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.reset_zoom(cx));
        }
    }

    fn on_copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.copy_selection(cx));
        }
    }

    fn on_scroll_up(&mut self, _: &ScrollUp, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.scroll_by(72.0, cx));
        } else {
            self.library_view
                .update(cx, |lib, cx| lib.move_selection(0, -1, cx));
        }
    }

    fn on_scroll_down(&mut self, _: &ScrollDown, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(reader) = &self.reader_view {
            reader.update(cx, |r, cx| r.scroll_by(-72.0, cx));
        } else {
            self.library_view
                .update(cx, |lib, cx| lib.move_selection(0, 1, cx));
        }
    }

    fn on_activate_selected(
        &mut self,
        _: &ActivateSelected,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reader_view.is_none() {
            self.library_view
                .update(cx, |lib, cx| lib.open_selected(cx));
        }
    }

    fn on_next_folder(&mut self, _: &NextFolder, _: &mut Window, cx: &mut Context<Self>) {
        if self.reader_view.is_none() {
            self.library_view
                .update(cx, |lib, cx| lib.cycle_folder(1, cx));
        }
    }

    fn on_prev_folder(&mut self, _: &PrevFolder, _: &mut Window, cx: &mut Context<Self>) {
        if self.reader_view.is_none() {
            self.library_view
                .update(cx, |lib, cx| lib.cycle_folder(-1, cx));
        }
    }
}

impl Focusable for YomuApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for YomuApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.needs_focus {
            self.needs_focus = false;
            self.focus_handle.focus(window);
        }

        let active_view = if let Some(reader) = &self.reader_view {
            div().size_full().child(reader.clone()).into_any_element()
        } else {
            div()
                .size_full()
                .child(self.library_view.clone())
                .into_any_element()
        };

        div()
            .id("yomu-root")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(Self::on_back))
            .on_action(cx.listener(Self::on_toggle_fullscreen))
            .on_action(cx.listener(Self::on_toggle_language))
            .on_action(cx.listener(Self::on_next_page))
            .on_action(cx.listener(Self::on_prev_page))
            .on_action(cx.listener(Self::on_toggle_direction))
            .on_action(cx.listener(Self::on_toggle_layout))
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_reset_zoom))
            .on_action(cx.listener(Self::on_copy_selection))
            .on_action(cx.listener(Self::on_scroll_up))
            .on_action(cx.listener(Self::on_scroll_down))
            .on_action(cx.listener(Self::on_activate_selected))
            .on_action(cx.listener(Self::on_next_folder))
            .on_action(cx.listener(Self::on_prev_folder))
            .size_full()
            .bg(theme::bg_oled_black())
            .text_color(theme::text_primary())
            .font_family(UI_FONT_FAMILY)
            .child(active_view)
    }
}

fn initial_window_bounds(settings: &AppSettings, cx: &App) -> Bounds<gpui::Pixels> {
    let width = settings.window_width.max(480.0);
    let height = settings.window_height.max(360.0);
    let win_size = size(px(width), px(height));

    match (settings.window_x, settings.window_y) {
        (Some(x), Some(y)) => Bounds {
            origin: Point::new(px(x), px(y)),
            size: Size {
                width: win_size.width,
                height: win_size.height,
            },
        },
        _ => Bounds::centered(None, win_size, cx),
    }
}

fn main() {
    let _log_guard = logging::init_logging();

    let settings = SettingsStore::default_location().load();

    Application::new()
        .with_assets(YomuAssets)
        .run(move |cx: &mut App| {
            assets::register_fonts(cx);
            keybindings::register_keybindings(cx);

            let bounds = initial_window_bounds(&settings, cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Yomu".into()),
                    appears_transparent: false,
                    ..Default::default()
                }),
                ..Default::default()
            };

            let open_result =
                cx.open_window(options, |window, cx| cx.new(|cx| YomuApp::new(window, cx)));

            if let Err(err) = open_result {
                error!("Failed to open GPUI window: {err}");
                cx.quit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use tempfile::TempDir;

    #[gpui::test]
    fn headless_window_initializes_with_temp_store(cx: &mut TestAppContext) {
        let dir = TempDir::new().expect("tempdir");
        let settings_store = SettingsStore::at_path(dir.path().join("settings.toml"));
        let progress_store = ProgressStore::at_path(dir.path().join("progress.toml"));
        let cover_cache = CoverCache::at_dir(dir.path().join("covers"));

        let window = cx.add_window(|window, cx| {
            YomuApp::with_stores(settings_store, progress_store, cover_cache, window, cx)
        });

        window
            .read_with(cx, |app, _| {
                assert_eq!(app.settings.window_width, 960.0);
                assert_eq!(app.settings.window_height, 640.0);
                assert!(app.reader_view.is_none());
            })
            .expect("window should be readable");
    }

    #[gpui::test]
    fn quote_modal_restores_focus_and_escape_dismisses_context_menu(cx: &mut TestAppContext) {
        let dir = TempDir::new().expect("tempdir");
        let settings_store = SettingsStore::at_path(dir.path().join("settings.toml"));
        let progress_store = ProgressStore::at_path(dir.path().join("progress.toml"));
        let cover_cache = CoverCache::at_dir(dir.path().join("covers"));

        let window = cx.add_window(|window, cx| {
            YomuApp::with_stores(settings_store, progress_store, cover_cache, window, cx)
        });
        cx.run_until_parked();

        window
            .update(cx, |app, _, cx| {
                let ev = OpenItemEvent {
                    item: yomu_core::LibraryItem {
                        id: "b.txt".into(),
                        title: "Book".into(),
                        path: std::path::PathBuf::from("nonexistent.txt"),
                        format: yomu_core::MediaFormat::Txt,
                        kind: yomu_core::MediaKind::Book,
                    },
                    root: None,
                };
                app.open_reader(&ev, cx);
            })
            .expect("open reader");
        cx.run_until_parked();

        // Dispatching BackToLibrary while context menu is open dismisses only the menu.
        window
            .update(cx, |app, window, cx| {
                let reader = app.reader_view.clone().expect("reader open");
                let had_focus = reader.read(cx).has_modal_open(cx);
                assert!(!had_focus);
                reader.update(cx, |r, cx| {
                    r.open_test_context_menu_for_test(cx);
                });
                app.on_back(&BackToLibrary, window, cx);
                assert!(app.reader_view.is_some());
                assert!(!reader.update(cx, |r, cx| r.dismiss_overlay_if_open(cx)));
            })
            .expect("dismiss context menu");
        cx.run_until_parked();

        // Opening and closing QuoteModal restores window focus into the app tree.
        window
            .update(cx, |app, window, cx| {
                let reader = app.reader_view.clone().expect("reader open");
                reader.update(cx, |r, cx| r.open_test_quote_modal_for_test(cx));
                assert!(reader.read(cx).has_modal_open(cx));
                assert!(window.focused(cx).is_some());
            })
            .expect("open modal");
        cx.run_until_parked();

        window
            .update(cx, |app, window, cx| {
                let reader = app.reader_view.clone().expect("reader open");
                assert!(window.focused(cx).is_some());
                assert!(reader.update(cx, |r, cx| r.dismiss_overlay_if_open(cx)));
            })
            .expect("close modal");
        cx.run_until_parked();

        window
            .update(cx, |app, window, cx| {
                assert!(window.focused(cx).is_some());
                app.on_back(&BackToLibrary, window, cx);
                assert!(app.reader_view.is_none());
            })
            .expect("close reader");
        cx.run_until_parked();

        window
            .update(cx, |app, window, cx| {
                assert!(app.focus_handle.is_focused(window));
                let _ = cx;
            })
            .expect("root focus restored");
    }
}
