use super::*;

const REGULAR_FONT: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
const BOLD_FONT: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Bold.ttf");

fn sample_location() -> QuoteLocation {
    QuoteLocation {
        page: Some(42),
        chapter: Some("3 — The Crossroads".to_string()),
        page_label: "Page".to_string(),
        chapter_label: "Chapter".to_string(),
    }
}

#[test]
fn renders_light_dark_sepia_cards_and_encodes_png() {
    for style in [
        QuoteCardStyle::Light,
        QuoteCardStyle::Dark,
        QuoteCardStyle::Sepia,
    ] {
        let input = QuoteCardInput {
            quote: "Not all those who wander are lost.".to_string(),
            book_title: "The Fellowship of the Ring".to_string(),
            author: Some("J.R.R. Tolkien".to_string()),
            location: sample_location(),
            style,
        };

        let card = render_quote_card(&input, REGULAR_FONT, BOLD_FONT)
            .expect("render_quote_card should succeed");
        assert_eq!(card.width, 1080);
        assert_eq!(card.height, 1350);
        assert_eq!(card.rgba.len(), 1080 * 1350 * 4);
        let first_px = &card.rgba[..4];
        assert!(
            card.rgba.as_chunks::<4>().0.iter().any(|px| px != first_px),
            "rendered card should have non-uniform pixels"
        );

        let png = card.encode_png().expect("encode_png should succeed");
        assert!(png.len() > 8);
        assert_eq!(&png[..4], &[137, 80, 78, 71]);
    }
}

#[test]
fn rejects_empty_or_whitespace_quote() {
    for empty in ["", "   \n\t "] {
        let input = QuoteCardInput {
            quote: empty.to_string(),
            book_title: "Book".to_string(),
            author: None,
            location: QuoteLocation::default(),
            style: QuoteCardStyle::Dark,
        };

        let result = render_quote_card(&input, REGULAR_FONT, BOLD_FONT);
        assert!(result.is_err(), "expected Err for quote {empty:?}");
    }
}

#[test]
fn handles_long_quote_and_unbroken_word_without_panic() {
    let long_quote = "Reading illuminates the quiet corners of the mind. ".repeat(40);
    let unbroken = "A".repeat(120);
    let combined = format!("{long_quote}{unbroken}");
    assert!(combined.len() >= 2000);

    let input = QuoteCardInput {
        quote: combined,
        book_title: "A Very Long Book Title That Should Also Wrap Gracefully".to_string(),
        author: Some("Author Name".to_string()),
        location: sample_location(),
        style: QuoteCardStyle::Light,
    };

    let card = render_quote_card(&input, REGULAR_FONT, BOLD_FONT)
        .expect("long quote should render without panic");
    assert_eq!(card.width, 1080);
    assert_eq!(card.height, 1350);
    assert_eq!(card.rgba.len(), 1080 * 1350 * 4);
}

#[test]
fn handles_utf8_accents_and_missing_metadata() {
    let input = QuoteCardInput {
        quote: "A leitura é uma fonte inesgotável de descobertas — e café.".to_string(),
        book_title: "Cadernos de Leitura".to_string(),
        author: None,
        location: QuoteLocation {
            page: None,
            chapter: None,
            page_label: "Página".to_string(),
            chapter_label: "Capítulo".to_string(),
        },
        style: QuoteCardStyle::Sepia,
    };

    let card = render_quote_card(&input, REGULAR_FONT, BOLD_FONT)
        .expect("UTF-8 accented quote with missing metadata should succeed");
    assert_eq!(card.width, 1080);
    assert_eq!(card.height, 1350);

    assert_eq!(
        format_location(&QuoteLocation {
            page: None,
            chapter: None,
            page_label: "Page".to_string(),
            chapter_label: "Chapter".to_string(),
        }),
        None
    );
    assert_eq!(
        format_location(&QuoteLocation {
            page: Some(42),
            chapter: None,
            page_label: "Page".to_string(),
            chapter_label: "Chapter".to_string(),
        })
        .as_deref(),
        Some("Page 42")
    );
    assert_eq!(
        format_location(&QuoteLocation {
            page: None,
            chapter: Some("3 — Title".to_string()),
            page_label: "Page".to_string(),
            chapter_label: "Chapter".to_string(),
        })
        .as_deref(),
        Some("Chapter 3 — Title")
    );
    assert_eq!(
        format_location(&QuoteLocation {
            page: Some(42),
            chapter: Some("3 — Title".to_string()),
            page_label: "Page".to_string(),
            chapter_label: "Chapter".to_string(),
        })
        .as_deref(),
        Some("Page 42 • Chapter 3 — Title")
    );
    assert_eq!(
        format_location(&QuoteLocation {
            page: Some(42),
            chapter: Some("   ".to_string()),
            page_label: "Page".to_string(),
            chapter_label: "Chapter".to_string(),
        })
        .as_deref(),
        Some("Page 42")
    );
}

#[test]
fn reflows_single_line_breaks_and_keeps_paragraph_breaks() {
    let font = FontRef::try_from_slice(REGULAR_FONT).expect("regular font");
    let (_, lines) = raster::layout_quote_lines(
        &font,
        "Hello\nworld from\nPDF\n\nSecond paragraph",
        900.0,
        900.0,
    );
    assert_eq!(lines, vec!["Hello world from PDF", "", "Second paragraph"]);
}
