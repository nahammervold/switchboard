//! Preferences modal (`⌘,`) and busy-tab close confirmation dialog.

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px, rgba,
};

use crate::models::TabId;
use crate::services::preferences::preferences_file_path;
use crate::theme::{Theme, ThemePreset};
use crate::ui::main_window::SwitchboardWindow;

/// Identifies which text input field is currently focused in the Preferences modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesField {
    FontFamily,
    DefaultShell,
}

/// Pending confirmation state when closing a tab with a running child process.
#[derive(Debug, Clone)]
pub struct PendingCloseTab {
    pub tab_id: TabId,
    pub tab_title: String,
    pub process_name: String,
}

/// Renders the centered Preferences modal overlay (`⌘,`).
pub fn render_preferences_modal(
    app: &SwitchboardWindow,
    cx: &mut Context<SwitchboardWindow>,
) -> impl IntoElement {
    let prefs = &app.preferences;
    #[cfg(target_os = "macos")]
    let font_presets = ["", "SF Mono", "Menlo", "JetBrains Mono", "Fira Code"];
    #[cfg(not(target_os = "macos"))]
    let font_presets = [
        "",
        "JetBrains Mono",
        "Fira Code",
        "DejaVu Sans Mono",
        "Adwaita Mono",
    ];
    #[cfg(target_os = "macos")]
    let default_font_placeholder = "Default monospace (Menlo)";
    #[cfg(not(target_os = "macos"))]
    let default_font_placeholder = "Default monospace (DejaVu Sans Mono)";
    let shell_presets = ["", "/bin/zsh", "/bin/bash"];
    let path_label = preferences_file_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "preferences.json".to_string());

    div()
        .id("preferences-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .items_center()
        .bg(rgba(0x00000088))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_preferences(window, cx);
            }),
        )
        .child(
            div()
                .id("preferences-card")
                .flex()
                .flex_col()
                .w(px(540.0))
                .max_h(px(600.0))
                .rounded(px(10.0))
                .bg(Theme::chrome_bg())
                .border_1()
                .border_color(Theme::border())
                .shadow_lg()
                .overflow_hidden()
                .track_focus(&app.preferences_focus)
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_key_down(cx.listener(SwitchboardWindow::handle_preferences_key_down))
                .child(
                    // Modal header.
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(16.0))
                        .py(px(12.0))
                        .border_b_1()
                        .border_color(Theme::border())
                        .bg(Theme::sidebar_bg())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(Theme::text_primary())
                                        .child("Preferences"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Theme::text_muted())
                                        .child(crate::actions::shortcuts::PREFERENCES),
                                ),
                        )
                        .child(
                            div()
                                .id("preferences-close-btn")
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(Theme::surface_active())
                                        .text_color(Theme::text_primary())
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_preferences(window, cx);
                                    }),
                                )
                                .child("Done"),
                        ),
                )
                .child(
                    // Scrollable settings body.
                    div()
                        .id("preferences-body")
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .p(px(16.0))
                        .overflow_y_scroll()
                        .child(
                            // 1. Theme selector.
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(section_label("Theme"))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(6.0))
                                        .children(ThemePreset::ALL.iter().copied().map(|preset| {
                                            let active = prefs.theme == preset;
                                            div()
                                                .id(ElementId::Name(
                                                    format!("pref-theme-{}", preset.label()).into(),
                                                ))
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .px(px(10.0))
                                                .py(px(6.0))
                                                .rounded(px(6.0))
                                                .cursor_pointer()
                                                .bg(if active {
                                                    Theme::surface_active()
                                                } else {
                                                    Theme::sidebar_bg()
                                                })
                                                .border_1()
                                                .border_color(if active {
                                                    Theme::accent()
                                                } else {
                                                    Theme::border()
                                                })
                                                .hover(|s| s.bg(Theme::surface_hover()))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.set_theme_preset(preset, cx);
                                                    }),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(12.0))
                                                        .h(px(12.0))
                                                        .rounded(px(99.0))
                                                        .bg(preset.preview_bg())
                                                        .border_2()
                                                        .border_color(preset.preview_swatch()),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(if active {
                                                            Theme::text_primary()
                                                        } else {
                                                            Theme::text_secondary()
                                                        })
                                                        .child(preset.label()),
                                                )
                                        })),
                                ),
                        )
                        .child(
                            // 2. Terminal Font Family & Font Size.
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(section_label("Terminal Font"))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            // Font family text box.
                                            div()
                                                .id("pref-font-family-input")
                                                .flex_1()
                                                .px(px(10.0))
                                                .py(px(7.0))
                                                .rounded(px(6.0))
                                                .bg(Theme::terminal_bg())
                                                .border_1()
                                                .border_color(
                                                    if app.preferences_field
                                                        == Some(PreferencesField::FontFamily)
                                                    {
                                                        Theme::accent()
                                                    } else {
                                                        Theme::border()
                                                    },
                                                )
                                                .text_xs()
                                                .cursor_text()
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.focus_preferences_field(
                                                            PreferencesField::FontFamily,
                                                            window,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child(render_input_value(
                                                    &prefs.font_family,
                                                    default_font_placeholder,
                                                    app.preferences_field
                                                        == Some(PreferencesField::FontFamily),
                                                )),
                                        )
                                        .child(
                                            // Font size stepper.
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .child(stepper_button(
                                                    "pref-font-dec",
                                                    "−",
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.adjust_font_size(-0.5, cx);
                                                    }),
                                                ))
                                                .child(
                                                    div()
                                                        .w(px(54.0))
                                                        .flex()
                                                        .justify_center()
                                                        .text_xs()
                                                        .text_color(Theme::text_primary())
                                                        .child(format!("{:.1} pt", prefs.font_size)),
                                                )
                                                .child(stepper_button(
                                                    "pref-font-inc",
                                                    "+",
                                                    cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.adjust_font_size(0.5, cx);
                                                    }),
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(5.0))
                                        .children(font_presets.into_iter().map(|family| {
                                            let label = if family.is_empty() {
                                                "Default"
                                            } else {
                                                family
                                            };
                                            let active = prefs.font_family.trim() == family;
                                            let owned = family.to_string();
                                            chip_button(
                                                format!("pref-font-chip-{label}"),
                                                label,
                                                active,
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.set_font_family(owned.clone(), cx);
                                                }),
                                            )
                                        })),
                                ),
                        )
                        .child(
                            // 3. Default Shell.
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(section_label("Default Shell (New Tabs)"))
                                .child(
                                    div()
                                        .id("pref-shell-input")
                                        .px(px(10.0))
                                        .py(px(7.0))
                                        .rounded(px(6.0))
                                        .bg(Theme::terminal_bg())
                                        .border_1()
                                        .border_color(
                                            if app.preferences_field
                                                == Some(PreferencesField::DefaultShell)
                                            {
                                                Theme::accent()
                                            } else {
                                                Theme::border()
                                            },
                                        )
                                        .text_xs()
                                        .cursor_text()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                cx.stop_propagation();
                                                this.focus_preferences_field(
                                                    PreferencesField::DefaultShell,
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(render_input_value(
                                            &prefs.default_shell,
                                            "Auto-detect ($SHELL)",
                                            app.preferences_field
                                                == Some(PreferencesField::DefaultShell),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(5.0))
                                        .children(shell_presets.into_iter().map(|shell| {
                                            let label = if shell.is_empty() { "Auto" } else { shell };
                                            let active = prefs.default_shell.trim() == shell;
                                            let owned = shell.to_string();
                                            chip_button(
                                                format!("pref-shell-chip-{label}"),
                                                label,
                                                active,
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.set_default_shell(owned.clone(), cx);
                                                }),
                                            )
                                        })),
                                ),
                        )
                        .child(
                            // 4. Interaction toggles.
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(section_label("Behavior"))
                                .child(toggle_row(
                                    "pref-toggle-option-click",
                                    "Option+Click moves cursor",
                                    "Reposition the shell cursor on Option+Click (like macOS Terminal.app)",
                                    prefs.option_click_moves_cursor,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_option_click_moves_cursor(cx);
                                    }),
                                ))
                                .child(toggle_row(
                                    "pref-toggle-confirm-close",
                                    "Confirm closing busy tabs",
                                    "Prompt before closing a tab that has an active child process",
                                    prefs.confirm_close_busy_tab,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_confirm_close_busy_tab(cx);
                                    }),
                                )),
                        ),
                )
                .child(
                    // Footer with file path & reset button.
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .px(px(16.0))
                        .py(px(10.0))
                        .border_t_1()
                        .border_color(Theme::border())
                        .bg(Theme::sidebar_bg())
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .truncate()
                                .child(path_label),
                        )
                        .child(
                            div()
                                .id("pref-reset-btn")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .flex_shrink_0()
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(Theme::surface_active())
                                        .text_color(Theme::text_primary())
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.reset_preferences(cx);
                                    }),
                                )
                                .child("Reset Defaults"),
                        ),
                ),
        )
}

/// Renders the confirmation dialog when closing a tab with a running child process.
pub fn render_close_confirm_modal(
    pending: &PendingCloseTab,
    app: &SwitchboardWindow,
    cx: &mut Context<SwitchboardWindow>,
) -> impl IntoElement {
    div()
        .id("close-confirm-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .items_center()
        .bg(rgba(0x00000088))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.cancel_close_confirmation(window, cx);
            }),
        )
        .child(
            div()
                .id("close-confirm-card")
                .flex()
                .flex_col()
                .gap(px(12.0))
                .w(px(420.0))
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(Theme::chrome_bg())
                .border_1()
                .border_color(Theme::border())
                .shadow_lg()
                .track_focus(&app.confirm_focus)
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_key_down(cx.listener(SwitchboardWindow::handle_close_confirm_key_down))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(Theme::text_primary())
                        .child(format!("Close \"{}\"?", pending.tab_title)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_secondary())
                        .child(format!(
                            "A process is still running in this tab: {}",
                            pending.process_name
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(4.0))
                        .child(
                            div()
                                .id("close-confirm-cancel")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(Theme::sidebar_bg())
                                .border_1()
                                .border_color(Theme::border())
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(Theme::surface_active())
                                        .text_color(Theme::text_primary())
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.cancel_close_confirmation(window, cx);
                                    }),
                                )
                                .child("Cancel (Esc)"),
                        )
                        .child(
                            div()
                                .id("close-confirm-force")
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(Theme::danger())
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(Theme::terminal_bg())
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.confirm_close_pending_tab(window, cx);
                                    }),
                                )
                                .child("Close Tab (↵)"),
                        ),
                ),
        )
}

fn section_label(label: &'static str) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(Theme::text_muted())
        .child(label)
}

fn render_input_value(value: &str, placeholder: &'static str, focused: bool) -> impl IntoElement {
    if value.is_empty() {
        div()
            .flex()
            .items_center()
            .text_color(Theme::text_muted())
            .when(focused, |el| el.child(div().text_color(Theme::accent()).child("|")))
            .child(placeholder)
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .text_color(Theme::text_primary())
            .child(value.to_string())
            .when(focused, |el| el.child(div().text_color(Theme::accent()).child("|")))
            .into_any_element()
    }
}

fn stepper_button(
    id: &'static str,
    label: &'static str,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(6.0))
        .bg(Theme::sidebar_bg())
        .border_1()
        .border_color(Theme::border())
        .text_xs()
        .text_color(Theme::text_primary())
        .cursor_pointer()
        .hover(|s| s.bg(Theme::surface_active()))
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label)
}

fn chip_button(
    id: String,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(ElementId::Name(id.into()))
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(5.0))
        .text_xs()
        .cursor_pointer()
        .bg(if active {
            Theme::surface_active()
        } else {
            Theme::sidebar_bg()
        })
        .border_1()
        .border_color(if active {
            Theme::accent()
        } else {
            Theme::border()
        })
        .text_color(if active {
            Theme::accent()
        } else {
            Theme::text_secondary()
        })
        .hover(|s| s.bg(Theme::surface_hover()))
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label)
}

fn toggle_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    enabled: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .bg(Theme::sidebar_bg())
        .border_1()
        .border_color(Theme::border())
        .cursor_pointer()
        .hover(|s| s.bg(Theme::surface_hover()))
        .on_mouse_down(MouseButton::Left, on_click)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .min_w_0()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(Theme::text_primary())
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .child(description),
                ),
        )
        .child(
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(99.0))
                .flex_shrink_0()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .bg(if enabled {
                    Theme::accent()
                } else {
                    Theme::surface_active()
                })
                .text_color(if enabled {
                    Theme::terminal_bg()
                } else {
                    Theme::text_muted()
                })
                .child(if enabled { "On" } else { "Off" }),
        )
}
