use std::ops::Range;

use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla, rgba};
use yomu_core::{InlineStyleKind, TextSpan};

pub(super) fn find_italic_quote_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut open: Option<(usize, char)> = None;
    let mut prev_char: Option<char> = None;

    for (idx, ch) in text.char_indices() {
        match (open, ch) {
            (None, '“') => open = Some((idx, '”')),
            (None, '«') => open = Some((idx, '»')),
            (None, '"') if prev_char.is_none_or(|c| c.is_whitespace() || "([—–-".contains(c)) =>
            {
                open = Some((idx, '"'));
            }
            (Some((start, expected_close)), c) if c == expected_close => {
                let end = idx + c.len_utf8();
                if end > start + c.len_utf8() {
                    ranges.push(start..end);
                }
                open = None;
            }
            _ => {}
        }
        prev_char = Some(ch);
    }
    ranges
}

pub(super) fn find_url_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut i = 0;

    while i < text.len() {
        let rest = &text[i..];
        let prev = text[..i].chars().next_back();
        let prefix_len = if starts_with_ignore_ascii_case(rest, "https://")
            && prev.is_none_or(|c| !c.is_alphanumeric())
        {
            Some(8)
        } else if starts_with_ignore_ascii_case(rest, "http://")
            && prev.is_none_or(|c| !c.is_alphanumeric())
        {
            Some(7)
        } else if starts_with_ignore_ascii_case(rest, "www.")
            && prev.is_none_or(|c| !c.is_alphanumeric() && c != '.' && c != '/')
        {
            Some(4)
        } else {
            None
        };

        if let Some(plen) = prefix_len {
            let mut end = i + plen;
            for (offset, ch) in text[end..].char_indices() {
                if ch.is_whitespace() || "<>\"'“”«»[]".contains(ch) {
                    break;
                }
                end = i + plen + offset + ch.len_utf8();
            }

            let trimmed_end = i + trim_trailing_url_punct(&text[i..end]);
            let candidate = &text[i..trimmed_end];
            if is_valid_url_candidate(candidate, plen) {
                ranges.push(i..trimmed_end);
                i = trimmed_end;
                continue;
            }
        }

        if let Some(ch) = rest.chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    ranges
}

fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn trim_trailing_url_punct(s: &str) -> usize {
    let mut end = s.len();
    loop {
        let slice = &s[..end];
        let Some(last) = slice.chars().next_back() else {
            break;
        };
        let should_trim = if ".,;:!?".contains(last) {
            true
        } else if last == ')' {
            let open = slice.bytes().filter(|&b| b == b'(').count();
            let close = slice.bytes().filter(|&b| b == b')').count();
            close > open
        } else {
            false
        };
        if should_trim {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn is_valid_url_candidate(candidate: &str, prefix_len: usize) -> bool {
    let Some(body) = candidate.get(prefix_len..) else {
        return false;
    };
    if body.is_empty() || body.starts_with('.') || body.starts_with('/') {
        return false;
    }
    if prefix_len == 4 {
        let host = body.split(['/', '?', '#']).next().unwrap_or("");
        let mut parts = host.split('.');
        let first = parts.next().unwrap_or("");
        let second = parts.next().unwrap_or("");
        !first.is_empty()
            && first.chars().any(char::is_alphanumeric)
            && !second.is_empty()
            && second.chars().any(char::is_alphanumeric)
    } else {
        body.chars().any(char::is_alphanumeric)
    }
}

pub(super) fn merge_styled_highlights(
    html_spans: &[TextSpan],
    italic_ranges: &[Range<usize>],
    url_ranges: &[Range<usize>],
    sel_range: Option<Range<usize>>,
    link_color: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if html_spans.is_empty()
        && italic_ranges.is_empty()
        && url_ranges.is_empty()
        && sel_range.is_none()
    {
        return Vec::new();
    }
    let mut points = Vec::with_capacity(
        html_spans.len() * 2 + italic_ranges.len() * 2 + url_ranges.len() * 2 + 2,
    );
    for s in html_spans {
        points.push(s.start);
        points.push(s.end);
    }
    for r in italic_ranges {
        points.push(r.start);
        points.push(r.end);
    }
    for r in url_ranges {
        points.push(r.start);
        points.push(r.end);
    }
    if let Some(ref sel) = sel_range
        && sel.start < sel.end
    {
        points.push(sel.start);
        points.push(sel.end);
    }
    points.sort_unstable();
    points.dedup();

    let mut out = Vec::new();
    for win in points.windows(2) {
        let (a, b) = (win[0], win[1]);
        if a >= b {
            continue;
        }
        let html_bold = html_spans.iter().any(|s| {
            s.start <= a
                && b <= s.end
                && matches!(
                    s.style,
                    InlineStyleKind::Bold
                        | InlineStyleKind::BoldItalic
                        | InlineStyleKind::LinkBold
                        | InlineStyleKind::LinkBoldItalic
                )
        });
        let html_italic = html_spans.iter().any(|s| {
            s.start <= a
                && b <= s.end
                && matches!(
                    s.style,
                    InlineStyleKind::Italic
                        | InlineStyleKind::BoldItalic
                        | InlineStyleKind::LinkItalic
                        | InlineStyleKind::LinkBoldItalic
                )
        });
        let html_link = html_spans.iter().any(|s| {
            s.start <= a
                && b <= s.end
                && matches!(
                    s.style,
                    InlineStyleKind::Link
                        | InlineStyleKind::LinkItalic
                        | InlineStyleKind::LinkBold
                        | InlineStyleKind::LinkBoldItalic
                )
        });
        let quote_italic = italic_ranges.iter().any(|r| r.start <= a && b <= r.end);
        let url_link = url_ranges.iter().any(|r| r.start <= a && b <= r.end);
        let is_italic = html_italic || quote_italic;
        let is_link = html_link || url_link;
        let is_sel = sel_range
            .as_ref()
            .is_some_and(|r| r.start <= a && b <= r.end);
        if html_bold || is_italic || is_link || is_sel {
            out.push((
                a..b,
                HighlightStyle {
                    color: is_link.then_some(link_color),
                    font_weight: html_bold.then_some(FontWeight::BOLD),
                    font_style: is_italic.then_some(FontStyle::Italic),
                    background_color: is_sel.then(|| rgba(0x3b82f648).into()),
                    ..Default::default()
                },
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ReaderColors;
    use yomu_core::InlineStyleKind;
    use yomu_shared::ReaderTheme;

    fn test_link_color() -> Hsla {
        ReaderColors::for_theme(ReaderTheme::Dark).link
    }

    #[test]
    fn detects_smart_guillemet_and_balanced_ascii_quotes() {
        let s = "Ele disse “vamos tentar apenas uma vez” e «oi» e \"sim\".";
        let ranges = find_italic_quote_ranges(s);
        let slices: Vec<&str> = ranges.iter().map(|r| &s[r.clone()]).collect();
        assert_eq!(
            slices,
            vec!["“vamos tentar apenas uma vez”", "«oi»", "\"sim\""]
        );
    }

    #[test]
    fn detects_urls_and_strips_surrounding_punctuation() {
        let s = "Corporate Creations (www.corporatecreations.com), Lulu (www.fourhourblog.com/lulu) e https://en.wikipedia.org/wiki/Rust_(programming_language). Visite http://example.com! Não www..";
        let ranges = find_url_ranges(s);
        let slices: Vec<&str> = ranges.iter().map(|r| &s[r.clone()]).collect();
        assert_eq!(
            slices,
            vec![
                "www.corporatecreations.com",
                "www.fourhourblog.com/lulu",
                "https://en.wikipedia.org/wiki/Rust_(programming_language)",
                "http://example.com",
            ]
        );
    }

    #[test]
    fn merges_overlapping_italic_and_selection_without_overlap() {
        let s = "Antes “vamos tentar” depois.";
        let italic = find_italic_quote_ranges(s);
        let q_start = s.find('“').expect("quote");
        let merged =
            merge_styled_highlights(&[], &italic, &[], Some(0..q_start + 8), test_link_color());
        assert!(merged.windows(2).all(|w| w[0].0.end <= w[1].0.start));
        assert_eq!(merged.len(), 3);
        assert!(merged[0].1.background_color.is_some());
        assert_eq!(merged[0].1.font_style, None);
        assert!(merged[1].1.background_color.is_some());
        assert_eq!(merged[1].1.font_style, Some(FontStyle::Italic));
        assert!(merged[2].1.background_color.is_none());
        assert_eq!(merged[2].1.font_style, Some(FontStyle::Italic));
    }

    #[test]
    fn merges_html_bold_and_italic_spans_with_selection() {
        let html_spans = vec![
            TextSpan {
                start: 0,
                end: 4,
                style: InlineStyleKind::Bold,
            },
            TextSpan {
                start: 5,
                end: 10,
                style: InlineStyleKind::BoldItalic,
            },
        ];
        let merged = merge_styled_highlights(&html_spans, &[], &[], Some(2..8), test_link_color());
        assert!(merged.windows(2).all(|w| w[0].0.end <= w[1].0.start));
        assert_eq!(merged[0].1.font_weight, Some(FontWeight::BOLD));
        assert_eq!(merged[0].1.background_color, None);
        assert_eq!(merged[1].1.font_weight, Some(FontWeight::BOLD));
        assert!(merged[1].1.background_color.is_some());
        assert_eq!(merged[2].0, 4..5);
        assert_eq!(merged[2].1.font_style, None);
        assert!(merged[2].1.background_color.is_some());
        assert_eq!(merged[3].0, 5..8);
        assert_eq!(merged[3].1.font_weight, Some(FontWeight::BOLD));
        assert_eq!(merged[3].1.font_style, Some(FontStyle::Italic));
        assert!(merged[3].1.background_color.is_some());
        assert_eq!(merged[4].0, 8..10);
        assert_eq!(merged[4].1.font_weight, Some(FontWeight::BOLD));
        assert_eq!(merged[4].1.font_style, Some(FontStyle::Italic));
        assert!(merged[4].1.background_color.is_none());
    }

    #[test]
    fn applies_theme_link_color_to_html_links_and_plain_urls() {
        for theme in [ReaderTheme::Dark, ReaderTheme::Light, ReaderTheme::Sepia] {
            let link_color = ReaderColors::for_theme(theme).link;
            let html_spans = vec![TextSpan {
                start: 0,
                end: 4,
                style: InlineStyleKind::LinkBold,
            }];
            let url_range = 10..25;
            let merged = merge_styled_highlights(
                &html_spans,
                &[],
                std::slice::from_ref(&url_range),
                None,
                link_color,
            );
            assert_eq!(merged.len(), 2);
            assert_eq!(merged[0].1.color, Some(link_color));
            assert_eq!(merged[0].1.font_weight, Some(FontWeight::BOLD));
            assert_eq!(merged[1].1.color, Some(link_color));
            assert_eq!(merged[1].1.font_weight, None);
        }
    }
}
