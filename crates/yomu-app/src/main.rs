#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assets;
#[allow(dead_code)]
mod components;
#[allow(dead_code)]
mod cover_cache;
mod keybindings;
mod logging;
mod theme;
#[allow(dead_code)]
mod views;

use std::time::Duration;

use gpui::{
    App, AppContext, Application, Bounds, Context, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Point, Render, Size, Styled, Subscription,
    Task, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use tracing::{error, warn};
use yomu_shared::{AppSettings, SettingsStore};

use crate::actions::QuitApp;
use crate::assets::{UI_FONT_FAMILY, YomuAssets};

const BOUNDS_SAVE_DEBOUNCE: Duration = Duration::from_millis(350);

struct YomuApp {
    settings_store: SettingsStore,
    settings: AppSettings,
    focus_handle: FocusHandle,
    _bounds_sub: Subscription,
    save_task: Option<Task<()>>,
}

impl YomuApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_store(SettingsStore::default_location(), window, cx)
    }

    fn with_store(
        settings_store: SettingsStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = settings_store.load();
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

        Self {
            settings_store,
            settings,
            focus_handle,
            _bounds_sub: bounds_sub,
            save_task: None,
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
                warn!("Failed to persist window settings: {err}");
            }
        }));
    }

    fn on_quit(&mut self, _: &QuitApp, _: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }
}

impl Focusable for YomuApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for YomuApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("desk-root")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_quit))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::bg_oled_black())
            .text_color(theme::text_primary())
            .font_family(UI_FONT_FAMILY)
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Hello, World!"),
            )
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

    #[gpui::test]
    fn headless_window_initializes_with_temp_store(cx: &mut TestAppContext) {
        let temp_path =
            std::env::temp_dir().join(format!("yomu_gpui_test_{}.toml", std::process::id()));
        let store = SettingsStore::at_path(&temp_path);

        let window = cx.add_window(|window, cx| YomuApp::with_store(store, window, cx));

        window
            .read_with(cx, |app, _| {
                assert_eq!(app.settings.window_width, 960.0);
                assert_eq!(app.settings.window_height, 640.0);
            })
            .expect("window should be readable");

        let _ = std::fs::remove_file(&temp_path);
    }
}
