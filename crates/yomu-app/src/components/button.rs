use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div,
};

use crate::assets::{ICON_ARROW_LEFT, icon};
use crate::theme;

/// Visual style variants for [`action_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// High-emphasis accent button.
    Primary,
    /// Neutral surface button.
    Secondary,
}

/// Renders a reusable icon + label button with consistent padding, radius, and hover states.
pub fn action_button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    icon_path: &'static str,
    variant: ButtonVariant,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, hover_bg, fg) = match variant {
        ButtonVariant::Primary => (theme::accent(), theme::accent(), theme::text_on_accent()),
        ButtonVariant::Secondary => (
            theme::surface_med(),
            theme::surface_high(),
            theme::text_primary(),
        ),
    };

    let base = div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_2()
        .rounded(theme::radius_md())
        .bg(bg)
        .hover(move |s| s.bg(hover_bg))
        .text_color(fg)
        .text_sm()
        .on_click(on_click)
        .child(icon(icon_path, 14.0, fg))
        .child(label.into());

    match variant {
        ButtonVariant::Primary => base.font_weight(FontWeight::SEMIBOLD),
        ButtonVariant::Secondary => base,
    }
}

/// Renders a compact icon-only HUD button.
pub fn hud_icon_btn<F>(
    id: &'static str,
    icon_path: &'static str,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    div()
        .id(id)
        .cursor_pointer()
        .p_1p5()
        .rounded(theme::radius_md())
        .bg(theme::surface_med())
        .hover(|s| s.bg(theme::surface_high()))
        .on_click(on_click)
        .child(icon(icon_path, 14.0, theme::text_primary()))
}

/// Renders a compact pill HUD button with optional leading icon.
pub fn hud_pill_btn<F>(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    icon_path: Option<&'static str>,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let mut btn = div()
        .id(id)
        .cursor_pointer()
        .px_2()
        .py_1()
        .rounded(theme::radius_md())
        .bg(theme::surface_med())
        .hover(|s| s.bg(theme::surface_high()))
        .flex()
        .items_center()
        .gap_1()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(theme::text_primary())
        .on_click(on_click);
    if let Some(path) = icon_path {
        btn = btn.child(icon(path, 13.0, theme::text_primary()));
    }
    btn.child(label.into())
}

/// Renders the compact HUD back-to-library button.
pub fn hud_back_btn<F>(
    id: &'static str,
    label: &'static str,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    div()
        .id(id)
        .cursor_pointer()
        .px_2p5()
        .py_1()
        .rounded(theme::radius_md())
        .bg(theme::surface_med())
        .hover(|s| s.bg(theme::surface_high()))
        .flex()
        .items_center()
        .gap_1p5()
        .on_click(on_click)
        .child(icon(ICON_ARROW_LEFT, 14.0, theme::text_primary()))
        .child(
            div()
                .text_sm()
                .text_color(theme::text_primary())
                .child(label),
        )
}
