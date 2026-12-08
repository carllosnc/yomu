//! Modal overlay for previewing and exporting quote card images.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, Task, Window, div, px, rgba,
};
use tracing::warn;
use yomu_core::{QuoteCardImage, QuoteCardInput, QuoteCardStyle, render_quote_card};
use yomu_shared::Strings;

use crate::actions::BackToLibrary;
use crate::assets::quote_fonts;
use crate::theme;
use crate::views::quote_modal_export::{
    absorb_reader_actions, card_to_render_image, default_export_dir, modal_btn, render_preview_box,
    render_status, style_pill, suggested_png_filename, write_card_png,
};

const SAVED_NOTICE_DURATION: Duration = Duration::from_secs(3);

/// Emitted when the user closes the quote preview modal.
#[derive(Debug, Clone, Copy)]
pub struct QuoteModalCloseEvent;

/// Modal view that previews a rendered quote card and exports it as PNG or clipboard image.
pub struct QuoteModal {
    input: QuoteCardInput,
    strings: Strings,
    card: Option<Arc<QuoteCardImage>>,
    preview: Option<Arc<RenderImage>>,
    rendering: bool,
    saving: bool,
    saved_notice: bool,
    error: Option<String>,
    render_generation: u64,
    saved_notice_task: Option<Task<()>>,
    focus_handle: FocusHandle,
    needs_focus: bool,
}

impl EventEmitter<QuoteModalCloseEvent> for QuoteModal {}

impl Focusable for QuoteModal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl QuoteModal {
    /// Creates a new [`QuoteModal`] and immediately starts rendering the initial card off-thread.
    pub fn new(input: QuoteCardInput, strings: Strings, cx: &mut Context<Self>) -> Self {
        let mut modal = Self {
            input,
            strings,
            card: None,
            preview: None,
            rendering: false,
            saving: false,
            saved_notice: false,
            error: None,
            render_generation: 0,
            saved_notice_task: None,
            focus_handle: cx.focus_handle(),
            needs_focus: true,
        };
        modal.start_render(cx);
        modal
    }

    /// Switches the card preset (`Light`, `Dark`, or `Sepia`) and re-renders off the UI thread.
    pub fn set_style(&mut self, style: QuoteCardStyle, cx: &mut Context<Self>) {
        if self.input.style == style && (self.preview.is_some() || self.rendering) {
            return;
        }
        self.input.style = style;
        self.saved_notice = false;
        self.saved_notice_task = None;
        self.start_render(cx);
        cx.notify();
    }

    /// Emits [`QuoteModalCloseEvent`] to dismiss the modal.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(QuoteModalCloseEvent);
    }

    #[cfg(test)]
    pub(super) fn input(&self) -> &QuoteCardInput {
        &self.input
    }

    fn start_render(&mut self, cx: &mut Context<Self>) {
        self.render_generation = self.render_generation.wrapping_add(1);
        let generation = self.render_generation;
        self.rendering = true;
        self.error = None;

        let input = self.input.clone();
        let (regular_font, bold_font) = quote_fonts();
        let executor = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            let result = executor
                .spawn(async move {
                    let card = render_quote_card(&input, regular_font, bold_font)
                        .map_err(|err| err.to_string())?;
                    let preview = card_to_render_image(&card)
                        .ok_or_else(|| "failed to build quote preview image".to_string())?;
                    Ok::<_, String>((Arc::new(card), preview))
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.render_generation != generation {
                    return;
                }
                view.rendering = false;
                match result {
                    Ok((card, preview)) => {
                        view.card = Some(card);
                        view.preview = Some(preview);
                        view.error = None;
                    }
                    Err(err) => {
                        warn!(error = %err, "Failed to render quote card");
                        view.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_png(&mut self, cx: &mut Context<Self>) {
        if self.rendering || self.saving {
            return;
        }
        let Some(card) = self.card.clone() else {
            return;
        };

        self.saving = true;
        self.error = None;
        self.saved_notice = false;
        self.saved_notice_task = None;
        cx.notify();

        let default_dir = default_export_dir();
        let suggested = suggested_png_filename(&self.input.book_title);
        let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));
        let executor = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            let chosen_path = match rx.await {
                Ok(Ok(Some(mut path))) => {
                    if path.extension().is_none() {
                        path.set_extension("png");
                    }
                    Some(path)
                }
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(err)) => {
                    let _ = this.update(cx, |view, cx| {
                        view.saving = false;
                        warn!(error = %err, "Failed to open PNG save dialog");
                        view.error = Some(err.to_string());
                        cx.notify();
                    });
                    return;
                }
            };

            let Some(path) = chosen_path else {
                let _ = this.update(cx, |view, cx| {
                    view.saving = false;
                    cx.notify();
                });
                return;
            };

            let write_res = executor
                .spawn(async move { write_card_png(&card, &path) })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.saving = false;
                match write_res {
                    Ok(()) => {
                        view.error = None;
                        view.show_saved_notice(cx);
                    }
                    Err(err) => {
                        warn!(error = %err, "Failed to export quote card PNG");
                        view.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn copy_image(&mut self, cx: &mut Context<Self>) {
        if self.rendering {
            return;
        }
        let Some(card) = self.card.clone() else {
            return;
        };
        let executor = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            let encoded = executor
                .spawn(async move { card.encode_png().map_err(|err| err.to_string()) })
                .await;

            let _ = this.update(cx, |view, cx| {
                match encoded {
                    Ok(png_bytes) => {
                        let clip_img = gpui::Image::from_bytes(gpui::ImageFormat::Png, png_bytes);
                        cx.write_to_clipboard(ClipboardItem::new_image(&clip_img));
                        view.error = None;
                    }
                    Err(err) => {
                        warn!(error = %err, "Failed to encode quote card for clipboard");
                        view.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show_saved_notice(&mut self, cx: &mut Context<Self>) {
        self.saved_notice = true;
        let executor = cx.background_executor().clone();
        self.saved_notice_task = Some(cx.spawn(async move |this, cx| {
            executor.timer(SAVED_NOTICE_DURATION).await;
            let _ = this.update(cx, |view, cx| {
                view.saved_notice = false;
                view.saved_notice_task = None;
                cx.notify();
            });
        }));
    }
}

impl Render for QuoteModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.needs_focus {
            self.needs_focus = false;
            self.focus_handle.focus(window);
        }

        let s = self.strings;
        let ready = self.card.is_some() && !self.rendering;
        let can_save = ready && !self.saving;

        let header = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text_primary())
                    .child(s.quote_card_title),
            )
            .child(modal_btn(
                "quote-modal-close",
                s.close_label,
                false,
                true,
                cx.listener(|this, _, _, cx| this.close(cx)),
            ));

        let preset_items = [
            (
                "quote-style-light",
                s.quote_style_light,
                QuoteCardStyle::Light,
            ),
            ("quote-style-dark", s.quote_style_dark, QuoteCardStyle::Dark),
            (
                "quote-style-sepia",
                s.quote_style_sepia,
                QuoteCardStyle::Sepia,
            ),
        ];
        let mut preset_pills = Vec::with_capacity(preset_items.len());
        for (id, label, style) in preset_items {
            preset_pills.push(style_pill(id, label, style, self.input.style == style, cx));
        }
        let presets = div()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .children(preset_pills);

        let status_el = render_status(self.saved_notice, s.quote_saved, self.error.as_deref());
        let footer = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().flex_1().min_w_0().child(status_el))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(modal_btn(
                        "quote-copy-image",
                        s.copy_image,
                        false,
                        ready,
                        cx.listener(|this, _, _, cx| this.copy_image(cx)),
                    ))
                    .child(modal_btn(
                        "quote-save-png",
                        s.save_png,
                        true,
                        can_save,
                        cx.listener(|this, _, _, cx| this.save_png(cx)),
                    )),
            );

        let card = div()
            .id("quote-modal-card")
            .w(px(460.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .p_5()
            .rounded(theme::radius_lg())
            .bg(theme::surface_low())
            .border_1()
            .border_color(theme::border_subtle())
            .shadow_lg()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .occlude()
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .child(header)
            .child(presets)
            .child(render_preview_box(
                self.preview.clone(),
                self.error.as_deref(),
                window.viewport_size(),
            ))
            .child(footer);

        absorb_reader_actions(
            div()
                .id("quote-modal-backdrop")
                .track_focus(&self.focus_handle)
                .absolute()
                .inset_0()
                .bg(rgba(0x000000b8))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.close(cx);
                    }),
                )
                .on_action(cx.listener(|this, _: &BackToLibrary, _, cx| this.close(cx)))
                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.close(cx);
                    }
                }))
                .child(card),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};
    use std::sync::atomic::{AtomicBool, Ordering};
    use yomu_core::{Language, QuoteLocation};

    fn sample_input() -> QuoteCardInput {
        QuoteCardInput {
            quote: "Simplicity is prerequisite for reliability.".to_string(),
            book_title: "Notes on Structured Programming".to_string(),
            author: Some("Edsger W. Dijkstra".to_string()),
            location: QuoteLocation {
                page: Some(42),
                chapter: None,
                page_label: "Page".to_string(),
                chapter_label: "Chapter".to_string(),
            },
            style: QuoteCardStyle::Dark,
        }
    }

    #[gpui::test]
    fn quote_modal_renders_switches_presets_and_emits_close(cx: &mut TestAppContext) {
        let strings = Strings::for_language(Language::En);
        let modal = cx.new(|cx| QuoteModal::new(sample_input(), strings, cx));
        let closed = Arc::new(AtomicBool::new(false));
        let closed_ref = closed.clone();

        cx.update(|cx| {
            cx.subscribe(&modal, move |_, _: &QuoteModalCloseEvent, _| {
                closed_ref.store(true, Ordering::SeqCst);
            })
            .detach();
        });

        cx.run_until_parked();

        modal.read_with(cx, |view, _| {
            assert!(view.card.is_some());
            assert!(view.preview.is_some());
            assert!(!view.rendering);
            assert_eq!(view.input.style, QuoteCardStyle::Dark);
        });

        modal.update(cx, |view, cx| view.set_style(QuoteCardStyle::Sepia, cx));
        cx.run_until_parked();

        modal.read_with(cx, |view, _| {
            assert_eq!(view.input.style, QuoteCardStyle::Sepia);
            assert!(view.card.is_some());
            assert!(view.preview.is_some());
        });

        modal.update(cx, |view, cx| view.close(cx));
        assert!(closed.load(Ordering::SeqCst));
    }

    #[gpui::test]
    fn quote_modal_initializes_in_window(cx: &mut TestAppContext) {
        let strings = Strings::for_language(Language::Pt);
        let window = cx.add_window(|_, cx| QuoteModal::new(sample_input(), strings, cx));
        cx.run_until_parked();

        window
            .read_with(cx, |view, _| {
                assert!(view.card.is_some());
                assert!(view.preview.is_some());
                assert!(!view.needs_focus);
            })
            .expect("window readable");
    }

    #[gpui::test]
    fn quote_modal_skips_export_while_rendering(cx: &mut TestAppContext) {
        let strings = Strings::for_language(Language::En);
        let modal = cx.new(|cx| QuoteModal::new(sample_input(), strings, cx));

        modal.read_with(cx, |view, _| {
            assert!(view.rendering);
        });

        modal.update(cx, |view, cx| {
            view.save_png(cx);
            assert!(!view.saving);
            view.copy_image(cx);
        });

        cx.run_until_parked();
        modal.read_with(cx, |view, _| {
            assert!(!view.rendering);
            assert!(view.card.is_some());
        });
    }
}
