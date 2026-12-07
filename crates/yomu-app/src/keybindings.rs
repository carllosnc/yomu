use gpui::{App, KeyBinding};

use crate::actions::{Decrement, Increment, QuitApp, ResetCounter, ToggleLanguage};

/// Registers global keyboard shortcuts for the application.
pub fn register_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("=", Increment, None),
        KeyBinding::new("+", Increment, None),
        KeyBinding::new("-", Decrement, None),
        KeyBinding::new("r", ResetCounter, None),
        KeyBinding::new("l", ToggleLanguage, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
    ]);
}
