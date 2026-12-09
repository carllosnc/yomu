use gpui::prelude::FluentBuilder;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Pixels, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::assets::{ICON_ARROW_LEFT, icon};
use crate::theme::{self, ButtonState, ButtonTokens};

/// Visual style variants for [`action_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// High-emphasis action button.
    Primary,
    /// Standard neutral surface button.
    Secondary,
}

/// Core standardized 3D tactile button builder used across all Yomu buttons.
#[allow(clippy::too_many_arguments)]
pub fn tactile_button<F>(
    id: impl Into<ElementId>,
    label: Option<gpui::SharedString>,
    icon_path: Option<&'static str>,
    icon_size: f32,
    icon_color: Option<Hsla>,
    state: ButtonState,
    radius: Pixels,
    px_pad: Pixels,
    py_pad: Pixels,
    weight: FontWeight,
    on_click: Option<F>,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let tokens = ButtonTokens::for_state(state);
    let enabled = state != ButtonState::Disabled;
    let resolved_icon_color = icon_color.unwrap_or(tokens.icon_fg);

    let mut face = div()
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .px(px_pad)
        .py(py_pad)
        .rounded(radius)
        .bg(tokens.face)
        .border_1()
        .border_color(tokens.border)
        .text_color(tokens.fg)
        .text_sm()
        .font_weight(weight)
        .when(enabled, |el| {
            el.hover(move |s| s.bg(tokens.hover_face).border_color(tokens.hover_border))
        });

    if let Some(path) = icon_path {
        face = face.child(icon(path, icon_size, resolved_icon_color));
    }
    if let Some(text) = label {
        face = face.child(text);
    }

    let lip = tokens.lip_px;
    let pressed_pt = (lip - 1.0).max(1.0);
    div()
        .id(id)
        .rounded(radius)
        .bg(tokens.lip)
        .pb(px(lip))
        .shadow_sm()
        .when(enabled, |el| {
            el.cursor_pointer()
                .active(move |s| s.pt(px(pressed_pt)).pb(px(1.0)))
        })
        .when_some(on_click, |el, handler| {
            el.when(enabled, |btn| btn.on_click(handler))
        })
        .child(face)
}

/// Renders a reusable icon + label button with standardized 3D styling.
pub fn action_button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    icon_path: &'static str,
    variant: ButtonVariant,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let weight = match variant {
        ButtonVariant::Primary => FontWeight::SEMIBOLD,
        ButtonVariant::Secondary => FontWeight::MEDIUM,
    };
    tactile_button(
        id,
        Some(label.into()),
        Some(icon_path),
        14.0,
        None,
        ButtonState::Default,
        px(9999.0),
        px(16.0),
        px(7.0),
        weight,
        Some(on_click),
    )
}

/// Renders a standardized 3D toggle pill button with dark-contrast active state.
pub fn toggle_pill_button<F>(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    icon_path: Option<&'static str>,
    active: bool,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let state = if active {
        ButtonState::Selected
    } else {
        ButtonState::Default
    };
    tactile_button(
        id,
        Some(label.into()),
        icon_path,
        14.0,
        None,
        state,
        px(9999.0),
        px(16.0),
        px(6.0),
        FontWeight::MEDIUM,
        Some(on_click),
    )
}

/// Renders a compact circular 3D icon-only button.
pub fn hud_icon_btn<F>(
    id: &'static str,
    icon_path: &'static str,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    tactile_button(
        id,
        None,
        Some(icon_path),
        14.0,
        None,
        ButtonState::Default,
        px(9999.0),
        px(8.0),
        px(8.0),
        FontWeight::MEDIUM,
        Some(on_click),
    )
}

/// Renders a compact circular 3D text button matching [`hud_icon_btn`] dimensions.
pub fn hud_compact_text_btn<F>(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let tokens = ButtonTokens::for_state(ButtonState::Default);
    let radius = px(9999.0);
    let lip = tokens.lip_px;
    let pressed_pt = (lip - 1.0).max(1.0);

    let face = div()
        .w(px(32.0))
        .h(px(32.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .bg(tokens.face)
        .border_1()
        .border_color(tokens.border)
        .text_color(tokens.fg)
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| s.bg(tokens.hover_face).border_color(tokens.hover_border))
        .child(label.into());

    div()
        .id(id)
        .rounded(radius)
        .bg(tokens.lip)
        .pb(px(lip))
        .shadow_sm()
        .cursor_pointer()
        .active(move |s| s.pt(px(pressed_pt)).pb(px(1.0)))
        .on_click(on_click)
        .child(face)
}

/// Renders a compact pill HUD button with optional leading icon and 3D styling.
pub fn hud_pill_btn<F>(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    icon_path: Option<&'static str>,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    hud_toggle_pill_btn(id, label, icon_path, false, on_click)
}

/// Renders a compact pill HUD toggle button whose selected state changes only the button face.
pub fn hud_toggle_pill_btn<F>(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    icon_path: Option<&'static str>,
    active: bool,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let state = if active {
        ButtonState::Selected
    } else {
        ButtonState::Default
    };
    tactile_button(
        id,
        Some(label.into()),
        icon_path,
        13.0,
        None,
        state,
        px(9999.0),
        px(12.0),
        px(5.0),
        FontWeight::MEDIUM,
        Some(on_click),
    )
}

/// Renders the compact HUD back-to-library button with standardized 3D styling.
pub fn hud_back_btn<F>(
    id: &'static str,
    label: &'static str,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    hud_pill_btn(id, label, Some(ICON_ARROW_LEFT), on_click)
}

/// Renders a subtle vertical separator between HUD control groups.
pub fn hud_divider() -> impl IntoElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .mx_1()
        .bg(theme::border_subtle())
}
