//! Reusable floating context menu component for selection actions (Copy, Generate Quote Image, etc.).

use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::theme;

/// Represents an item in the context menu.
#[derive(Debug, Clone)]
pub struct ContextMenuItem {
    /// Unique identifier for the menu item.
    pub id: &'static str,
    /// Display label for the menu item.
    pub label: SharedString,
    /// Optional icon path.
    pub icon: Option<&'static str>,
}

/// State for the floating context menu.
#[derive(Debug, Clone, Copy)]
pub struct ContextMenuState {
    /// Position in window coordinates where the menu should open.
    pub position: Point<Pixels>,
}

/// Renders a floating context menu with a full-window transparent backdrop and an absolutely positioned card.
pub fn context_menu<FCopy, FQuote, FDismiss>(
    position: Point<Pixels>,
    copy_label: &str,
    quote_label: &str,
    on_copy: FCopy,
    on_quote: FQuote,
    on_dismiss: FDismiss,
) -> impl IntoElement
where
    FCopy: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    FQuote: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    FDismiss: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    // Full-window transparent backdrop capturing clicks to dismiss.
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .bg(gpui::rgba(0x00000066)) // Semi-transparent overlay
        .flex()
        .items_start()
        .justify_start()
        .on_mouse_down(MouseButton::Left, |_, _, _| {
            // Allow backdrop click to dismiss (handled via on_dismiss on outer wrapper or backdrop)
        })
        .on_click(on_dismiss)
        .child(
            // Menu container card absolutely positioned near position
            div()
                .absolute()
                .left(position.x)
                .top(position.y)
                .w(px(220.0))
                .bg(theme::surface_low())
                .border_1()
                .border_color(theme::border_subtle())
                .rounded(theme::radius_md())
                .shadow_lg()
                .flex()
                .flex_col()
                .p_1()
                .on_click(|event, _, _| {
                    // Prevent click inside menu from bubbling up to backdrop dismiss
                    event.stop_propagation();
                })
                .child(context_menu_item(
                    "context-menu-copy",
                    copy_label,
                    on_copy,
                ))
                .child(context_menu_item(
                    "context-menu-quote",
                    quote_label,
                    on_quote,
                )),
        )
}

fn context_menu_item<F>(
    id: &'static str,
    label: &str,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .px_3()
        .py_2()
        .rounded(theme::radius_md())
        .hover(|s| s.bg(theme::surface_med()))
        .text_color(theme::text_primary())
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .on_click(on_click)
        .child(label.to_string())
}
