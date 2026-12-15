//! Compact hover tooltip view for icon buttons.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};

use crate::theme::Theme;

/// Floating tooltip displaying an action label and optional keyboard shortcut.
pub struct Tooltip {
    label: SharedString,
    shortcut: Option<SharedString>,
}

impl Tooltip {
    /// Returns a GPUI tooltip builder closure with an action label and no shortcut.
    pub fn text(
        label: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let label = label.into();
        move |_window, cx| {
            let label = label.clone();
            cx.new(|_| Self {
                label,
                shortcut: None,
            })
            .into()
        }
    }

    /// Returns a GPUI tooltip builder closure with an action label and keyboard shortcut.
    pub fn with_shortcut(
        label: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let label = label.into();
        let shortcut = shortcut.into();
        move |_window, cx| {
            let label = label.clone();
            let shortcut = shortcut.clone();
            cx.new(|_| Self {
                label,
                shortcut: Some(shortcut),
            })
            .into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(Theme::surface_active())
            .border_1()
            .border_color(Theme::border())
            .shadow_md()
            .text_xs()
            .child(div().text_color(Theme::text_primary()).child(self.label.clone()))
            .when_some(self.shortcut.clone(), |el, shortcut| {
                el.child(div().text_color(Theme::text_muted()).child(shortcut))
            })
    }
}
