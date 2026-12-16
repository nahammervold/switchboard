//! Top horizontal tab bar for terminal tabs inside the active workspace.

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::theme::Theme;
use crate::ui::main_window::{DragGhost, DraggedTab, RenamingTarget, SwitchboardWindow};
use crate::ui::tooltip::Tooltip;

/// Renders the horizontal tab bar for the active workspace.
pub fn render_tab_bar(app: &SwitchboardWindow, cx: &mut Context<SwitchboardWindow>) -> impl IntoElement {
    let active_ws = app.current_workspace();
    let tabs: Vec<_> = active_ws
        .map(|ws| {
            ws.tabs
                .iter()
                .filter_map(|&tid| app.tab_meta.get(&tid).map(|meta| (tid, meta.clone(), ws.active_tab == Some(tid))))
                .collect()
        })
        .unwrap_or_default();

    // When the sidebar is hidden on macOS, add left padding so the first control clears traffic lights.
    let left_pad = if cfg!(target_os = "macos") && !app.sidebar_visible {
        px(78.0)
    } else {
        px(10.0)
    };

    div()
        .id("terminal-tab-bar")
        .flex()
        .items_center()
        .w_full()
        .h(px(40.0))
        .flex_shrink_0()
        .pl(left_pad)
        .pr(px(10.0))
        .gap(px(4.0))
        .bg(Theme::chrome_bg())
        .border_b_1()
        .border_color(Theme::border())
        .child(
            // Sidebar toggle button (⌘B).
            div()
                .id("toggle-sidebar-btn")
                .flex()
                .items_center()
                .justify_center()
                .w(px(26.0))
                .h(px(26.0))
                .mr(px(4.0))
                .rounded(px(6.0))
                .text_xs()
                .text_color(Theme::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(Theme::surface_active()).text_color(Theme::text_primary()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _window, cx| {
                        this.sidebar_visible = !this.sidebar_visible;
                        cx.notify();
                    }),
                )
                .child(if app.sidebar_visible { "◧" } else { "☰" }),
        )
        .child(
            // Horizontal strip of terminal tabs.
            div()
                .id("tabs-strip")
                .flex()
                .items_center()
                .gap(px(4.0))
                .overflow_x_scroll()
                .children(tabs.into_iter().map(|(tab_id, meta, is_active)| {
                    let is_renaming = app.renaming == Some(RenamingTarget::Tab(tab_id));

                    div()
                        .id(ElementId::Name(format!("tab-item-{}", tab_id.0).into()))
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .h(px(28.0))
                        .max_w(px(210.0))
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .bg(if is_active {
                            Theme::surface_active()
                        } else {
                            Theme::chrome_bg()
                        })
                        .border_1()
                        .border_color(if is_active {
                            Theme::border()
                        } else {
                            Theme::chrome_bg()
                        })
                        .hover(|s| {
                            if is_active {
                                s
                            } else {
                                s.bg(Theme::surface_hover())
                            }
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                if event.click_count >= 2 {
                                    cx.stop_propagation();
                                    this.start_rename_tab(tab_id, window, cx);
                                } else if this.renaming != Some(RenamingTarget::Tab(tab_id)) {
                                    this.select_tab(tab_id, window, cx);
                                }
                            }),
                        )
                        .on_drag(
                            DraggedTab {
                                id: tab_id,
                                label: meta.title.clone(),
                            },
                            |dragged, _offset, _window, cx| {
                                cx.new(|_| DragGhost::new(dragged.label.clone()))
                            },
                        )
                        .drag_over::<DraggedTab>(|style, _, _, _| {
                            style.border_l_2().border_color(Theme::accent())
                        })
                        .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                            this.reorder_tab(dragged.id, tab_id, cx);
                        }))
                        .when(meta.has_unread_notification, |el| {
                            el.child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded(px(99.0))
                                    .flex_shrink_0()
                                    .bg(Theme::alert()),
                            )
                        })
                        .child(if is_renaming {
                            div()
                                .id("tab-rename-input")
                                .min_w(px(64.0))
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(Theme::terminal_bg())
                                .border_1()
                                .border_color(Theme::accent())
                                .text_xs()
                                .text_color(Theme::text_primary())
                                .track_focus(&app.rename_focus)
                                .on_key_down(cx.listener(SwitchboardWindow::handle_rename_key_down))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .child(
                                            div()
                                                .when(
                                                    app.rename_selected_all
                                                        && !app.rename_buffer.is_empty(),
                                                    |el| {
                                                        el.bg(Theme::selection_bg())
                                                            .rounded(px(2.0))
                                                            .px(px(2.0))
                                                    },
                                                )
                                                .child(app.rename_buffer.clone()),
                                        )
                                        .when(!app.rename_selected_all, |el| {
                                            el.text_color(Theme::accent()).child("|")
                                        }),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .text_xs()
                                .font_weight(if is_active {
                                    gpui::FontWeight::MEDIUM
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(if meta.exited {
                                    Theme::text_muted()
                                } else if is_active {
                                    Theme::text_primary()
                                } else {
                                    Theme::text_secondary()
                                })
                                .truncate()
                                .child(if meta.exited {
                                    format!("{} (exited)", meta.title)
                                } else {
                                    meta.title
                                })
                                .into_any_element()
                        })
                        .when_some(
                            meta.workflow.as_ref().filter(|wf| !wf.steps.is_empty()),
                            |el, wf| {
                                let (done, total) = wf.progress();
                                let complete = done == total;
                                el.child(
                                    div()
                                        .px(px(4.0))
                                        .py(px(1.0))
                                        .rounded(px(99.0))
                                        .bg(Theme::terminal_bg())
                                        .text_xs()
                                        .text_color(if complete {
                                            Theme::accent()
                                        } else {
                                            Theme::text_muted()
                                        })
                                        .flex_shrink_0()
                                        .child(format!("{done}/{total}")),
                                )
                            },
                        )
                        .child(
                            div()
                                .id(ElementId::Name(format!("tab-close-{}", tab_id.0).into()))
                                .px(px(3.0))
                                .rounded(px(4.0))
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .flex_shrink_0()
                                .hover(|s| s.text_color(Theme::danger()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.request_close_tab(tab_id, window, cx);
                                    }),
                                )
                                .child("×"),
                        )
                }))
                .child(
                    // "+ New Tab" button right next to the last tab (⌘T).
                    div()
                        .id("new-tab-btn")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(px(6.0))
                        .flex_shrink_0()
                        .text_sm()
                        .text_color(Theme::text_secondary())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_active()).text_color(Theme::text_primary()))
                        .tooltip(Tooltip::with_shortcut(
                            "New Tab",
                            crate::actions::shortcuts::NEW_TAB,
                        ))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.create_tab_in_active_workspace(window, cx);
                            }),
                        )
                        .child("+"),
                ),
        )
        .child(
            // Empty titlebar spacer to the right of tabs — dragging here moves the window.
            div()
                .id("tabbar-window-drag-area")
                .flex_1()
                .min_w(px(32.0))
                .h_full()
                .on_mouse_down(MouseButton::Left, |_, window, _| {
                    window.start_window_move();
                }),
        )
        .child(
            // Command Palette button (⌘P).
            div()
                .id("open-command-palette-btn")
                .flex()
                .items_center()
                .justify_center()
                .w(px(26.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .flex_shrink_0()
                .text_xs()
                .bg(if app.palette_open {
                    Theme::surface_active()
                } else {
                    Theme::chrome_bg()
                })
                .text_color(if app.palette_open {
                    Theme::accent()
                } else {
                    Theme::text_secondary()
                })
                .cursor_pointer()
                .hover(|s| {
                    s.bg(Theme::surface_active())
                        .text_color(Theme::text_primary())
                })
                .tooltip(Tooltip::with_shortcut(
                    "Command Palette",
                    crate::actions::shortcuts::COMMAND_PALETTE,
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.toggle_command_palette(window, cx);
                    }),
                )
                .child("⌘"),
        )
        .child(
            // Right-hand workflow drawer toggle button (⌘⇧L).
            div()
                .id("toggle-workflow-drawer-btn")
                .flex()
                .items_center()
                .justify_center()
                .w(px(26.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .flex_shrink_0()
                .text_xs()
                .bg(if app.workflow_drawer_visible {
                    Theme::surface_active()
                } else {
                    Theme::chrome_bg()
                })
                .text_color(if app.workflow_drawer_visible {
                    Theme::accent()
                } else {
                    Theme::text_secondary()
                })
                .cursor_pointer()
                .hover(|s| {
                    s.bg(Theme::surface_active())
                        .text_color(Theme::text_primary())
                })
                .tooltip(Tooltip::with_shortcut(
                    "Workflow Checklist",
                    crate::actions::shortcuts::TOGGLE_WORKFLOW_DRAWER,
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _window, cx| {
                        this.toggle_workflow_drawer(cx);
                    }),
                )
                .child("☑"),
        )
        .child(
            // Preferences button (⌘,).
            div()
                .id("open-preferences-btn")
                .flex()
                .items_center()
                .justify_center()
                .w(px(26.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .flex_shrink_0()
                .text_xs()
                .bg(if app.preferences_open {
                    Theme::surface_active()
                } else {
                    Theme::chrome_bg()
                })
                .text_color(if app.preferences_open {
                    Theme::accent()
                } else {
                    Theme::text_secondary()
                })
                .cursor_pointer()
                .hover(|s| {
                    s.bg(Theme::surface_active())
                        .text_color(Theme::text_primary())
                })
                .tooltip(Tooltip::with_shortcut(
                    "Preferences",
                    crate::actions::shortcuts::PREFERENCES,
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.toggle_preferences(window, cx);
                    }),
                )
                .child("⚙"),
        )
}
