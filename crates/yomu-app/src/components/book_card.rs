//! Reusable library item card component.

use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use yomu_core::{LibraryItem, MediaFormat, MediaKind};
use yomu_shared::{ReadingPosition, ReadingProgress};

use crate::assets::{ICON_BOOK, ICON_COMIC, icon};
use crate::theme;

fn format_badge_style(format: MediaFormat) -> (&'static str, gpui::Hsla, gpui::Hsla, gpui::Hsla) {
    let (label, bg, border, fg) = match format {
        MediaFormat::Cbz => ("CBZ", 0x11202e, 0x223d56, 0x7db3e8),
        MediaFormat::Cbr => ("CBR", 0x291c12, 0x4d331f, 0xe0a26b),
        MediaFormat::Cb7 => ("CB7", 0x1d182b, 0x382d54, 0xb09be6),
        MediaFormat::Cbt => ("CBT", 0x112422, 0x224542, 0x6fc4ba),
        MediaFormat::ImageFolder => ("IMG", 0x142419, 0x274731, 0x7cc492),
        MediaFormat::Pdf => ("PDF", 0x291619, 0x4f272d, 0xe38a94),
        MediaFormat::Epub => ("EPUB", 0x262111, 0x473d1e, 0xd9be6c),
        MediaFormat::Mobi => ("MOBI", 0x162426, 0x2a454a, 0x76c7d1),
        MediaFormat::Txt => ("TXT", 0x1b1e24, 0x333944, 0x9aa5b5),
        MediaFormat::Md => ("MD", 0x171b2b, 0x2d3554, 0x8ca2e6),
    };
    (
        label,
        gpui::rgb(bg).into(),
        gpui::rgb(border).into(),
        gpui::rgb(fg).into(),
    )
}

const MAX_TITLE_CHARS: usize = 22;

fn truncate_title(title: &str) -> String {
    if title.chars().count() <= MAX_TITLE_CHARS {
        return title.to_string();
    }
    let prefix: String = title.chars().take(MAX_TITLE_CHARS).collect();
    format!("{}...", prefix.trim_end())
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

/// Target minimum width in pixels of each library book card.
pub const BOOK_CARD_WIDTH: f32 = 210.0;
/// Gap in pixels between cards in the library grid.
pub const BOOK_CARD_GAP: f32 = 16.0;
const COVER_ASPECT: f32 = 1.38;

/// Computes `(columns, card_width, cover_height)` so cards fill `avail_w` without trailing gaps.
pub fn responsive_grid_metrics(avail_w: f32) -> (usize, f32, f32) {
    let safe_w = avail_w.max(BOOK_CARD_WIDTH);
    let cols = ((safe_w + BOOK_CARD_GAP) / (BOOK_CARD_WIDTH + BOOK_CARD_GAP))
        .floor()
        .max(1.0) as usize;
    let total_gap = BOOK_CARD_GAP * (cols.saturating_sub(1) as f32);
    let card_w = ((safe_w - total_gap) / (cols as f32)).floor().max(160.0);
    let cover_h = (card_w * COVER_ASPECT).round();
    (cols, card_w, cover_h)
}

/// Renders a book/comic card with cover thumbnail, title, format badge, page count, and progress bar.
#[allow(clippy::too_many_arguments)]
pub fn book_card<T: Into<ElementId>, U: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    id: T,
    item: &LibraryItem,
    cover_path: Option<&Path>,
    progress: Option<&ReadingProgress>,
    page_count: Option<usize>,
    selected: bool,
    card_width: f32,
    cover_height: f32,
    on_click: U,
) -> impl IntoElement + use<T, U> {
    let (badge, badge_bg, badge_border, badge_fg) = format_badge_style(item.format);
    let placeholder_icon = match item.kind {
        MediaKind::Comic => ICON_COMIC,
        MediaKind::Book => ICON_BOOK,
    };
    let ratio = progress_ratio(progress);
    let title: SharedString = truncate_title(&item.title).into();

    let cover_el = if let Some(path) = cover_path {
        div()
            .w_full()
            .h(px(cover_height))
            .overflow_hidden()
            .bg(theme::surface_low())
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(path.to_path_buf())
                    .w_full()
                    .h_full()
                    .object_fit(ObjectFit::Contain),
            )
    } else {
        div()
            .w_full()
            .h(px(cover_height))
            .bg(theme::surface_low())
            .flex()
            .items_center()
            .justify_center()
            .child(icon(placeholder_icon, 40.0, theme::text_muted()))
    };

    div()
        .id(id)
        .cursor_pointer()
        .w(px(card_width))
        .p_2()
        .border_1()
        .border_color(if selected {
            gpui::rgb(0xffffff)
        } else {
            gpui::rgb(0x333333)
        })
        .bg(if selected {
            theme::surface_high()
        } else {
            theme::surface_med()
        })
        .hover(|s| {
            s.bg(theme::surface_high())
                .border_color(gpui::rgb(0x4a4a4a))
        })
        .flex()
        .flex_col()
        .gap_2()
        .on_click(on_click)
        .child(cover_el)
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
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(badge_border)
                        .bg(badge_bg)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(badge_fg)
                        .child(badge),
                )
                .when_some(page_count, |row, count| {
                    let label = if count == 1 {
                        "1 page".to_string()
                    } else {
                        format!("{count} pages")
                    };
                    row.child(
                        div()
                            .text_xs()
                            .text_color(theme::text_secondary())
                            .child(label),
                    )
                }),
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

#[cfg(test)]
mod tests {
    use super::truncate_title;

    #[test]
    fn truncate_title_keeps_short_titles_and_adds_ellipsis_to_long_titles() {
        assert_eq!(truncate_title("1780699678786-0"), "1780699678786-0");
        assert_eq!(
            truncate_title("AI Engineering by Chip Huyen"),
            "AI Engineering by Chip..."
        );
        assert_eq!(
            truncate_title("American Caper v01 - Red-Filled Blues"),
            "American Caper v01 - R..."
        );
    }
}
