use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div,
};

use crate::assets::icon;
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
