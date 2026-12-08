use gpui::{App, KeyBinding};

use crate::actions::{
    BackToLibrary, CopySelection, Decrement, Increment, NextPage, PrevPage, QuitApp, ResetCounter,
    ResetZoom, ScrollDown, ScrollUp, ToggleDirection, ToggleFullscreen, ToggleLanguage,
    ToggleLayout, ZoomIn, ZoomOut,
};

/// Registers global keyboard shortcuts for the application.
pub fn register_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("right", NextPage, None),
        KeyBinding::new("space", NextPage, None),
        KeyBinding::new("j", NextPage, None),
        KeyBinding::new("left", PrevPage, None),
        KeyBinding::new("k", PrevPage, None),
        KeyBinding::new("up", ScrollUp, None),
        KeyBinding::new("pageup", ScrollUp, None),
        KeyBinding::new("down", ScrollDown, None),
        KeyBinding::new("pagedown", ScrollDown, None),
        KeyBinding::new("escape", BackToLibrary, None),
        KeyBinding::new("d", ToggleDirection, None),
        KeyBinding::new("v", ToggleLayout, None),
        KeyBinding::new("=", ZoomIn, None),
        KeyBinding::new("+", ZoomIn, None),
        KeyBinding::new("-", ZoomOut, None),
        KeyBinding::new("0", ResetZoom, None),
        KeyBinding::new("f", ToggleFullscreen, None),
        KeyBinding::new("f11", ToggleFullscreen, None),
        KeyBinding::new("r", ResetCounter, None),
        KeyBinding::new("l", ToggleLanguage, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
        KeyBinding::new("ctrl-c", CopySelection, None),
        KeyBinding::new("ctrl-=", Increment, None),
        KeyBinding::new("ctrl--", Decrement, None),
    ]);
}
