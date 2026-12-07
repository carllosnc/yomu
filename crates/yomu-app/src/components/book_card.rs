//! Reusable library item card component.

use std::path::Path;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use yomu_core::{LibraryItem, MediaFormat, MediaKind};
use yomu_shared::{ReadingPosition, ReadingProgress};

use crate::assets::{ICON_BOOK, ICON_COMIC, icon};
use crate::theme;

fn format_badge(format: MediaFormat) -> &'static str {
    match format {
        MediaFormat::Cbz => "CBZ",
        MediaFormat::Cbr => "CBR",
        MediaFormat::Cb7 => "CB7",
        MediaFormat::Cbt => "CBT",
        MediaFormat::ImageFolder => "IMG",
        MediaFormat::Pdf => "PDF",
        MediaFormat::Epub => "EPUB",
        MediaFormat::Txt => "TXT",
        MediaFormat::Md => "MD",
    }
}

fn progress_ratio(progress: Option<&ReadingProgress>) -> f32 {
    let Some(p) = progress else {
        return 0.0;
    };
    if p.completed {
        return 1.0;
    }
    if p.total == 0 {
        return 0.0;
    }
    let current = match p.position {
        ReadingPosition::Page { page } => page + 1,
        ReadingPosition::Chapter { chapter_index, .. } => chapter_index + 1,
    };
    (current as f32 / p.total as f32).clamp(0.0, 1.0)
}

/// Renders a book/comic card with cover thumbnail, title, format badge, and progress bar.
pub fn book_card<T: Into<ElementId>, U: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    id: T,
    item: &LibraryItem,
    cover_path: Option<&Path>,
    progress: Option<&ReadingProgress>,
    on_click: U,
) -> impl IntoElement + use<T, U> {
    let badge = format_badge(item.format);
    let placeholder_icon = match item.kind {
        MediaKind::Comic => ICON_COMIC,
        MediaKind::Book => ICON_BOOK,
    };
    let ratio = progress_ratio(progress);
    let title: SharedString = item.title.clone().into();

    let cover_el = if let Some(path) = cover_path {
        div()
            .w_full()
            .h(px(210.0))
            .overflow_hidden()
            .rounded(theme::radius_md())
            .bg(theme::surface_med())
            .child(
                img(path.to_path_buf())
                    .w_full()
                    .h_full()
                    .object_fit(ObjectFit::Cover),
            )
    } else {
        div()
            .w_full()
            .h(px(210.0))
            .rounded(theme::radius_md())
            .bg(theme::surface_med())
            .flex()
            .items_center()
            .justify_center()
            .child(icon(placeholder_icon, 36.0, theme::text_muted()))
    };

    div()
        .id(id)
        .cursor_pointer()
        .w(px(156.0))
        .p_2()
        .rounded(theme::radius_lg())
        .bg(theme::surface_low())
        .border_1()
        .border_color(theme::border_subtle())
        .hover(|s| s.bg(theme::surface_med()))
        .flex()
        .flex_col()
        .gap_2()
        .on_click(on_click)
        .child(
            div().relative().child(cover_el).child(
                div()
                    .absolute()
                    .top_1p5()
                    .right_1p5()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(4.0))
                    .bg(theme::bg_oled_black())
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text_primary())
                    .child(badge),
            ),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_primary())
                .truncate()
                .child(title),
        )
        .child(
            div()
                .w_full()
                .h(px(3.0))
                .rounded(px(2.0))
                .bg(theme::surface_high())
                .overflow_hidden()
                .child(div().h_full().w(gpui::relative(ratio)).bg(theme::accent())),
        )
}
