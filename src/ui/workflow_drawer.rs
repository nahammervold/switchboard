//! Right-hand collapsible per-tab workflow & checklist drawer (`⌘⇧L`).

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::models::{
    LoadedWorkflowTemplate, StepExecutionMode, TabWorkflow, WorkflowSource, WorkflowStep,
};
use crate::theme::Theme;
use crate::ui::main_window::{SwitchboardWindow, WorkflowDraftField};
use crate::ui::tooltip::Tooltip;

/// Renders Switchboard's collapsible right-hand workflow & checklist drawer for the active tab.
pub fn render_workflow_drawer(
    app: &SwitchboardWindow,
    cx: &mut Context<SwitchboardWindow>,
) -> impl IntoElement {
    let active_workflow = app.active_workflow().cloned();
    let has_repo_config = app.workflow_repo_path.is_some();

    div()
        .id("workflow-drawer")
        .flex()
        .flex_col()
        .w(px(286.0))
        .h_full()
        .flex_shrink_0()
        .bg(Theme::sidebar_bg())
        .border_l_1()
        .border_color(Theme::border())
        .child(
            // Drawer header: title + reload / edit config / close actions.
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(Theme::border())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(Theme::text_muted())
                                .child("WORKFLOW"),
                        )
                        .when(has_repo_config, |el| {
                            el.child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(4.0))
                                    .bg(Theme::surface_active())
                                    .text_xs()
                                    .text_color(Theme::accent())
                                    .child("repo"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .id("workflow-reload-btn")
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
                                .tooltip(Tooltip::text("Reload workflows.toml"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.workflow_status_notice = None;
                                        this.reload_workflow_configs(cx);
                                    }),
                                )
                                .child("↻"),
                        )
                        .child(
                            div()
                                .id("workflow-edit-config-btn")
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
                                .tooltip(Tooltip::text("Edit workflows.toml"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.open_workflow_config(false, cx);
                                    }),
                                )
                                .child("✎"),
                        )
                        .child(
                            div()
                                .id("workflow-close-drawer-btn")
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
                                .tooltip(Tooltip::with_shortcut(
                                    "Hide Workflow Drawer",
                                    crate::actions::shortcuts::TOGGLE_WORKFLOW_DRAWER,
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_workflow_drawer(cx);
                                    }),
                                )
                                .child("×"),
                        ),
                ),
        )
        .when_some(app.workflow_config_error.clone(), |el, err| {
            el.child(
                div()
                    .mx(px(10.0))
                    .mt(px(8.0))
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(Theme::terminal_bg())
                    .border_1()
                    .border_color(Theme::danger())
                    .text_xs()
                    .text_color(Theme::danger())
                    .child(err),
            )
        })
        .when_some(app.workflow_status_notice.clone(), |el, notice| {
            el.child(
                div()
                    .mx(px(10.0))
                    .mt(px(8.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .bg(Theme::surface_active())
                    .text_xs()
                    .text_color(Theme::accent())
                    .child(notice),
            )
        })
        .child(
            // Scrollable body: active tab checklist (if attached) + template picker.
            div()
                .id("workflow-drawer-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(10.0))
                .p(px(10.0))
                .overflow_y_scroll()
                .when_some(active_workflow.as_ref(), |el, wf| {
                    el.child(render_active_workflow_section(app, wf, cx))
                })
                .when(active_workflow.is_none() && app.adding_workflow_step, |el| {
                    el.child(render_step_composer(app, cx))
                })
                .child(render_templates_section(
                    &app.workflow_templates,
                    active_workflow.is_some(),
                    has_repo_config,
                    cx,
                )),
        )
}

/// Renders the active tab's workflow header, checklist steps, step composer, and action footer.
fn render_active_workflow_section(
    app: &SwitchboardWindow,
    wf: &TabWorkflow,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    let (done, total) = wf.progress();
    let all_done = total > 0 && done == total;
    let has_next = wf.next_step_index(false).is_some();

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            // Active workflow title + progress + default mode toggle + reset/clear.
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
                                .text_sm()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(Theme::text_primary())
                                .truncate()
                                .child(wf.name.clone()),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(99.0))
                                .bg(Theme::surface_active())
                                .text_xs()
                                .text_color(if all_done {
                                    Theme::accent()
                                } else {
                                    Theme::text_secondary()
                                })
                                .flex_shrink_0()
                                .child(format!("{done}/{total}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("workflow-default-mode-btn")
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(Theme::surface_active())
                                .border_1()
                                .border_color(if wf.default_mode == StepExecutionMode::Run {
                                    Theme::alert()
                                } else {
                                    Theme::border()
                                })
                                .text_xs()
                                .text_color(if wf.default_mode == StepExecutionMode::Run {
                                    Theme::alert()
                                } else {
                                    Theme::text_secondary()
                                })
                                .cursor_pointer()
                                .tooltip(Tooltip::text(
                                    "Toggle default mode: Paste Only vs Run Immediately",
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_workflow_default_mode(cx);
                                    }),
                                )
                                .child(wf.default_mode.label()),
                        )
                        .child(
                            div()
                                .id("workflow-reset-btn")
                                .px(px(4.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .cursor_pointer()
                                .hover(|s| s.text_color(Theme::text_primary()))
                                .tooltip(Tooltip::text("Reset checkmarks"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.reset_workflow_checks(cx);
                                    }),
                                )
                                .child("↺"),
                        )
                        .child(
                            div()
                                .id("workflow-clear-btn")
                                .px(px(4.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .cursor_pointer()
                                .hover(|s| s.text_color(Theme::danger()))
                                .tooltip(Tooltip::text("Detach workflow from tab"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.clear_active_workflow(cx);
                                    }),
                                )
                                .child("×"),
                        ),
                ),
        )
        .child(
            // Checklist step cards.
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .children(wf.steps.iter().enumerate().map(|(idx, step)| {
                    render_step_card(step, idx, wf.steps.len(), wf.default_mode, cx)
                })),
        )
        .when(app.adding_workflow_step, |el| {
            el.child(render_step_composer(app, cx))
        })
        .child(
            // Primary action bar: Run Next (⌘⇧R), + Step, Save Template.
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .pt(px(2.0))
                .when(has_next, |el| {
                    el.child(
                        div()
                            .id("workflow-run-next-btn")
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(Theme::surface_active())
                            .border_1()
                            .border_color(Theme::accent())
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(Theme::text_primary())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::surface_hover()))
                            .tooltip(Tooltip::with_shortcut(
                                "Execute next unchecked step",
                                crate::actions::shortcuts::RUN_NEXT_WORKFLOW_STEP,
                            ))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.run_next_workflow_step(window, cx);
                                }),
                            )
                            .child(format!(
                                "▸ Run Next Step   {}",
                                crate::actions::shortcuts::RUN_NEXT_WORKFLOW_STEP
                            )),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            div()
                                .id("workflow-add-step-btn")
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(Theme::border())
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(Theme::surface_hover())
                                        .text_color(Theme::text_primary())
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.start_add_workflow_step(window, cx);
                                    }),
                                )
                                .child("+ Add Step"),
                        )
                        .child(
                            div()
                                .id("workflow-save-template-btn")
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(Theme::border())
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(Theme::surface_hover())
                                        .text_color(Theme::text_primary())
                                })
                                .tooltip(Tooltip::text("Save checklist to global workflows.toml"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.save_active_workflow_as_template(cx);
                                    }),
                                )
                                .child("Save Template"),
                        ),
                ),
        )
        .into_any_element()
}

/// Renders a single checklist step card with checkbox, command preview, and run/reorder controls.
fn render_step_card(
    step: &WorkflowStep,
    idx: usize,
    total: usize,
    default_mode: StepExecutionMode,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    let step_id = step.id;
    let effective_mode = step.effective_mode(default_mode);
    let has_cmd = step.command.is_some();

    div()
        .id(ElementId::Name(format!("wf-step-{}", step_id.0).into()))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(8.0))
        .rounded(px(6.0))
        .bg(if step.done {
            Theme::sidebar_bg()
        } else {
            Theme::surface_active()
        })
        .border_1()
        .border_color(Theme::border())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .min_w_0()
                        .child(
                            div()
                                .id(ElementId::Name(format!("wf-chk-{}", step_id.0).into()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(15.0))
                                .h(px(15.0))
                                .rounded(px(4.0))
                                .flex_shrink_0()
                                .border_1()
                                .border_color(if step.done {
                                    Theme::accent()
                                } else {
                                    Theme::text_muted()
                                })
                                .bg(if step.done {
                                    Theme::accent()
                                } else {
                                    Theme::terminal_bg()
                                })
                                .text_xs()
                                .text_color(Theme::terminal_bg())
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_workflow_step_done(step_id, cx);
                                    }),
                                )
                                .child(if step.done { "✓" } else { "" }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if step.done {
                                    gpui::FontWeight::NORMAL
                                } else {
                                    gpui::FontWeight::MEDIUM
                                })
                                .text_color(if step.done {
                                    Theme::text_muted()
                                } else {
                                    Theme::text_primary()
                                })
                                .truncate()
                                .child(step.title.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .flex_shrink_0()
                        .when(idx > 0, |el| {
                            el.child(
                                div()
                                    .id(ElementId::Name(format!("wf-up-{}", step_id.0).into()))
                                    .px(px(3.0))
                                    .text_xs()
                                    .text_color(Theme::text_muted())
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(Theme::text_primary()))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.move_workflow_step(step_id, -1, cx);
                                        }),
                                    )
                                    .child("↑"),
                            )
                        })
                        .when(idx + 1 < total, |el| {
                            el.child(
                                div()
                                    .id(ElementId::Name(format!("wf-dn-{}", step_id.0).into()))
                                    .px(px(3.0))
                                    .text_xs()
                                    .text_color(Theme::text_muted())
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(Theme::text_primary()))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.move_workflow_step(step_id, 1, cx);
                                        }),
                                    )
                                    .child("↓"),
                            )
                        })
                        .child(
                            div()
                                .id(ElementId::Name(format!("wf-del-{}", step_id.0).into()))
                                .px(px(3.0))
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .cursor_pointer()
                                .hover(|s| s.text_color(Theme::danger()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.delete_workflow_step(step_id, cx);
                                    }),
                                )
                                .child("×"),
                        ),
                ),
        )
        .when_some(step.command.clone(), |el, cmd| {
            el.child(
                div()
                    .pl(px(22.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(4.0))
                            .bg(Theme::terminal_bg())
                            .text_xs()
                            .text_color(Theme::text_secondary())
                            .truncate()
                            .child(cmd),
                    )
                    .when(has_cmd, |row| {
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("wf-mode-{}", step_id.0).into(),
                                        ))
                                        .px(px(5.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(if effective_mode == StepExecutionMode::Run {
                                            Theme::alert()
                                        } else {
                                            Theme::border()
                                        })
                                        .text_xs()
                                        .text_color(if effective_mode == StepExecutionMode::Run {
                                            Theme::alert()
                                        } else {
                                            Theme::text_muted()
                                        })
                                        .cursor_pointer()
                                        .tooltip(Tooltip::text("Toggle Paste / Run for this step"))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.toggle_workflow_step_mode(step_id, cx);
                                            }),
                                        )
                                        .child(if effective_mode == StepExecutionMode::Run {
                                            "R"
                                        } else {
                                            "P"
                                        }),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("wf-exec-{}", step_id.0).into(),
                                        ))
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(Theme::terminal_bg())
                                        .border_1()
                                        .border_color(Theme::accent())
                                        .text_xs()
                                        .text_color(Theme::accent())
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(Theme::surface_hover())
                                                .text_color(Theme::text_primary())
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.execute_workflow_step(step_id, window, cx);
                                            }),
                                        )
                                        .child(format!("▸ {}", effective_mode.label())),
                                ),
                        )
                    }),
            )
        })
        .into_any_element()
}

/// Renders the inline "+ Add Step" composer with Title and optional Command inputs.
fn render_step_composer(
    app: &SwitchboardWindow,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    let title_active = app.step_draft_field == WorkflowDraftField::Title;
    let cmd_active = app.step_draft_field == WorkflowDraftField::Command;

    div()
        .id("workflow-step-composer")
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(8.0))
        .rounded(px(6.0))
        .bg(Theme::terminal_bg())
        .border_1()
        .border_color(Theme::accent())
        .track_focus(&app.step_draft_focus)
        .on_key_down(cx.listener(SwitchboardWindow::handle_step_draft_key_down))
        .child(
            div()
                .id("wf-draft-title")
                .px(px(6.0))
                .py(px(4.0))
                .rounded(px(4.0))
                .bg(Theme::sidebar_bg())
                .border_1()
                .border_color(if title_active {
                    Theme::accent()
                } else {
                    Theme::border()
                })
                .text_xs()
                .text_color(if app.step_draft_title.is_empty() {
                    Theme::text_muted()
                } else {
                    Theme::text_primary()
                })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.focus_step_draft_field(WorkflowDraftField::Title, window, cx);
                    }),
                )
                .child(if app.step_draft_title.is_empty() {
                    if title_active {
                        "Step title...|".to_string()
                    } else {
                        "Step title...".to_string()
                    }
                } else if title_active {
                    format!("{}|", app.step_draft_title)
                } else {
                    app.step_draft_title.clone()
                }),
        )
        .child(
            div()
                .id("wf-draft-cmd")
                .px(px(6.0))
                .py(px(4.0))
                .rounded(px(4.0))
                .bg(Theme::sidebar_bg())
                .border_1()
                .border_color(if cmd_active {
                    Theme::accent()
                } else {
                    Theme::border()
                })
                .text_xs()
                .text_color(if app.step_draft_command.is_empty() {
                    Theme::text_muted()
                } else {
                    Theme::text_primary()
                })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.focus_step_draft_field(WorkflowDraftField::Command, window, cx);
                    }),
                )
                .child(if app.step_draft_command.is_empty() {
                    if cmd_active {
                        "Command (optional)...|".to_string()
                    } else {
                        "Command (optional)...".to_string()
                    }
                } else if cmd_active {
                    format!("{}|", app.step_draft_command)
                } else {
                    app.step_draft_command.clone()
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(Theme::text_muted())
                .child("Tab switch · Enter add · Esc cancel")
                .child(
                    div()
                        .id("wf-draft-commit-btn")
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(Theme::surface_active())
                        .text_color(Theme::text_primary())
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.commit_add_workflow_step(window, cx);
                            }),
                        )
                        .child("Add"),
                ),
        )
        .into_any_element()
}

/// Renders the reusable TOML templates list (global + repo `.switchboard/workflows.toml`).
fn render_templates_section(
    templates: &[LoadedWorkflowTemplate],
    has_active_workflow: bool,
    has_repo_config: bool,
    cx: &mut Context<SwitchboardWindow>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .when(has_active_workflow, |el| {
            el.pt(px(8.0)).border_t_1().border_color(Theme::border())
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(Theme::text_muted())
                        .child("TEMPLATES"),
                )
                .when(!has_active_workflow, |el| {
                    el.child(
                        div()
                            .id("workflow-blank-btn")
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .text_xs()
                            .text_color(Theme::accent())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::surface_hover()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.start_add_workflow_step(window, cx);
                                }),
                            )
                            .child("+ Blank"),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(templates.iter().enumerate().map(|(idx, loaded)| {
                    let is_repo = loaded.source == WorkflowSource::Repo;
                    let step_count = loaded.template.steps.len();
                    div()
                        .id(ElementId::Name(format!("wf-tmpl-{idx}").into()))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(Theme::terminal_bg())
                        .border_1()
                        .border_color(Theme::border())
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(Theme::surface_hover())
                                .border_color(Theme::accent())
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_workflow_template(idx, cx);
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
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(Theme::text_primary())
                                        .truncate()
                                        .child(loaded.template.name.clone()),
                                )
                                .when(is_repo, |el| {
                                    el.child(
                                        div()
                                            .px(px(4.0))
                                            .rounded(px(3.0))
                                            .bg(Theme::surface_active())
                                            .text_xs()
                                            .text_color(Theme::accent())
                                            .flex_shrink_0()
                                            .child("repo"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .flex_shrink_0()
                                .child(format!("{step_count} steps")),
                        )
                })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .pt(px(2.0))
                .child(
                    div()
                        .id("wf-open-global-config")
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(Theme::border())
                        .text_xs()
                        .text_color(Theme::text_secondary())
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(Theme::surface_hover())
                                .text_color(Theme::text_primary())
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.open_workflow_config(false, cx);
                            }),
                        )
                        .child("Edit Global Config"),
                )
                .when(has_repo_config, |el| {
                    el.child(
                        div()
                            .id("wf-open-repo-config")
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(Theme::border())
                            .text_xs()
                            .text_color(Theme::accent())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::surface_hover()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.open_workflow_config(true, cx);
                                }),
                            )
                            .child("Edit Repo Config"),
                    )
                }),
        )
        .into_any_element()
}
