//! Left workspace sidebar view.

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::theme::Theme;
use crate::ui::main_window::{
    DragGhost, DraggedTab, DraggedWorkspace, RenamingTarget, SwitchboardWindow,
};
use crate::ui::tooltip::Tooltip;

/// Renders Switchboard's left workspace sidebar.
pub fn render_sidebar(app: &SwitchboardWindow, cx: &mut Context<SwitchboardWindow>) -> impl IntoElement {
    let can_close_workspace = app.workspaces.len() > 1;

    div()
        .id("workspace-sidebar")
        .flex()
        .flex_col()
        .w(px(232.0))
        .h_full()
        .flex_shrink_0()
        .bg(Theme::sidebar_bg())
        .border_r_1()
        .border_color(Theme::border())
        .pb(px(10.0))
        .child(
            // Top titlebar strip beside macOS traffic lights — dragging here moves the window.
            div()
                .id("sidebar-window-drag-area")
                .w_full()
                .h(px(38.0))
                .flex_shrink_0()
                .on_mouse_down(MouseButton::Left, |_, window, _| {
                    window.start_window_move();
                }),
        )
        .child(
            // Header row: brand + "+ New Workspace" button.
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(14.0))
                .pb(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(Theme::text_muted())
                        .child("WORKSPACES"),
                )
                .child(
                    div()
                        .id("sidebar-new-workspace-btn")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(5.0))
                        .text_sm()
                        .text_color(Theme::text_secondary())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_active()).text_color(Theme::text_primary()))
                        .tooltip(Tooltip::with_shortcut("New Workspace", "⌘N"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.create_workspace(None, window, cx);
                            }),
                        )
                        .child("+"),
                ),
        )
        .child(
            // Scrollable workspace list.
            div()
                .id("workspace-list")
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(3.0))
                .px(px(8.0))
                .overflow_y_scroll()
                .children(app.workspaces.iter().enumerate().map(|(idx, ws)| {
                    let ws_id = ws.id;
                    let is_active = app.active_workspace == Some(ws_id);
                    let tab_count = ws.tabs.len();

                    // Aggregate unread alerts & active CWD from this workspace's tabs.
                    let unread_preview = ws
                        .tabs
                        .iter()
                        .filter_map(|tid| app.tab_meta.get(tid))
                        .find(|m| m.has_unread_notification)
                        .map(|m| {
                            m.last_notification
                                .clone()
                                .unwrap_or_else(|| "Needs attention".to_string())
                        });
                    let has_unread = unread_preview.is_some();

                    let cwd_label = ws
                        .active_tab
                        .and_then(|tid| app.tab_meta.get(&tid))
                        .map(|m| m.display_cwd())
                        .unwrap_or_else(|| "~".to_string());

                    let git_status = app.workspace_git.get(&ws_id).cloned();

                    let shortcut_hint = if idx < 9 {
                        format!("⌘{}", idx + 1)
                    } else {
                        String::new()
                    };

                    let is_renaming = app.renaming == Some(RenamingTarget::Workspace(ws_id));

                    div()
                        .id(ElementId::Name(format!("ws-row-{}", ws_id.0).into()))
                        .group("ws-row")
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(7.0))
                        .cursor_pointer()
                        .bg(if is_active {
                            Theme::surface_active()
                        } else {
                            Theme::sidebar_bg()
                        })
                        .border_1()
                        .border_color(if has_unread {
                            Theme::alert()
                        } else if is_active {
                            Theme::border()
                        } else {
                            Theme::sidebar_bg()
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
                                    this.start_rename_workspace(ws_id, window, cx);
                                } else if this.renaming != Some(RenamingTarget::Workspace(ws_id)) {
                                    this.select_workspace(ws_id, window, cx);
                                }
                            }),
                        )
                        .on_drag(
                            DraggedWorkspace {
                                id: ws_id,
                                label: ws.name.clone(),
                            },
                            |dragged, _offset, _window, cx| {
                                cx.new(|_| DragGhost::new(dragged.label.clone()))
                            },
                        )
                        .drag_over::<DraggedWorkspace>(|style, _, _, _| {
                            style.border_t_2().border_color(Theme::accent())
                        })
                        .drag_over::<DraggedTab>(|style, _, _, _| {
                            style.bg(Theme::surface_active()).border_color(Theme::accent())
                        })
                        .on_drop(cx.listener(move |this, dragged: &DraggedWorkspace, _, cx| {
                            this.reorder_workspace(dragged.id, ws_id, cx);
                        }))
                        .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                            this.move_tab_to_workspace(dragged.id, ws_id, window, cx);
                        }))
                        .child(
                            // Top row: colored dot, workspace name, shortcut/close.
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .w(px(8.0))
                                                .h(px(8.0))
                                                .rounded(px(99.0))
                                                .flex_shrink_0()
                                                .bg(if has_unread {
                                                    Theme::alert()
                                                } else {
                                                    ws.color.to_hsla()
                                                }),
                                        )
                                        .child(if is_renaming {
                                            div()
                                                .id("workspace-rename-input")
                                                .flex_1()
                                                .min_w(px(60.0))
                                                .px(px(5.0))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(Theme::terminal_bg())
                                                .border_1()
                                                .border_color(Theme::accent())
                                                .text_sm()
                                                .text_color(Theme::text_primary())
                                                .track_focus(&app.rename_focus)
                                                .on_key_down(cx.listener(
                                                    SwitchboardWindow::handle_rename_key_down,
                                                ))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .when(
                                                                    app.rename_selected_all
                                                                        && !app.rename_buffer
                                                                            .is_empty(),
                                                                    |el| {
                                                                        el.bg(Theme::selection_bg())
                                                                            .rounded(px(2.0))
                                                                            .px(px(2.0))
                                                                    },
                                                                )
                                                                .child(app.rename_buffer.clone()),
                                                        )
                                                        .when(!app.rename_selected_all, |el| {
                                                            el.text_color(Theme::accent())
                                                                .child("|")
                                                        }),
                                                )
                                                .into_any_element()
                                        } else {
                                            div()
                                                .text_sm()
                                                .font_weight(if is_active {
                                                    gpui::FontWeight::MEDIUM
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(if is_active {
                                                    Theme::text_primary()
                                                } else {
                                                    Theme::text_secondary()
                                                })
                                                .truncate()
                                                .child(ws.name.clone())
                                                .into_any_element()
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .flex_shrink_0()
                                        .when(!shortcut_hint.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(Theme::text_muted())
                                                    .child(shortcut_hint),
                                            )
                                        })
                                        .when(can_close_workspace, |el| {
                                            el.child(
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("ws-close-{}", ws_id.0).into(),
                                                    ))
                                                    .px(px(4.0))
                                                    .rounded(px(4.0))
                                                    .text_xs()
                                                    .text_color(Theme::text_muted())
                                                    .hover(|s| s.text_color(Theme::danger()))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(
                                                            move |this, _, window, cx| {
                                                                cx.stop_propagation();
                                                                this.close_workspace(
                                                                    ws_id, window, cx,
                                                                );
                                                            },
                                                        ),
                                                    )
                                                    .child("×"),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            // Subtitle row: shortened CWD + tab count.
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pl(px(16.0))
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Theme::text_muted())
                                        .truncate()
                                        .child(cwd_label),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Theme::text_muted())
                                        .flex_shrink_0()
                                        .child(if tab_count == 1 {
                                            "1 tab".to_string()
                                        } else {
                                            format!("{tab_count} tabs")
                                        }),
                                ),
                        )
                        .when_some(git_status, |el, git| {
                            let color = if git.dirty {
                                Theme::alert()
                            } else {
                                Theme::text_secondary()
                            };
                            el.child(
                                div()
                                    .pl(px(16.0))
                                    .text_xs()
                                    .text_color(color)
                                    .truncate()
                                    .child(format!("⎇ {}", git.display_label())),
                            )
                        })
                        .when_some(unread_preview, |el, preview| {
                            el.child(
                                div()
                                    .pl(px(16.0))
                                    .text_xs()
                                    .text_color(Theme::alert())
                                    .truncate()
                                    .child(format!("● {preview}")),
                            )
                        })
                })),
        )
        .child(
            // Footer button to spawn a fresh workspace.
            div()
                .px(px(8.0))
                .pt(px(8.0))
                .child(
                    div()
                        .id("sidebar-footer-new-workspace")
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(Theme::border())
                        .text_xs()
                        .text_color(Theme::text_secondary())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_hover()).text_color(Theme::text_primary()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.create_workspace(None, window, cx);
                            }),
                        )
                        .child("+ New Workspace   ⌘N"),
                ),
        )
}
