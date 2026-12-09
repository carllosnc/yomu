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
