//! Switchboard — native GPU-accelerated workspace & tab terminal.

mod actions;
mod models;
mod services;
mod terminal;
mod theme;
mod ui;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
#[cfg(target_os = "macos")]
use gpui::{Menu, MenuItem, point};

#[cfg(target_os = "macos")]
use crate::actions::{
    CloseTab, JumpToUnread, NewTab, NewWorkspace, Quit, RunNextWorkflowStep, ToggleCommandPalette,
    TogglePreferences, ToggleSidebar, ToggleWorkflowDrawer,
};
use crate::ui::SwitchboardWindow;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        actions::register_keybindings(cx);

        // Native macOS menu bar items.
        #[cfg(target_os = "macos")]
        cx.set_menus(vec![
            Menu {
                name: "Switchboard".into(),
                items: vec![
                    MenuItem::action("Preferences…", TogglePreferences),
                    MenuItem::separator(),
                    MenuItem::action("Quit Switchboard", Quit),
                ],
                disabled: false,
            },
            Menu {
                name: "Workspace".into(),
                items: vec![
                    MenuItem::action("Command Palette…", ToggleCommandPalette),
                    MenuItem::separator(),
                    MenuItem::action("New Workspace", NewWorkspace),
                    MenuItem::action("New Terminal Tab", NewTab),
                    MenuItem::action("Close Tab", CloseTab),
                    MenuItem::separator(),
                    MenuItem::action("Jump to Latest Alert", JumpToUnread),
                    MenuItem::action("Toggle Sidebar", ToggleSidebar),
                    MenuItem::action("Toggle Workflow Drawer", ToggleWorkflowDrawer),
                    MenuItem::action("Run Next Workflow Step", RunNextWorkflowStep),
                ],
                disabled: false,
            },
        ]);

        let bounds = Bounds::centered(None, size(px(1240.0), px(780.0)), cx);

        #[cfg(target_os = "macos")]
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Switchboard".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.0), px(12.0))),
            }),
            app_owns_titlebar_drag: true,
            focus: true,
            show: true,
            ..Default::default()
        };

        // On Linux/other desktops, use native OS window decorations so Wayland/X11
        // compositors render standard titlebar, drag, and minimize/maximize/close controls.
        #[cfg(not(target_os = "macos"))]
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Switchboard".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            app_owns_titlebar_drag: false,
            focus: true,
            show: true,
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            cx.new(|cx| SwitchboardWindow::new(window, cx))
        })
        .detach();

        cx.activate(true);
    });
}
