//! Reusable floating context menu component for selection actions (Copy, Generate Quote Image, etc.).

use gpui::{
    App, ClickEvent, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Point, SharedString, Size, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::assets::icon;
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

/// Click callback type for [`PopupMenuItem`].
pub type MenuClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Actionable item rendered by [`popup_menu`].
pub struct PopupMenuItem {
    /// Unique element identifier for the menu row.
    pub id: &'static str,
    /// Display label for the menu item.
    pub label: SharedString,
    /// Optional leading SVG icon path.
    pub icon: Option<&'static str>,
    /// Click handler invoked when the item is selected.
    pub on_click: MenuClickHandler,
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
    viewport_size: Size<Pixels>,
    copy_label: &str,
    quote_label: &str,
    on_copy: FCopy,
    on_quote: FQuote,
    on_dismiss: FDismiss,
) -> impl IntoElement
where
    FCopy: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    FQuote: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    FDismiss: Fn(&mut Window, &mut App) + 'static,
{
    popup_menu(
        position,
        viewport_size,
        vec![
            PopupMenuItem {
                id: "context-menu-copy",
                label: copy_label.to_string().into(),
                icon: None,
                on_click: Box::new(on_copy),
            },
            PopupMenuItem {
                id: "context-menu-quote",
                label: quote_label.to_string().into(),
                icon: None,
                on_click: Box::new(on_quote),
            },
        ],
        on_dismiss,
    )
}

/// Renders a generic floating popup menu with a full-window transparent backdrop.
pub fn popup_menu<FDismiss>(
    position: Point<Pixels>,
    viewport_size: Size<Pixels>,
    items: Vec<PopupMenuItem>,
    on_dismiss: FDismiss,
) -> impl IntoElement
where
    FDismiss: Fn(&mut Window, &mut App) + 'static,
{
    // Estimated menu dimensions for clamping
    let menu_width = px(220.0);
    let menu_height = px(12.0 + (items.len().max(1) as f32) * 38.0);

    let clamped_x = position.x.max(px(0.0));
    let x = if clamped_x + menu_width > viewport_size.width {
        if viewport_size.width > menu_width {
            viewport_size.width - menu_width
        } else {
            px(0.0)
        }
    } else {
        clamped_x
    };

    let clamped_y = position.y.max(px(0.0));
    let y = if clamped_y + menu_height > viewport_size.height {
        if viewport_size.height > menu_height {
            viewport_size.height - menu_height
        } else {
            px(0.0)
        }
    } else {
        clamped_y
    };

    let on_dismiss = std::rc::Rc::new(on_dismiss);
    let on_dismiss_left_rc = on_dismiss.clone();
    let on_dismiss_right_rc = on_dismiss.clone();

    let on_dismiss_left = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        cx.stop_propagation();
        on_dismiss_left_rc(window, cx);
    };

    let on_dismiss_right = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        cx.stop_propagation();
        on_dismiss_right_rc(window, cx);
    };

    // Full-window transparent backdrop capturing clicks to dismiss.
    div()
        .id("context-menu-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .bg(gpui::transparent_black())
        .occlude()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            on_dismiss_left(&ClickEvent::default(), window, cx);
        })
        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
            cx.stop_propagation();
            on_dismiss_right(&ClickEvent::default(), window, cx);
        })
        .child(
            // Menu container card absolutely positioned near position
            div()
                .id("context-menu-card")
                .absolute()
                .left(x)
                .top(y)
                .w(menu_width)
                .bg(theme::surface_low())
                .border_1()
                .border_color(theme::border_subtle())
                .rounded(theme::radius_md())
                .shadow_lg()
                .flex()
                .flex_col()
                .p_1()
                .occlude()
                .on_any_mouse_down(|_, _, cx| {
                    cx.stop_propagation();
                })
                .children(
                    items.into_iter().map(|item| {
                        context_menu_item(item.id, item.label, item.icon, item.on_click)
                    }),
                ),
        )
}

fn context_menu_item(
    id: &'static str,
    label: SharedString,
    icon_path: Option<&'static str>,
    on_click: MenuClickHandler,
) -> impl IntoElement {
    let mut row = div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(theme::radius_md())
        .hover(|s| s.bg(theme::surface_med()))
        .text_color(theme::text_primary())
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .on_click(move |ev, window, cx| on_click(ev, window, cx));

    if let Some(path) = icon_path {
        row = row.child(icon(path, 14.0, theme::text_secondary()));
    }

    row.child(label)
}
