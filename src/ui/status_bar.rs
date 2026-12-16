//! Minimal bottom status bar displaying active CWD, grid size, and shortcut hints.

use gpui::prelude::FluentBuilder;
use gpui::{IntoElement, ParentElement, Styled, div, px};

use crate::theme::Theme;
use crate::ui::main_window::SwitchboardWindow;
use crate::ui::sidebar::render_workspace_badge;

/// Renders the slim bottom context strip.
pub fn render_status_bar(app: &SwitchboardWindow) -> impl IntoElement {
    let active_ws = app.current_workspace();
    let ws_name = active_ws
        .map(|ws| ws.name.clone())
        .unwrap_or_else(|| "Switchboard".to_string());
    let ws_badge = active_ws.map(|ws| (ws.icon, ws.color.to_hsla()));

    let (cwd_text, dims_text) = match app.active_tab_id() {
        Some(tab_id) => {
            let cwd = app
                .tab_meta
                .get(&tab_id)
                .map(|m| m.display_cwd())
                .unwrap_or_else(|| "~".to_string());
            let dims = app
                .tab_sessions
                .get(&tab_id)
                .map(|s| {
                    let (cols, rows) = s.dimensions();
                    format!("{cols}×{rows}")
                })
                .unwrap_or_default();
            (cwd, dims)
        }
        None => (String::from("~"), String::new()),
    };

    let git_status = app
        .active_workspace
        .and_then(|id| app.workspace_git.get(&id))
        .cloned();

    let unread_count = app
        .tab_meta
        .values()
        .filter(|m| m.has_unread_notification)
        .count();

    div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .h(px(26.0))
        .flex_shrink_0()
        .px(px(12.0))
        .bg(Theme::chrome_bg())
        .border_t_1()
        .border_color(Theme::border())
        .text_xs()
        .text_color(Theme::text_muted())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .when_some(ws_badge, |el, (icon, color)| {
                            el.child(render_workspace_badge(icon, color))
                        })
                        .child(
                            div()
                                .text_color(Theme::text_secondary())
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child(ws_name),
                        ),
                )
                .child("·")
                .child(div().truncate().child(cwd_text))
                .when_some(git_status, |el, git| {
                    let color = if git.dirty {
                        Theme::alert()
                    } else {
                        Theme::text_secondary()
                    };
                    el.child("·").child(
                        div()
                            .text_color(color)
                            .flex_shrink_0()
                            .child(format!("git: {}", git.display_label())),
                    )
                })
                .when(!dims_text.is_empty(), |el| {
                    el.child("·").child(dims_text)
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_shrink_0()
                .when(unread_count > 0, |el| {
                    el.child(
                        div()
                            .text_color(Theme::alert())
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(format!(
                                "● {unread_count} alert ({})",
                                crate::actions::shortcuts::JUMP_TO_UNREAD
                            )),
                    )
                })
                .child(crate::actions::shortcuts::STATUS_BAR_HINTS),
        )
}
