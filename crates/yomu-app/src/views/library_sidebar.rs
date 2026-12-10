//! Redesigned Library sidebar with tactile active pills, item counts, and structured folders.

use std::path::Path;

use gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, SharedString, Size, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px, rgb, rgba,
};
use yomu_core::CategoryNode;

use crate::actions::ToggleLanguage;
use crate::assets::{
    ICON_BOOK, ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_FOLDER, ICON_FOLDER_PLUS,
    ICON_ROTATE_CCW, ICON_X, icon,
};
use crate::components::{PopupMenuItem, hud_compact_text_btn, hud_icon_btn, popup_menu};
use crate::theme::{self, ButtonState, ButtonTokens};
use crate::views::library::{
    FolderContextMenu, LibraryFilter, LibraryView, ReloadAllEvent, RemoveRootEvent,
};

/// Fixed width of the library sidebar in pixels.
pub(super) const SIDEBAR_WIDTH_PX: f32 = 304.0;
const TREE_INDENT_STEP_PX: f32 = 18.0;

impl LibraryView {
    /// Cycles the active sidebar folder filter (`All` and visible categories) by `step`.
    pub fn cycle_folder(&mut self, step: isize, cx: &mut Context<Self>) {
        let mut filters = vec![LibraryFilter::All];
        for root in &self.tree.roots {
            self.collect_visible_filters(root, &mut filters);
        }
        if filters.is_empty() {
            return;
        }
        let cur = filters.iter().position(|f| f == &self.filter).unwrap_or(0);
        let next = (cur as isize + step).rem_euclid(filters.len() as isize) as usize;
        self.set_filter(filters[next].clone());
        self.selected_index = None;
        self.smooth_scroll_to(0.0, cx);
        cx.notify();
    }

    fn collect_visible_filters(&self, node: &CategoryNode, out: &mut Vec<LibraryFilter>) {
        out.push(LibraryFilter::Category(node.path.clone()));
        if self.expanded.contains(&node.path) {
            for sub in &node.subcategories {
                self.collect_visible_filters(sub, out);
            }
        }
    }

    /// Renders the redesigned library sidebar (without bottom utility/continue-reading footer).
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = self.strings;
        let all_count = self.all_items_with_roots().len();

        let mut sidebar_categories = Vec::new();
        for root in &self.tree.roots {
            sidebar_categories.extend(self.render_category_node(root, &root.path, 0, cx));
        }

        div()
            .w(px(SIDEBAR_WIDTH_PX))
            .h_full()
            .flex_shrink_0()
            .bg(theme::surface_low())
            .border_r_1()
            .border_color(theme::border_subtle())
            .p_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .mb_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child(s.library_title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .when(!self.tree.roots.is_empty(), |row| {
                                row.child(hud_icon_btn(
                                    "reload-all-folders-btn",
                                    ICON_ROTATE_CCW,
                                    cx.listener(|_, _, _, cx| {
                                        cx.emit(ReloadAllEvent);
                                    }),
                                ))
                            })
                            .child(hud_compact_text_btn(
                                "toggle-language-btn",
                                s.lang_code,
                                |_, window, cx| {
                                    window.dispatch_action(Box::new(ToggleLanguage), cx);
                                },
                            ))
                            .child(hud_icon_btn(
                                "add-folder-btn",
                                ICON_FOLDER_PLUS,
                                cx.listener(|this, _, _, cx| this.prompt_add_folder(cx)),
                            )),
                    ),
            )
            .child(div().flex().flex_col().gap_1p5().child(nav_filter_row(
                "filter-all",
                s.all_items,
                ICON_BOOK,
                all_count,
                self.filter == LibraryFilter::All,
                cx.listener(|this, _, _, cx| {
                    this.set_filter(LibraryFilter::All);
                    this.selected_index = None;
                    cx.notify();
                }),
            )))
            .when(!self.tree.roots.is_empty(), |col| {
                col.child(div().h(px(1.0)).mx_1().bg(theme::border_subtle()))
                    .child(
                        div()
                            .px_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_muted())
                            .child(s.folders_label),
                    )
            })
            .child(
                div()
                    .id("sidebar-tree")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_0()
                    .children(sidebar_categories),
            )
            .into_any_element()
    }

    fn render_category_node(
        &self,
        node: &CategoryNode,
        root_path: &Path,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let is_selected = self.filter == LibraryFilter::Category(node.path.clone());
        let is_expanded = self.expanded.contains(&node.path);
        let has_children = !node.subcategories.is_empty();
        let path_for_select = node.path.clone();
        let path_for_toggle = node.path.clone();
        let root_for_menu = root_path.to_path_buf();
        let name: SharedString = node.name.clone().into();
        let item_count = count_node_items(node);

        let tokens = ButtonTokens::for_state(ButtonState::Selected);
        let icon_color = if is_selected {
            tokens.icon_fg
        } else {
            theme::text_secondary()
        };

        let chevron_slot = if has_children {
            let icon_name = if is_expanded {
                ICON_CHEVRON_DOWN
            } else {
                ICON_CHEVRON_RIGHT
            };
            let chevron_color = if is_expanded {
                theme::text_primary()
            } else {
                theme::text_muted()
            };
            div()
                .id(SharedString::from(format!("chev-{}", node.path.display())))
                .w(px(16.0))
                .h(px(16.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|st| st.bg(rgba(0xffffff14)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if this.expanded.contains(&path_for_toggle) {
                        this.expanded.remove(&path_for_toggle);
                    } else {
                        this.expanded.insert(path_for_toggle.clone());
                    }
                    cx.notify();
                }))
                .child(icon(icon_name, 13.0, chevron_color))
                .into_any_element()
        } else {
            div()
                .w(px(16.0))
                .h(px(16.0))
                .flex_shrink_0()
                .into_any_element()
        };

        let leading = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .child(chevron_slot)
            .child(icon(ICON_FOLDER, 14.0, icon_color))
            .into_any_element();

        let row_pill = sidebar_row(
            SharedString::from(format!("cat-{}", node.path.display())),
            is_selected,
            px(6.0),
            leading,
            name,
            item_count,
            cx.listener(move |this, _, _, cx| {
                this.set_filter(LibraryFilter::Category(path_for_select.clone()));
                this.selected_index = None;
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.folder_context_menu = Some(FolderContextMenu {
                    position: ev.position,
                    root_path: root_for_menu.clone(),
                    is_root: depth == 0,
                });
                cx.notify();
            }),
        );

        let mut row_container = div().w_full().min_w_0().flex();
        for _ in 0..depth {
            row_container = row_container.child(
                div()
                    .w(px(TREE_INDENT_STEP_PX))
                    .h_full()
                    .flex_shrink_0()
                    .pl(px(13.0))
                    .child(div().w(px(1.0)).h_full().bg(rgba(0xffffff16))),
            );
        }
        row_container = row_container.child(div().flex_1().min_w_0().py(px(1.5)).child(row_pill));

        rows.push(row_container.into_any_element());

        if is_expanded {
            for sub in &node.subcategories {
                rows.extend(self.render_category_node(sub, root_path, depth + 1, cx));
            }
        }
        rows
    }

    pub(super) fn render_folder_context_menu(
        &self,
        viewport_size: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.folder_context_menu.as_ref()?;
        let s = self.strings;
        let root_for_reload = menu.root_path.clone();
        let root_for_remove = menu.root_path.clone();

        let mut items = vec![PopupMenuItem {
            id: "folder-menu-reload",
            label: s.reload_folder.into(),
            icon: Some(ICON_ROTATE_CCW),
            on_click: Box::new(cx.listener(move |this, _, _, cx| {
                this.reload_root(root_for_reload.clone(), cx);
            })),
        }];

        if menu.is_root {
            items.push(PopupMenuItem {
                id: "folder-menu-remove",
                label: s.remove_folder.into(),
                icon: Some(ICON_X),
                on_click: Box::new(cx.listener(move |this, _, _, cx| {
                    this.folder_context_menu = None;
                    cx.emit(RemoveRootEvent {
                        root: root_for_remove.clone(),
                    });
                })),
            });
        }

        let dismiss = cx.listener(|this, _: &(), _, cx| {
            this.dismiss_context_menu(cx);
        });

        Some(
            popup_menu(menu.position, viewport_size, items, move |window, cx| {
                dismiss(&(), window, cx);
            })
            .into_any_element(),
        )
    }
}

fn nav_filter_row<F>(
    id: &'static str,
    label: &'static str,
    icon_name: &'static str,
    count: usize,
    selected: bool,
    on_click: F,
) -> AnyElement
where
    F: Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
{
    let icon_color = if selected {
        ButtonTokens::for_state(ButtonState::Selected).icon_fg
    } else {
        theme::text_secondary()
    };
    let leading = div()
        .flex()
        .items_center()
        .child(icon(icon_name, 14.0, icon_color))
        .into_any_element();
    sidebar_row(id, selected, px(12.0), leading, label, count, on_click).into_any_element()
}

fn sidebar_row<F>(
    id: impl Into<ElementId>,
    selected: bool,
    indent: Pixels,
    leading: AnyElement,
    label: impl Into<SharedString>,
    count: usize,
    on_click: F,
) -> gpui::Stateful<gpui::Div>
where
    F: Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
{
    let tokens = ButtonTokens::for_state(ButtonState::Selected);
    let label_str: SharedString = label.into();

    let badge = div()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded(px(9999.0))
        .text_xs()
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .bg(if selected {
            rgb(0x2c2c2c).into()
        } else {
            theme::surface_med()
        })
        .text_color(if selected {
            tokens.icon_fg
        } else {
            theme::text_muted()
        })
        .child(count.to_string());

    let face_inner = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .pl(indent)
        .pr_2()
        .py_1p5()
        .rounded(px(9999.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(leading)
                .child(
                    div()
                        .text_sm()
                        .font_weight(if selected {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected {
                            tokens.fg
                        } else {
                            theme::text_secondary()
                        })
                        .truncate()
                        .child(label_str),
                ),
        )
        .child(badge);

    if selected {
        div()
            .id(id)
            .cursor_pointer()
            .rounded(px(9999.0))
            .bg(tokens.lip)
            .pb(px(tokens.lip_px))
            .shadow_sm()
            .on_click(on_click)
            .child(
                face_inner
                    .bg(tokens.face)
                    .hover(|st| st.bg(tokens.hover_face)),
            )
    } else {
        face_inner
            .id(id)
            .cursor_pointer()
            .hover(|st| st.bg(theme::surface_med()))
            .on_click(on_click)
    }
}

fn count_node_items(node: &CategoryNode) -> usize {
    let sub_count: usize = node.subcategories.iter().map(count_node_items).sum();
    node.items.len() + sub_count
}
