//! Left workspace sidebar view with collapsible groups and inline identity picker.

use std::collections::HashMap;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use crate::models::{Workspace, WorkspaceColor, WorkspaceGroup, WorkspaceIcon, WorkspaceId};
use crate::theme::Theme;
use crate::ui::main_window::{
    DragGhost, DraggedTab, DraggedWorkspace, RenamingTarget, SwitchboardWindow,
};
use crate::ui::tooltip::Tooltip;

/// Renders a workspace's colored dot or monochrome icon glyph.
pub fn render_workspace_badge(icon: WorkspaceIcon, color: Hsla) -> AnyElement {
    match icon.glyph() {
        Some(glyph) => div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(14.0))
            .h(px(14.0))
            .flex_shrink_0()
            .text_xs()
            .text_color(color)
            .child(glyph)
            .into_any_element(),
        None => div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(14.0))
            .h(px(14.0))
            .flex_shrink_0()
            .child(div().w(px(8.0)).h(px(8.0)).rounded(px(99.0)).bg(color))
            .into_any_element(),
    }
}

/// Renders Switchboard's left workspace sidebar.
pub fn render_sidebar(app: &SwitchboardWindow, cx: &mut Context<SwitchboardWindow>) -> impl IntoElement {
    let can_close_workspace = app.workspaces.len() > 1;
    let has_groups = !app.groups.is_empty();

    // Map each workspace ID to its visual 0-based index for ⌘1–⌘9 shortcut hints.
    let shortcut_indices: HashMap<WorkspaceId, usize> = app
        .ordered_workspace_ids()
        .into_iter()
        .enumerate()
        .map(|(idx, id)| (id, idx))
        .collect();

    let mut list_items: Vec<AnyElement> = Vec::new();

    // Ungrouped workspaces appear first.
    for ws in app.workspaces.iter().filter(|ws| ws.group_id.is_none()) {
        let idx = shortcut_indices.get(&ws.id).copied().unwrap_or(99);
        list_items.push(render_workspace_row(app, ws, idx, can_close_workspace, cx));
    }

    // Named collapsible workspace groups.
    for group in &app.groups {
        let members: Vec<&Workspace> = app
            .workspaces
            .iter()
            .filter(|ws| ws.group_id == Some(group.id))
            .collect();
        let group_has_unread = members.iter().any(|ws| {
            ws.tabs.iter().any(|tid| {
                app.tab_meta
                    .get(tid)
                    .is_some_and(|m| m.has_unread_notification)
            })
        });

        list_items.push(render_group_header(
            app,
            group,
            members.len(),
            group_has_unread,
            cx,
        ));

        if !group.collapsed {
            if members.is_empty() {
                let group_id = group.id;
                list_items.push(
                    div()
                        .id(ElementId::Name(format!("group-empty-{}", group_id.0).into()))
                        .mx(px(4.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(Theme::sidebar_bg())
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .drag_over::<DraggedWorkspace>(|style, _, _, _| {
                            style
                                .bg(Theme::surface_hover())
                                .border_color(Theme::accent())
                        })
                        .on_drop(cx.listener(move |this, dragged: &DraggedWorkspace, _, cx| {
                            this.move_workspace_to_group(dragged.id, Some(group_id), cx);
                        }))
                        .child("Drop workspace here")
                        .into_any_element(),
                );
            } else {
                for ws in members {
                    let idx = shortcut_indices.get(&ws.id).copied().unwrap_or(99);
                    list_items.push(render_workspace_row(app, ws, idx, can_close_workspace, cx));
                }
            }
        }
    }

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
            // On Linux/other desktops the OS renders its own titlebar, so use compact top padding.
            div()
                .id("sidebar-window-drag-area")
                .w_full()
                .h(if cfg!(target_os = "macos") {
                    px(38.0)
                } else {
                    px(12.0)
                })
                .flex_shrink_0()
                .when(cfg!(target_os = "macos"), |el| {
                    el.on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.start_window_move();
                    })
                }),
        )
        .child(
            // Header row: brand + "+ Group" & "+ New Workspace" buttons.
            // Dropping a grouped workspace onto this header moves it back to ungrouped.
            div()
                .id("sidebar-workspaces-header")
                .flex()
                .items_center()
                .justify_between()
                .px(px(14.0))
                .pb(px(10.0))
                .when(has_groups, |el| {
                    el.drag_over::<DraggedWorkspace>(|style, _, _, _| {
                        style.bg(Theme::surface_hover())
                    })
                    .on_drop(cx.listener(|this, dragged: &DraggedWorkspace, _, cx| {
                        this.move_workspace_to_group(dragged.id, None, cx);
                    }))
                })
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(Theme::text_muted())
                        .child("WORKSPACES"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .id("sidebar-new-group-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded(px(5.0))
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(Theme::surface_active())
                                        .text_color(Theme::text_primary())
                                })
                                .tooltip(Tooltip::text("New Workspace Group"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.create_group(window, cx);
                                    }),
                                )
                                .child("⊞"),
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
                                .hover(|s| {
                                    s.bg(Theme::surface_active())
                                        .text_color(Theme::text_primary())
                                })
                                .tooltip(Tooltip::with_shortcut(
                                    "New Workspace",
                                    crate::actions::shortcuts::NEW_WORKSPACE,
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.create_workspace(None, window, cx);
                                    }),
                                )
                                .child("+"),
                        ),
                ),
        )
        .child(
            // Scrollable workspace & group list.
            div()
                .id("workspace-list")
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(3.0))
                .px(px(8.0))
                .overflow_y_scroll()
                .children(list_items),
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
                        .child(format!(
                            "+ New Workspace   {}",
                            crate::actions::shortcuts::NEW_WORKSPACE
                        )),
                ),
        )
}

/// Renders a collapsible group section header in the sidebar.
fn render_group_header(
    app: &SwitchboardWindow,
    group: &WorkspaceGroup,
    member_count: usize,
    has_unread: bool,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    let group_id = group.id;
    let is_renaming = app.renaming == Some(RenamingTarget::Group(group_id));
    let chevron = if group.collapsed { "▸" } else { "▾" };

    div()
        .id(ElementId::Name(format!("group-hdr-{}", group_id.0).into()))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .mt(px(6.0))
        .px(px(6.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(Theme::sidebar_bg())
        .cursor_pointer()
        .hover(|s| s.bg(Theme::surface_hover()))
        .drag_over::<DraggedWorkspace>(|style, _, _, _| {
            style
                .bg(Theme::surface_active())
                .border_color(Theme::accent())
        })
        .on_drop(cx.listener(move |this, dragged: &DraggedWorkspace, _, cx| {
            this.move_workspace_to_group(dragged.id, Some(group_id), cx);
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                if event.click_count >= 2 {
                    cx.stop_propagation();
                    this.start_rename_group(group_id, window, cx);
                } else if this.renaming != Some(RenamingTarget::Group(group_id)) {
                    this.toggle_group_collapsed(group_id, cx);
                }
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .min_w_0()
                .child(
                    div()
                        .w(px(10.0))
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .flex_shrink_0()
                        .child(chevron),
                )
                .child(if is_renaming {
                    render_inline_rename_input(app, "group-rename-input", cx)
                } else {
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(Theme::text_muted())
                        .truncate()
                        .child(group.name.to_uppercase())
                        .into_any_element()
                })
                .when(group.collapsed && has_unread, |el| {
                    el.child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded(px(99.0))
                            .flex_shrink_0()
                            .bg(Theme::alert()),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .flex_shrink_0()
                .when(group.collapsed && member_count > 0, |el| {
                    el.child(
                        div()
                            .pr(px(2.0))
                            .text_xs()
                            .text_color(Theme::text_muted())
                            .child(member_count.to_string()),
                    )
                })
                .child(
                    div()
                        .id(ElementId::Name(format!("group-add-{}", group_id.0).into()))
                        .px(px(4.0))
                        .rounded(px(4.0))
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .hover(|s| s.text_color(Theme::text_primary()))
                        .tooltip(Tooltip::text("New Workspace in Group"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.create_workspace_in_group(None, Some(group_id), window, cx);
                            }),
                        )
                        .child("+"),
                )
                .child(
                    div()
                        .id(ElementId::Name(format!("group-del-{}", group_id.0).into()))
                        .px(px(4.0))
                        .rounded(px(4.0))
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .hover(|s| s.text_color(Theme::danger()))
                        .tooltip(Tooltip::text("Delete Group (keeps workspaces)"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.delete_group(group_id, cx);
                            }),
                        )
                        .child("×"),
                ),
        )
        .into_any_element()
}

/// Renders a single workspace card in the sidebar, including its optional inline identity picker.
fn render_workspace_row(
    app: &SwitchboardWindow,
    ws: &Workspace,
    idx: usize,
    can_close_workspace: bool,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    let ws_id = ws.id;
    let is_active = app.active_workspace == Some(ws_id);
    let tab_count = ws.tabs.len();
    let is_picker_open = app.identity_picker_workspace == Some(ws_id);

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
        crate::actions::shortcuts::workspace_number(idx + 1)
    } else {
        String::new()
    };

    let is_renaming = app.renaming == Some(RenamingTarget::Workspace(ws_id));
    let badge_color = if has_unread {
        Theme::alert()
    } else {
        ws.color.to_hsla()
    };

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
        } else if is_active || is_picker_open {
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
            |dragged, _offset, _window, cx| cx.new(|_| DragGhost::new(dragged.label.clone())),
        )
        .drag_over::<DraggedWorkspace>(|style, _, _, _| {
            style.border_t_2().border_color(Theme::accent())
        })
        .drag_over::<DraggedTab>(|style, _, _, _| {
            style
                .bg(Theme::surface_active())
                .border_color(Theme::accent())
        })
        .on_drop(cx.listener(move |this, dragged: &DraggedWorkspace, _, cx| {
            this.reorder_workspace(dragged.id, ws_id, cx);
        }))
        .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
            this.move_tab_to_workspace(dragged.id, ws_id, window, cx);
        }))
        .child(
            // Top row: clickable color/icon badge, workspace name, shortcut/close.
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .child(
                            div()
                                .id(ElementId::Name(format!("ws-badge-{}", ws_id.0).into()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .flex_shrink_0()
                                .when(is_picker_open, |el| el.bg(Theme::surface_hover()))
                                .hover(|s| s.bg(Theme::surface_hover()))
                                .tooltip(Tooltip::text("Customize color & icon"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_identity_picker(ws_id, cx);
                                    }),
                                )
                                .child(render_workspace_badge(ws.icon, badge_color)),
                        )
                        .child(if is_renaming {
                            render_inline_rename_input(app, "workspace-rename-input", cx)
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
                                    .id(ElementId::Name(format!("ws-close-{}", ws_id.0).into()))
                                    .px(px(4.0))
                                    .rounded(px(4.0))
                                    .text_xs()
                                    .text_color(Theme::text_muted())
                                    .hover(|s| s.text_color(Theme::danger()))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.close_workspace(ws_id, window, cx);
                                        }),
                                    )
                                    .child("×"),
                            )
                        }),
                ),
        )
        .when(is_picker_open, |el| {
            el.child(render_identity_picker(ws_id, ws.color, ws.icon, cx))
        })
        .child(
            // Subtitle row: shortened CWD + tab count.
            div()
                .flex()
                .items_center()
                .justify_between()
                .pl(px(24.0))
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
                    .pl(px(24.0))
                    .text_xs()
                    .text_color(color)
                    .truncate()
                    .child(format!("⎇ {}", git.display_label())),
            )
        })
        .when_some(unread_preview, |el, preview| {
            el.child(
                div()
                    .pl(px(24.0))
                    .text_xs()
                    .text_color(Theme::alert())
                    .truncate()
                    .child(format!("● {preview}")),
            )
        })
        .into_any_element()
}

/// Renders the inline color swatch & icon picker inside a workspace card.
fn render_identity_picker(
    ws_id: WorkspaceId,
    current_color: WorkspaceColor,
    current_icon: WorkspaceIcon,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    let active_hsla = current_color.to_hsla();

    div()
        .id(ElementId::Name(format!("ws-picker-{}", ws_id.0).into()))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .mt(px(4.0))
        .p(px(6.0))
        .rounded(px(6.0))
        .bg(Theme::terminal_bg())
        .border_1()
        .border_color(Theme::border())
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            // Row 1: accent color swatches.
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.0))
                .children(WorkspaceColor::ALL.into_iter().enumerate().map(|(i, color)| {
                    let selected = color == current_color;
                    div()
                        .id(ElementId::Name(format!("ws-color-{}-{i}", ws_id.0).into()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(99.0))
                        .border_1()
                        .border_color(if selected {
                            Theme::text_primary()
                        } else {
                            Theme::terminal_bg()
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_hover()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.set_workspace_color(ws_id, color, cx);
                            }),
                        )
                        .child(
                            div()
                                .w(px(12.0))
                                .h(px(12.0))
                                .rounded(px(99.0))
                                .bg(color.to_hsla()),
                        )
                })),
        )
        .child(
            // Row 2: monochrome icon badges tinted with the selected color.
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(2.0))
                .children(WorkspaceIcon::ALL.into_iter().enumerate().map(|(i, icon)| {
                    let selected = icon == current_icon;
                    div()
                        .id(ElementId::Name(format!("ws-icon-{}-{i}", ws_id.0).into()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .bg(if selected {
                            Theme::surface_active()
                        } else {
                            Theme::terminal_bg()
                        })
                        .border_1()
                        .border_color(if selected {
                            Theme::accent()
                        } else {
                            Theme::terminal_bg()
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_hover()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.set_workspace_icon(ws_id, icon, cx);
                            }),
                        )
                        .child(render_workspace_badge(icon, active_hsla))
                })),
        )
        .into_any_element()
}

/// Shared inline text input used when renaming a workspace or group header.
fn render_inline_rename_input(
    app: &SwitchboardWindow,
    id: &'static str,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    div()
        .id(id)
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
        .on_key_down(cx.listener(SwitchboardWindow::handle_rename_key_down))
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .when(
                            app.rename_selected_all && !app.rename_buffer.is_empty(),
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
}
