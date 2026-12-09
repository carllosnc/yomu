use super::*;

#[test]
fn selects_range_within_single_block_and_across_blocks() {
    let mut sel = TextSelectionState::default();
    sel.set_plain_blocks(vec![
        "First paragraph here.".into(),
        "Second paragraph with café.".into(),
        "Third block.".into(),
    ]);

    // Single-block selection
    sel.begin_drag(0, 6);
    assert_eq!(sel.selected_text(), None);
    assert!(sel.update_drag(0, 15));
    sel.end_drag();
    assert_eq!(sel.selected_text().as_deref(), Some("paragraph"));
    assert!(sel.is_block_selected(0) && !sel.is_block_selected(1));

    // Forward multi-block selection across UTF-8 content
    sel.begin_drag(0, 6);
    assert!(sel.update_drag(1, "Second paragraph".len()));
    sel.end_drag();
    assert_eq!(
        sel.selected_text().as_deref(),
        Some("paragraph here.\n\nSecond paragraph")
    );
    assert!(sel.is_block_selected(0) && sel.is_block_selected(1) && !sel.is_block_selected(2));

    // Backward multi-block selection
    sel.begin_drag(2, 5);
    assert!(sel.update_drag(1, 7));
    sel.end_drag();
    assert_eq!(
        sel.selected_text().as_deref(),
        Some("paragraph with café.\n\nThird")
    );
    assert!(!sel.is_block_selected(0) && sel.is_block_selected(1) && sel.is_block_selected(2));
}

#[test]
fn clears_selection_on_chapter_reset_without_panic() {
    let mut sel = TextSelectionState::default();
    sel.set_plain_blocks(vec!["Alpha".to_string(), "Beta".to_string()]);
    sel.begin_drag(0, 1);
    sel.update_drag(1, 2);
    assert_eq!(sel.selected_text().as_deref(), Some("lpha\n\nBe"));

    // Clearing resets selection cleanly
    sel.clear();
    assert_eq!(sel.selected_text(), None);
    assert!(!sel.is_block_selected(0));
    assert_eq!(sel.block_highlight_range(99), None);

    // Out-of-bounds drag indices do not panic
    sel.begin_drag(42, 100);
    assert!(!sel.update_drag(43, 5));
    sel.end_drag();
    assert_eq!(sel.selected_text(), None);

    // Chapter reset with fewer blocks clears previous selection safely
    sel.begin_drag(0, 0);
    sel.update_drag(1, 4);
    sel.set_plain_blocks(vec!["Only one".to_string()]);
    assert_eq!(sel.selected_text(), None);
    assert_eq!(sel.block_highlight_range(1), None);
}

#[test]
fn set_blocks_skips_image_refs_and_selects_text_blocks() {
    let mut sel = TextSelectionState::default();
    sel.set_blocks(&[
        TextBlock::Heading {
            level: 1,
            text: "Title".into(),
        },
        TextBlock::ImageRef {
            href: "cover.png".into(),
            alt: "Cover".into(),
        },
        TextBlock::Quote("Quoted line.".into()),
    ]);

    sel.begin_drag(1, 0);
    assert_eq!(sel.selected_text(), None);

    sel.begin_drag(0, 0);
    assert!(sel.update_drag(2, 6));
    sel.end_drag();
    assert_eq!(sel.selected_text().as_deref(), Some("Title\n\nQuoted"));
    assert!(sel.is_block_selected(0));
    assert!(!sel.is_block_selected(1));
    assert!(sel.is_block_selected(2));
}
