//! Fuzzy Command Palette modal (`⌘P`) for switching workspaces, tabs, workflow templates,
//! and common Switchboard actions without touching the mouse.

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px, rgba,
};

use crate::models::{TabId, WorkflowSource, WorkspaceId};
use crate::theme::Theme;
use crate::ui::main_window::SwitchboardWindow;

/// Action executed when a Command Palette row is confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    SelectWorkspace(WorkspaceId),
    SelectTab(TabId),
    ApplyWorkflowTemplate(usize),
    NewWorkspace,
    NewTab,
    ToggleSidebar,
    ToggleWorkflowDrawer,
    RunNextWorkflowStep,
    JumpToUnread,
    ClearScrollback,
    OpenPreferences,
}

/// Single ranked entry displayed in the Command Palette list.
#[derive(Debug, Clone)]
pub struct PaletteItem {
    /// Category badge ("Workspace", "Tab", "Workflow", "Action").
    pub category: &'static str,
    /// Primary display label.
    pub title: String,
    /// Secondary context such as workspace name, CWD, or step count.
    pub subtitle: Option<String>,
    /// Optional keyboard shortcut hint shown on the right.
    pub shortcut: Option<&'static str>,
    /// Action dispatched when the item is selected.
    pub action: PaletteAction,
}

/// Computes a fuzzy subsequence match score for `query` against `candidate`.
///
/// Returns `Some(score)` where higher scores indicate better matches (prefix,
/// word-boundary, and consecutive character runs receive bonuses), or `None`
/// if `query` is not a case-insensitive subsequence of `candidate`.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }

    let q_chars: Vec<char> = q.chars().collect();
    let c_chars: Vec<char> = candidate.to_lowercase().chars().collect();

    let mut qi = 0usize;
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;

    for (ci, &ch) in c_chars.iter().enumerate() {
        if ch == q_chars[qi] {
            score += 10;
            if ci == 0 {
                score += 18;
            } else if matches!(c_chars[ci - 1], ' ' | '/' | '-' | '_' | ':' | '·') {
                score += 12;
            }
            if prev_match == Some(ci.saturating_sub(1)) {
                score += 14;
            }
            prev_match = Some(ci);
            qi += 1;
            if qi == q_chars.len() {
                // Slight preference for tighter / shorter candidate strings.
                let length_penalty = (c_chars.len().saturating_sub(q_chars.len()) as i32).min(40);
                return Some(score - length_penalty);
            }
        }
    }

    None
}

/// Builds and ranks all Command Palette entries matching `query`.
pub fn build_palette_items(app: &SwitchboardWindow, query: &str) -> Vec<PaletteItem> {
    let mut candidates: Vec<(i32, usize, PaletteItem)> = Vec::new();
    let mut order = 0usize;

    let mut push_if_match = |item: PaletteItem, search_text: String, boost: i32| {
        if let Some(score) = fuzzy_score(query, &search_text) {
            candidates.push((score + boost, order, item));
            order += 1;
        }
    };

    // 1. Workspaces (in visual sidebar order).
    for ws_id in app.ordered_workspace_ids() {
        let Some(ws) = app.workspaces.iter().find(|w| w.id == ws_id) else {
            continue;
        };
        let group_name = ws
            .group_id
            .and_then(|gid| app.groups.iter().find(|g| g.id == gid))
            .map(|g| g.name.as_str());
        let subtitle = match group_name {
            Some(g) => Some(format!("{g} · {} tab(s)", ws.tabs.len())),
            None => Some(format!("{} tab(s)", ws.tabs.len())),
        };
        let search = format!("workspace {} {}", ws.name, group_name.unwrap_or(""));
        push_if_match(
            PaletteItem {
                category: "Workspace",
                title: ws.name.clone(),
                subtitle,
                shortcut: None,
                action: PaletteAction::SelectWorkspace(ws.id),
            },
            search,
            6,
        );
    }

    // 2. Tabs across all workspaces.
    for ws in &app.workspaces {
        for &tab_id in &ws.tabs {
            let Some(meta) = app.tab_meta.get(&tab_id) else {
                continue;
            };
            let cwd = meta.display_cwd();
            let subtitle = Some(format!("{} · {cwd}", ws.name));
            let search = format!("tab {} {} {cwd}", meta.title, ws.name);
            push_if_match(
                PaletteItem {
                    category: "Tab",
                    title: meta.title.clone(),
                    subtitle,
                    shortcut: None,
                    action: PaletteAction::SelectTab(tab_id),
                },
                search,
                4,
            );
        }
    }

    // 3. Workflow templates (global & repo).
    for (idx, loaded) in app.workflow_templates.iter().enumerate() {
        let source = match loaded.source {
            WorkflowSource::Repo => "repo",
            WorkflowSource::Global => "global",
        };
        let subtitle = Some(format!(
            "{} step(s) · {source} template",
            loaded.template.steps.len()
        ));
        let search = format!("workflow template {} {source}", loaded.template.name);
        push_if_match(
            PaletteItem {
                category: "Workflow",
                title: loaded.template.name.clone(),
                subtitle,
                shortcut: None,
                action: PaletteAction::ApplyWorkflowTemplate(idx),
            },
            search,
            2,
        );
    }

    // 4. Built-in quick actions.
    use crate::actions::shortcuts;
    let actions = [
        (
            "New Workspace",
            Some(shortcuts::NEW_WORKSPACE),
            PaletteAction::NewWorkspace,
        ),
        (
            "New Terminal Tab",
            Some(shortcuts::NEW_TAB),
            PaletteAction::NewTab,
        ),
        (
            "Open Preferences",
            Some(shortcuts::PREFERENCES),
            PaletteAction::OpenPreferences,
        ),
        (
            "Toggle Sidebar",
            Some(shortcuts::TOGGLE_SIDEBAR),
            PaletteAction::ToggleSidebar,
        ),
        (
            "Toggle Workflow Drawer",
            Some(shortcuts::TOGGLE_WORKFLOW_DRAWER),
            PaletteAction::ToggleWorkflowDrawer,
        ),
        (
            "Run Next Workflow Step",
            Some(shortcuts::RUN_NEXT_WORKFLOW_STEP),
            PaletteAction::RunNextWorkflowStep,
        ),
        (
            "Jump to Latest Alert",
            Some(shortcuts::JUMP_TO_UNREAD),
            PaletteAction::JumpToUnread,
        ),
        (
            "Clear Terminal Scrollback",
            Some(shortcuts::CLEAR_SCROLLBACK),
            PaletteAction::ClearScrollback,
        ),
    ];

    for (title, shortcut, action) in actions {
        let search = format!("action command {title}");
        push_if_match(
            PaletteItem {
                category: "Action",
                title: title.to_string(),
                subtitle: None,
                shortcut,
                action,
            },
            search,
            0,
        );
    }

    if !query.trim().is_empty() {
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    }

    candidates
        .into_iter()
        .take(14)
        .map(|(_, _, item)| item)
        .collect()
}

/// Renders the centered Command Palette overlay when open.
pub fn render_command_palette(
    app: &SwitchboardWindow,
    cx: &mut Context<SwitchboardWindow>,
) -> impl IntoElement {
    let items = build_palette_items(app, &app.palette_query);
    let selected_idx = if items.is_empty() {
        0
    } else {
        app.palette_selected.min(items.len() - 1)
    };

    div()
        .id("command-palette-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .items_start()
        .pt(px(72.0))
        .bg(rgba(0x00000088))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_command_palette(window, cx);
            }),
        )
        .child(
            div()
                .id("command-palette-card")
                .flex()
                .flex_col()
                .w(px(540.0))
                .max_h(px(460.0))
                .rounded(px(10.0))
                .bg(Theme::chrome_bg())
                .border_1()
                .border_color(Theme::border())
                .shadow_lg()
                .overflow_hidden()
                .track_focus(&app.palette_focus)
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_key_down(cx.listener(SwitchboardWindow::handle_palette_key_down))
                .child(
                    // Search input row.
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(14.0))
                        .py(px(12.0))
                        .border_b_1()
                        .border_color(Theme::border())
                        .bg(Theme::sidebar_bg())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(Theme::accent())
                                        .child("⌘"),
                                )
                                .child(if app.palette_query.is_empty() {
                                    div()
                                        .flex()
                                        .items_center()
                                        .text_sm()
                                        .text_color(Theme::text_muted())
                                        .child("Jump to workspace, tab, workflow, or action…")
                                        .into_any_element()
                                } else {
                                    div()
                                        .flex()
                                        .items_center()
                                        .text_sm()
                                        .text_color(Theme::text_primary())
                                        .child(app.palette_query.clone())
                                        .child(
                                            div()
                                                .text_color(Theme::accent())
                                                .child("|"),
                                        )
                                        .into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .child("ESC"),
                        ),
                )
                .child(
                    // Results list.
                    div()
                        .id("command-palette-results")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(6.0))
                        .gap(px(2.0))
                        .when(items.is_empty(), |el| {
                            el.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(18.0))
                                    .text_xs()
                                    .text_color(Theme::text_muted())
                                    .child("No matching workspaces, tabs, workflows, or actions."),
                            )
                        })
                        .children(items.into_iter().enumerate().map(|(idx, item)| {
                            let is_selected = idx == selected_idx;
                            let action = item.action;
                            div()
                                .id(ElementId::Name(format!("palette-row-{idx}").into()))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .bg(if is_selected {
                                    Theme::surface_active()
                                } else {
                                    Theme::chrome_bg()
                                })
                                .hover(|s| s.bg(Theme::surface_hover()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.execute_palette_action(action, window, cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(Theme::terminal_bg())
                                                .text_xs()
                                                .text_color(if is_selected {
                                                    Theme::accent()
                                                } else {
                                                    Theme::text_muted()
                                                })
                                                .flex_shrink_0()
                                                .child(item.category),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(Theme::text_primary())
                                                        .truncate()
                                                        .child(item.title),
                                                )
                                                .when_some(item.subtitle, |el, sub| {
                                                    el.child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(Theme::text_muted())
                                                            .truncate()
                                                            .child(sub),
                                                    )
                                                }),
                                        ),
                                )
                                .when_some(item.shortcut, |el, sc| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(Theme::text_muted())
                                            .flex_shrink_0()
                                            .child(sc),
                                    )
                                })
                        })),
                )
                .child(
                    // Footer navigation hints.
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(7.0))
                        .border_t_1()
                        .border_color(Theme::border())
                        .bg(Theme::sidebar_bg())
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .child("↑↓ navigate · ↵ select · esc close")
                        .child(crate::actions::shortcuts::COMMAND_PALETTE),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matcher_ranks_prefix_and_word_boundary_matches_higher() {
        let prefix = fuzzy_score("api", "api-server").expect("prefix match");
        let scattered = fuzzy_score("api", "alpha-process-info").expect("scattered match");
        assert!(prefix > scattered);
        assert_eq!(fuzzy_score("xyz", "api-server"), None);
        assert_eq!(fuzzy_score("", "anything"), Some(0));
    }
}
