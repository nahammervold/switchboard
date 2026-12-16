//! Root Switchboard window state & layout.
//!
//! Ownership overview:
//! - `workspaces`: ordered list of workspaces shown in the left sidebar.
//! - `tab_meta`: serializable metadata (title, CWD, unread status) keyed by `TabId`.
//! - `tab_sessions` & `tab_views`: live PTY sessions and GPUI `Entity<TerminalView>`
//!   instances keyed by `TabId`. Keeping all `TerminalView` entities alive in a
//!   `HashMap` means switching tabs or workspaces is instant and never restarts a shell.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Styled, Window, div, px,
};

use crate::actions::{
    CloseTab, JumpToUnread, NewTab, NewWorkspace, NextTab, NextWorkspace, PrevTab, PrevWorkspace,
    Quit, RunNextWorkflowStep, SwitchWorkspace1, SwitchWorkspace2, SwitchWorkspace3,
    SwitchWorkspace4, SwitchWorkspace5, SwitchWorkspace6, SwitchWorkspace7, SwitchWorkspace8,
    SwitchWorkspace9, ToggleCommandPalette, TogglePreferences, ToggleSidebar, ToggleWorkflowDrawer,
};
use crate::models::{
    GitStatus, LoadedWorkflowTemplate, StepExecutionMode, TabId, TabMetadata, TabWorkflow,
    WorkflowStep, WorkflowStepId, Workspace, WorkspaceColor, WorkspaceGroup, WorkspaceGroupId,
    WorkspaceIcon, WorkspaceId,
};
use crate::services::context_monitor;
use crate::services::notifications::{self, NotificationThrottler};
use crate::services::persistence::{
    self, SavedSession, SavedTab, SavedWorkspace, SavedWorkspaceGroup,
};
use crate::services::platform;
use crate::services::preferences::{self, AppPreferences};
use crate::services::workflows;
use crate::terminal::session::default_shell_name;
use crate::terminal::{TerminalEvent, TerminalSession, TerminalView};
use crate::theme::{Theme, ThemePreset};
use crate::ui::command_palette::{PaletteAction, build_palette_items, render_command_palette};
use crate::ui::preferences_modal::{
    PendingCloseTab, PreferencesField, render_close_confirm_modal, render_preferences_modal,
};
use crate::ui::sidebar::render_sidebar;
use crate::ui::status_bar::render_status_bar;
use crate::ui::tab_bar::render_tab_bar;
use crate::ui::workflow_drawer::render_workflow_drawer;

/// Payload carried while dragging a workspace row in the left sidebar.
#[derive(Clone)]
pub struct DraggedWorkspace {
    pub id: WorkspaceId,
    pub label: String,
}

/// Payload carried while dragging a terminal tab in the top tab bar.
#[derive(Clone)]
pub struct DraggedTab {
    pub id: TabId,
    pub label: String,
}

/// Compact floating pill shown under the cursor during drag-and-drop.
pub struct DragGhost {
    label: String,
}

impl DragGhost {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(6.0))
            .bg(Theme::surface_active())
            .border_1()
            .border_color(Theme::accent())
            .text_xs()
            .text_color(Theme::text_primary())
            .child(self.label.clone())
    }
}

/// Identifies which field is focused in the inline "Add Step" composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowDraftField {
    Title,
    Command,
}

/// Identifies which workspace, group, or tab is currently being renamed inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenamingTarget {
    Workspace(WorkspaceId),
    Group(WorkspaceGroupId),
    Tab(TabId),
}

/// Returns the user's home directory (`~/`), avoiding `/` when macOS launches a `.app` bundle.
fn default_start_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| std::env::current_dir().ok())
}

pub struct SwitchboardWindow {
    pub groups: Vec<WorkspaceGroup>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace: Option<WorkspaceId>,
    pub identity_picker_workspace: Option<WorkspaceId>,
    pub workspace_git: HashMap<WorkspaceId, GitStatus>,
    pub tab_meta: HashMap<TabId, TabMetadata>,
    pub tab_sessions: HashMap<TabId, Arc<TerminalSession>>,
    pub tab_views: HashMap<TabId, Entity<TerminalView>>,
    pub sidebar_visible: bool,
    pub workflow_drawer_visible: bool,
    pub workflow_templates: Vec<LoadedWorkflowTemplate>,
    pub workflow_global_path: Option<PathBuf>,
    pub workflow_repo_path: Option<PathBuf>,
    pub workflow_config_error: Option<String>,
    pub workflow_status_notice: Option<String>,
    pub adding_workflow_step: bool,
    pub step_draft_title: String,
    pub step_draft_command: String,
    pub step_draft_field: WorkflowDraftField,
    pub step_draft_focus: FocusHandle,
    pending_step_draft_focus: bool,
    pub renaming: Option<RenamingTarget>,
    pub rename_buffer: String,
    pub rename_selected_all: bool,
    pub rename_focus: FocusHandle,
    pending_rename_focus: bool,
    pub preferences: AppPreferences,
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    pub palette_focus: FocusHandle,
    pending_palette_focus: bool,
    pub preferences_open: bool,
    pub preferences_field: Option<PreferencesField>,
    pub preferences_focus: FocusHandle,
    pending_preferences_focus: bool,
    pub pending_close_tab: Option<PendingCloseTab>,
    pub confirm_focus: FocusHandle,
    pending_confirm_focus: bool,
    restore_grace_until: HashMap<TabId, Instant>,
    workspace_counter: usize,
    unread_queue: VecDeque<TabId>,
    window_is_active: bool,
    notification_throttler: NotificationThrottler,
    events_tx: flume::Sender<TerminalEvent>,
    root_focus: FocusHandle,
}

impl SwitchboardWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (events_tx, events_rx) = flume::unbounded::<TerminalEvent>();
        let loaded_prefs = preferences::load_preferences();
        Theme::set_preset(loaded_prefs.theme);

        let mut this = Self {
            groups: Vec::new(),
            workspaces: Vec::new(),
            active_workspace: None,
            identity_picker_workspace: None,
            workspace_git: HashMap::new(),
            tab_meta: HashMap::new(),
            tab_sessions: HashMap::new(),
            tab_views: HashMap::new(),
            sidebar_visible: true,
            workflow_drawer_visible: false,
            workflow_templates: Vec::new(),
            workflow_global_path: None,
            workflow_repo_path: None,
            workflow_config_error: None,
            workflow_status_notice: None,
            adding_workflow_step: false,
            step_draft_title: String::new(),
            step_draft_command: String::new(),
            step_draft_field: WorkflowDraftField::Title,
            step_draft_focus: cx.focus_handle(),
            pending_step_draft_focus: false,
            renaming: None,
            rename_buffer: String::new(),
            rename_selected_all: false,
            rename_focus: cx.focus_handle(),
            pending_rename_focus: false,
            preferences: loaded_prefs,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_focus: cx.focus_handle(),
            pending_palette_focus: false,
            preferences_open: false,
            preferences_field: None,
            preferences_focus: cx.focus_handle(),
            pending_preferences_focus: false,
            pending_close_tab: None,
            confirm_focus: cx.focus_handle(),
            pending_confirm_focus: false,
            restore_grace_until: HashMap::new(),
            workspace_counter: 0,
            unread_queue: VecDeque::new(),
            window_is_active: window.is_window_active(),
            notification_throttler: NotificationThrottler::new(),
            events_tx,
            root_focus: cx.focus_handle(),
        };

        // Track window focus so desktop notifications only fire when unfocused,
        // and auto-reload workflows.toml when returning from an external editor.
        cx.observe_window_activation(window, |this, window, cx| {
            let active = window.is_window_active();
            this.window_is_active = active;
            if active && this.workflow_drawer_visible {
                this.reload_workflow_configs(cx);
            }
        })
        .detach();

        // Restore previous session (workspaces, tabs, and CWDs), or start fresh in ~/.
        if let Some(saved) = persistence::load_session().filter(|s| !s.workspaces.is_empty()) {
            this.restore_session(saved, window, cx);
        } else {
            this.create_workspace(Some("Workspace 1".to_string()), window, cx);
        }
        this.reload_workflow_configs(cx);

        // Flush live CWDs and session state whenever the window is closed via red button / OS.
        let entity_for_close = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            if let Some(entity) = entity_for_close.upgrade() {
                entity.update(cx, |this, _| {
                    this.refresh_all_cwds_sync();
                    this.persist_session();
                });
            }
            true
        });

        // Periodic background poller (every 2s) tracking shell CWDs and active agent sessions.
        cx.spawn(async move |weak_self, cx| {
            loop {
                // Collect (TabId, pid) pairs on the foreground thread.
                let targets: Vec<(TabId, u32)> = match weak_self.read_with(cx, |this, _| {
                    this.tab_sessions
                        .iter()
                        .filter_map(|(&tid, session)| session.child_pid().map(|pid| (tid, pid)))
                        .collect()
                }) {
                    Ok(list) => list,
                    Err(_) => break,
                };

                if !targets.is_empty() {
                    // Query OS process CWDs and active agent CLIs off the UI thread
                    // so rendering never stalls.
                    let (cwd_updates, agent_updates): (
                        Vec<(TabId, PathBuf)>,
                        Vec<(TabId, Option<String>)>,
                    ) = cx
                        .background_executor()
                        .spawn(async move {
                            let pids: Vec<u32> = targets.iter().map(|&(_, pid)| pid).collect();
                            let agents_by_pid = platform::active_agent_resume_commands(&pids);

                            let cwds = targets
                                .iter()
                                .filter_map(|&(tid, pid)| {
                                    platform::process_cwd(pid).map(|p| (tid, p))
                                })
                                .collect();
                            let agents = targets
                                .iter()
                                .map(|&(tid, pid)| (tid, agents_by_pid.get(&pid).cloned()))
                                .collect();
                            (cwds, agents)
                        })
                        .await;

                    let res = weak_self.update(cx, |this, cx| {
                        let now = Instant::now();
                        this.restore_grace_until.retain(|_, deadline| *deadline > now);

                        let mut changed = false;
                        for (tid, path) in cwd_updates {
                            if let Some(meta) = this.tab_meta.get_mut(&tid)
                                && meta.cwd.as_ref() != Some(&path)
                            {
                                meta.cwd = Some(path);
                                changed = true;
                            }
                        }
                        for (tid, detected_cmd) in agent_updates {
                            if let Some(meta) = this.tab_meta.get_mut(&tid) {
                                let in_grace = this.restore_grace_until.contains_key(&tid);
                                if detected_cmd.is_some() {
                                    // Agent is now running; clear grace period and record latest flags.
                                    this.restore_grace_until.remove(&tid);
                                    if meta.resume_command != detected_cmd {
                                        meta.resume_command = detected_cmd;
                                        changed = true;
                                    }
                                } else if !in_grace && meta.resume_command.is_some() {
                                    meta.resume_command = None;
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            this.persist_session();
                            cx.notify();
                        }
                    });
                    if res.is_err() {
                        break;
                    }
                }

                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        })
        .detach();

        // Separate background poller (every 3s while active) for Git branch/dirty badges,
        // isolated from CWD/agent polling so a slow repository never stalls process tracking.
        cx.spawn(async move |weak_self, cx| {
            let mut first_tick = true;
            loop {
                let snapshot = match weak_self.read_with(cx, |this, _| {
                    let should_poll = first_tick || this.window_is_active;
                    let ws_targets: Vec<(WorkspaceId, Option<PathBuf>)> = if should_poll {
                        this.workspaces
                            .iter()
                            .map(|ws| {
                                let active_cwd = ws
                                    .active_tab
                                    .and_then(|tid| this.tab_meta.get(&tid))
                                    .and_then(|m| m.cwd.clone());
                                (ws.id, active_cwd)
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    (should_poll, ws_targets)
                }) {
                    Ok(data) => data,
                    Err(_) => break,
                };

                first_tick = false;
                let (should_poll, ws_targets) = snapshot;

                if should_poll && !ws_targets.is_empty() {
                    let polled: Vec<(WorkspaceId, Option<PathBuf>, Option<GitStatus>)> = cx
                        .background_executor()
                        .spawn(async move {
                            // Deduplicate Git inspections by CWD so multiple workspaces in the
                            // same repository only invoke `git` once per poll cycle.
                            let mut git_cache: HashMap<PathBuf, Option<GitStatus>> = HashMap::new();
                            ws_targets
                                .into_iter()
                                .map(|(ws_id, dir)| {
                                    let status = dir.as_ref().and_then(|d| {
                                        git_cache
                                            .entry(d.clone())
                                            .or_insert_with(|| {
                                                context_monitor::inspect_git_status(d)
                                            })
                                            .clone()
                                    });
                                    (ws_id, dir, status)
                                })
                                .collect()
                        })
                        .await;

                    let res = weak_self.update(cx, |this, cx| {
                        let mut changed = false;

                        // Drop entries for any workspaces closed while the poll was in flight.
                        let before_len = this.workspace_git.len();
                        this.workspace_git
                            .retain(|ws_id, _| this.workspaces.iter().any(|w| w.id == *ws_id));
                        if this.workspace_git.len() != before_len {
                            changed = true;
                        }

                        for (ws_id, polled_dir, status) in polled {
                            // Only apply results if the workspace still exists and its active CWD
                            // has not moved since the snapshot was taken.
                            let current_dir = this
                                .workspaces
                                .iter()
                                .find(|w| w.id == ws_id)
                                .map(|ws| {
                                    ws.active_tab
                                        .and_then(|tid| this.tab_meta.get(&tid))
                                        .and_then(|m| m.cwd.clone())
                                });
                            let Some(current_dir) = current_dir else {
                                continue;
                            };
                            if current_dir != polled_dir {
                                continue;
                            }

                            match status {
                                Some(git) => {
                                    if this.workspace_git.get(&ws_id) != Some(&git) {
                                        this.workspace_git.insert(ws_id, git);
                                        changed = true;
                                    }
                                }
                                None => {
                                    if this.workspace_git.remove(&ws_id).is_some() {
                                        changed = true;
                                    }
                                }
                            }
                        }

                        if changed {
                            cx.notify();
                        }
                    });
                    if res.is_err() {
                        break;
                    }
                }

                cx.background_executor().timer(Duration::from_secs(3)).await;
            }
        })
        .detach();

        // Background async task on GPUI's foreground executor drains PTY/OSC events cleanly.
        cx.spawn(async move |weak_self, cx| {
            loop {
                // Drain at least one event (or wake periodically if idle) and batch bursts
                // so fast `cat`/`cargo` output paints smoothly without flooding frames.
                let first = match events_rx.recv_async().await {
                    Ok(evt) => evt,
                    Err(_) => break,
                };

                let mut batch = vec![first];
                while let Ok(more) = events_rx.try_recv() {
                    batch.push(more);
                    if batch.len() >= 256 {
                        break;
                    }
                }

                let updated = weak_self.update(cx, |this, cx| {
                    this.process_terminal_events(batch, cx);
                });
                if updated.is_err() {
                    break;
                }

                // Tiny coalesce window (~4ms) keeps 120fps smooth under heavy stdout floods.
                cx.background_executor().timer(Duration::from_millis(4)).await;
            }
        })
        .detach();

        this
    }

    /// Processes a batch of PTY/OSC events from all running tabs.
    fn process_terminal_events(&mut self, events: Vec<TerminalEvent>, cx: &mut Context<Self>) {
        let active_tab = self.active_tab_id();
        let mut notify_window = false;
        let mut wakeup_tabs = Vec::new();

        for event in events {
            match event {
                TerminalEvent::Wakeup(tab_id) => {
                    if !wakeup_tabs.contains(&tab_id) {
                        wakeup_tabs.push(tab_id);
                    }
                }
                TerminalEvent::TitleChanged(tab_id, title) => {
                    if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
                        if !meta.custom_title && !title.trim().is_empty() && meta.title != title {
                            meta.title = title;
                            notify_window = true;
                        }
                    }
                }
                TerminalEvent::CwdChanged(tab_id, path) => {
                    if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
                        if meta.cwd.as_ref() != Some(&path) {
                            meta.cwd = Some(path);
                            self.persist_session();
                            notify_window = true;
                        }
                    }
                }
                TerminalEvent::Notification(tab_id, message) => {
                    if self.handle_alert(tab_id, message, false, active_tab, cx) {
                        notify_window = true;
                    }
                }
                TerminalEvent::Bell(tab_id) => {
                    if self.handle_alert(
                        tab_id,
                        "Terminal bell alert".to_string(),
                        true,
                        active_tab,
                        cx,
                    ) {
                        notify_window = true;
                    }
                }
                TerminalEvent::Exited(tab_id) => {
                    if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
                        meta.exited = true;
                        notify_window = true;
                    }
                }
            }
        }

        // Only repaint the active tab's TerminalView when its grid woke up.
        if let Some(active) = active_tab {
            if wakeup_tabs.contains(&active) {
                if let Some(view) = self.tab_views.get(&active) {
                    view.update(cx, |_, cx| cx.notify());
                }
            }
        }

        if notify_window {
            cx.notify();
        }
    }

    fn push_unread(&mut self, tab_id: TabId) {
        self.unread_queue.retain(|&id| id != tab_id);
        self.unread_queue.push_front(tab_id);
    }

    fn clear_unread(&mut self, tab_id: TabId) {
        if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
            meta.has_unread_notification = false;
            meta.last_notification = None;
        }
        self.unread_queue.retain(|&id| id != tab_id);
    }

    /// Records unread state for inactive tabs and dispatches a desktop notification when unfocused.
    fn handle_alert(
        &mut self,
        tab_id: TabId,
        message: String,
        is_bell: bool,
        active_tab: Option<TabId>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut ui_changed = false;
        if active_tab != Some(tab_id)
            && let Some(meta) = self.tab_meta.get_mut(&tab_id)
        {
            meta.has_unread_notification = true;
            if is_bell {
                if meta.last_notification.is_none() {
                    meta.last_notification = Some("Bell alert".to_string());
                }
            } else {
                meta.last_notification = Some(message.clone());
            }
            self.push_unread(tab_id);
            ui_changed = true;
        }
        if !self.window_is_active {
            self.dispatch_desktop_notification(tab_id, message, cx);
        }
        ui_changed
    }

    /// Sends a rate-limited OS desktop notification off the UI thread.
    fn dispatch_desktop_notification(
        &mut self,
        tab_id: TabId,
        body: String,
        cx: &mut Context<Self>,
    ) {
        // Ignore queued events for tabs that have already been closed.
        let Some(meta) = self.tab_meta.get(&tab_id) else {
            return;
        };
        let tab_title = meta.title.clone();

        if !self.notification_throttler.should_send(tab_id, Instant::now()) {
            return;
        }

        let ws_name = self
            .workspaces
            .iter()
            .find(|ws| ws.tabs.contains(&tab_id))
            .map(|ws| ws.name.clone())
            .unwrap_or_else(|| "Switchboard".to_string());
        let title = format!("{ws_name} · {tab_title}");

        cx.background_executor()
            .spawn(async move {
                notifications::send_desktop_notification(&title, &body);
            })
            .detach();
    }

    pub fn current_workspace(&self) -> Option<&Workspace> {
        let active_id = self.active_workspace?;
        self.workspaces.iter().find(|ws| ws.id == active_id)
    }

    pub fn active_tab_id(&self) -> Option<TabId> {
        self.current_workspace().and_then(|ws| ws.active_tab)
    }

    /// Restores workspaces, tabs, custom titles, and saved CWDs from `session.json`.
    fn restore_session(
        &mut self,
        saved: SavedSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_visible = saved.sidebar_visible;
        self.workflow_drawer_visible = saved.workflow_drawer_visible;
        self.workspace_counter = saved.workspace_counter.max(saved.workspaces.len());
        self.groups = saved
            .groups
            .into_iter()
            .map(|g| WorkspaceGroup {
                id: g.id,
                name: g.name,
                collapsed: g.collapsed,
            })
            .collect();

        for saved_ws in saved.workspaces {
            let valid_group = saved_ws
                .group_id
                .filter(|gid| self.groups.iter().any(|g| g.id == *gid));
            let ws = Workspace {
                id: saved_ws.id,
                name: saved_ws.name,
                color: saved_ws.color,
                icon: saved_ws.icon,
                group_id: valid_group,
                tabs: Vec::new(),
                active_tab: None,
            };
            let ws_id = ws.id;
            self.workspaces.push(ws);

            if saved_ws.tabs.is_empty() {
                self.spawn_tab_in_workspace(ws_id, default_start_dir(), window, cx);
            } else {
                for saved_tab in saved_ws.tabs {
                    let cwd = saved_tab
                        .cwd
                        .filter(|p| p.is_dir())
                        .or_else(default_start_dir);
                    self.spawn_restored_tab(
                        ws_id,
                        saved_tab.id,
                        saved_tab.title,
                        saved_tab.custom_title,
                        cwd,
                        saved_tab.resume_command,
                        saved_tab.workflow,
                        cx,
                    );
                }
                if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
                    if let Some(saved_active) = saved_ws.active_tab {
                        if ws.tabs.contains(&saved_active) {
                            ws.active_tab = Some(saved_active);
                        }
                    }
                }
            }
        }

        // Select the previously active workspace & focus its active terminal.
        let target_ws = saved
            .active_workspace
            .filter(|id| self.workspaces.iter().any(|w| w.id == *id))
            .or_else(|| self.workspaces.first().map(|w| w.id));

        if let Some(ws_id) = target_ws {
            self.active_workspace = Some(ws_id);
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
        }
    }

    /// Synchronously refreshes live CWDs and active agent commands from OS processes
    /// (called right before quitting).
    pub fn refresh_all_cwds_sync(&mut self) {
        let now = Instant::now();
        let targets: Vec<(TabId, u32)> = self
            .tab_sessions
            .iter()
            .filter_map(|(&tid, session)| session.child_pid().map(|pid| (tid, pid)))
            .collect();
        let pids: Vec<u32> = targets.iter().map(|&(_, pid)| pid).collect();
        let agents_by_pid = platform::active_agent_resume_commands(&pids);

        for (tab_id, pid) in targets {
            if let Some(path) = platform::process_cwd(pid) {
                if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
                    meta.cwd = Some(path);
                }
            }
            if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
                let detected = agents_by_pid.get(&pid).cloned();
                let in_grace = self
                    .restore_grace_until
                    .get(&tab_id)
                    .is_some_and(|&deadline| deadline > now);
                if detected.is_some() || !in_grace {
                    meta.resume_command = detected;
                }
            }
        }
    }

    /// Serializes current groups, workspaces, tabs, custom titles, and CWDs to disk.
    pub fn persist_session(&self) {
        let saved = SavedSession {
            groups: self
                .groups
                .iter()
                .map(|g| SavedWorkspaceGroup {
                    id: g.id,
                    name: g.name.clone(),
                    collapsed: g.collapsed,
                })
                .collect(),
            workspaces: self
                .workspaces
                .iter()
                .map(|ws| SavedWorkspace {
                    id: ws.id,
                    name: ws.name.clone(),
                    color: ws.color,
                    icon: ws.icon,
                    group_id: ws.group_id,
                    active_tab: ws.active_tab,
                    tabs: ws
                        .tabs
                        .iter()
                        .filter_map(|tid| {
                            self.tab_meta.get(tid).map(|meta| SavedTab {
                                id: meta.id,
                                title: meta.title.clone(),
                                custom_title: meta.custom_title,
                                cwd: meta.cwd.clone(),
                                resume_command: meta.resume_command.clone(),
                                workflow: meta.workflow.clone(),
                            })
                        })
                        .collect(),
                })
                .collect(),
            active_workspace: self.active_workspace,
            sidebar_visible: self.sidebar_visible,
            workflow_drawer_visible: self.workflow_drawer_visible,
            workspace_counter: self.workspace_counter,
        };

        if let Err(err) = persistence::save_session(&saved) {
            eprintln!("[Switchboard] Failed to persist session: {err}");
        }
    }

    /// Starts inline renaming for a workspace in the sidebar.
    pub fn start_rename_workspace(
        &mut self,
        ws_id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws) = self.workspaces.iter().find(|w| w.id == ws_id) {
            self.renaming = Some(RenamingTarget::Workspace(ws_id));
            self.rename_buffer = ws.name.clone();
            self.rename_selected_all = true;
            self.pending_rename_focus = true;
            window.focus(&self.rename_focus, cx);
            cx.notify();
        }
    }

    /// Starts inline renaming for a workspace group header in the sidebar.
    pub fn start_rename_group(
        &mut self,
        group_id: WorkspaceGroupId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(group) = self.groups.iter().find(|g| g.id == group_id) {
            self.renaming = Some(RenamingTarget::Group(group_id));
            self.rename_buffer = group.name.clone();
            self.rename_selected_all = true;
            self.pending_rename_focus = true;
            window.focus(&self.rename_focus, cx);
            cx.notify();
        }
    }

    /// Starts inline renaming for a tab in the top tab bar.
    pub fn start_rename_tab(
        &mut self,
        tab_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(meta) = self.tab_meta.get(&tab_id) {
            self.renaming = Some(RenamingTarget::Tab(tab_id));
            self.rename_buffer = meta.title.clone();
            self.rename_selected_all = true;
            self.pending_rename_focus = true;
            window.focus(&self.rename_focus, cx);
            cx.notify();
        }
    }

    /// Commits the current inline rename, persists, and returns focus to the active terminal.
    pub fn commit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.renaming.take() else {
            return;
        };
        let new_name = self.rename_buffer.trim().to_string();
        self.rename_buffer.clear();
        self.rename_selected_all = false;

        if !new_name.is_empty() {
            match target {
                RenamingTarget::Workspace(ws_id) => {
                    if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
                        ws.name = new_name;
                    }
                }
                RenamingTarget::Group(group_id) => {
                    if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
                        group.name = new_name;
                    }
                }
                RenamingTarget::Tab(tab_id) => {
                    if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
                        meta.title = new_name;
                        meta.custom_title = true;
                    }
                }
            }
            self.persist_session();
        }

        if let Some(tab_id) = self.active_tab_id() {
            self.focus_tab(tab_id, window, cx);
        }
        cx.notify();
    }

    /// Cancels inline renaming without saving changes.
    pub fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            self.rename_buffer.clear();
            self.rename_selected_all = false;
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
            cx.notify();
        }
    }

    /// Handles typing, select-all overwrite, backspace, paste, Enter, and Escape while inline-renaming.
    pub fn handle_rename_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming.is_none() {
            return;
        }
        cx.stop_propagation();

        let ks = &event.keystroke;
        match ks.key.as_str() {
            "enter" => {
                self.commit_rename(window, cx);
                return;
            }
            "escape" => {
                self.cancel_rename(window, cx);
                return;
            }
            "a" if ks.modifiers.secondary(cx) => {
                self.rename_selected_all = !self.rename_buffer.is_empty();
                cx.notify();
                return;
            }
            "left" | "right" | "end" => {
                if self.rename_selected_all {
                    self.rename_selected_all = false;
                    cx.notify();
                }
                return;
            }
            "backspace" => {
                if self.rename_selected_all || ks.modifiers.secondary(cx) {
                    self.rename_buffer.clear();
                    self.rename_selected_all = false;
                } else {
                    self.rename_buffer.pop();
                }
                cx.notify();
                return;
            }
            "space" if !ks.modifiers.platform && !ks.modifiers.control => {
                if self.rename_selected_all {
                    self.rename_buffer.clear();
                    self.rename_selected_all = false;
                }
                self.rename_buffer.push(' ');
                cx.notify();
                return;
            }
            "v" if ks.modifiers.secondary(cx) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let single_line: String =
                        text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    if self.rename_selected_all {
                        self.rename_buffer.clear();
                        self.rename_selected_all = false;
                    }
                    self.rename_buffer.push_str(&single_line);
                    cx.notify();
                }
                return;
            }
            _ => {}
        }

        if !ks.modifiers.platform && !ks.modifiers.control {
            if let Some(ch) = ks.key_char.as_deref().filter(|s| !s.is_empty()) {
                if self.rename_selected_all {
                    self.rename_buffer.clear();
                    self.rename_selected_all = false;
                }
                self.rename_buffer.push_str(ch);
                cx.notify();
            }
        }
    }

    /// Returns workspace IDs in their exact top-to-bottom visual order in the sidebar
    /// (ungrouped workspaces first, followed by each group's workspaces).
    pub fn ordered_workspace_ids(&self) -> Vec<WorkspaceId> {
        let mut ordered = Vec::with_capacity(self.workspaces.len());
        for ws in &self.workspaces {
            if ws.group_id.is_none() {
                ordered.push(ws.id);
            }
        }
        for group in &self.groups {
            for ws in &self.workspaces {
                if ws.group_id == Some(group.id) {
                    ordered.push(ws.id);
                }
            }
        }
        ordered
    }

    /// Creates a new sidebar workspace group and immediately starts inline-renaming it.
    pub fn create_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_rename(window, cx);
        let group = WorkspaceGroup::new(format!("Group {}", self.groups.len() + 1));
        let group_id = group.id;
        self.groups.push(group);
        self.persist_session();
        self.start_rename_group(group_id, window, cx);
    }

    /// Toggles a workspace group's collapsed state in the sidebar.
    pub fn toggle_group_collapsed(
        &mut self,
        group_id: WorkspaceGroupId,
        cx: &mut Context<Self>,
    ) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.collapsed = !group.collapsed;
            self.persist_session();
            cx.notify();
        }
    }

    /// Deletes a workspace group, moving any member workspaces back to ungrouped.
    pub fn delete_group(&mut self, group_id: WorkspaceGroupId, cx: &mut Context<Self>) {
        let before = self.groups.len();
        self.groups.retain(|g| g.id != group_id);
        if self.groups.len() == before {
            return;
        }
        for ws in &mut self.workspaces {
            if ws.group_id == Some(group_id) {
                ws.group_id = None;
            }
        }
        if self.renaming == Some(RenamingTarget::Group(group_id)) {
            self.renaming = None;
            self.rename_buffer.clear();
            self.rename_selected_all = false;
        }
        self.persist_session();
        cx.notify();
    }

    /// Moves a workspace into `target_group` (or ungroups it when `None`).
    pub fn move_workspace_to_group(
        &mut self,
        ws_id: WorkspaceId,
        target_group: Option<WorkspaceGroupId>,
        cx: &mut Context<Self>,
    ) {
        if let Some(gid) = target_group {
            if let Some(group) = self.groups.iter_mut().find(|g| g.id == gid) {
                group.collapsed = false;
            } else {
                return;
            }
        }
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
            if ws.group_id == target_group {
                return;
            }
            ws.group_id = target_group;
            self.persist_session();
            cx.notify();
        }
    }

    /// Toggles the inline color and icon picker for `ws_id`.
    pub fn toggle_identity_picker(&mut self, ws_id: WorkspaceId, cx: &mut Context<Self>) {
        if self.identity_picker_workspace == Some(ws_id) {
            self.identity_picker_workspace = None;
        } else {
            self.identity_picker_workspace = Some(ws_id);
        }
        cx.notify();
    }

    /// Updates a workspace's accent color and persists the session.
    pub fn set_workspace_color(
        &mut self,
        ws_id: WorkspaceId,
        color: WorkspaceColor,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
            if ws.color != color {
                ws.color = color;
                self.persist_session();
                cx.notify();
            }
        }
    }

    /// Updates a workspace's sidebar badge icon and persists the session.
    pub fn set_workspace_icon(
        &mut self,
        ws_id: WorkspaceId,
        icon: WorkspaceIcon,
        cx: &mut Context<Self>,
    ) {
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
            if ws.icon != icon {
                ws.icon = icon;
                self.persist_session();
                cx.notify();
            }
        }
    }

    /// Creates a new workspace with an initial terminal tab and focuses it.
    pub fn create_workspace(
        &mut self,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let group_id = self.current_workspace().and_then(|ws| ws.group_id);
        self.create_workspace_in_group(name, group_id, window, cx);
    }

    /// Creates a new workspace inside `group_id` (or ungrouped if `None`).
    pub fn create_workspace_in_group(
        &mut self,
        name: Option<String>,
        group_id: Option<WorkspaceGroupId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_rename(window, cx);
        self.identity_picker_workspace = None;
        self.workspace_counter += 1;
        let ws_name = name.unwrap_or_else(|| format!("Workspace {}", self.workspace_counter));
        let color = WorkspaceColor::from_index(self.workspace_counter.saturating_sub(1));
        let mut ws = Workspace::new(ws_name, color);
        ws.group_id = group_id.filter(|gid| self.groups.iter().any(|g| g.id == *gid));
        if let Some(gid) = ws.group_id
            && let Some(group) = self.groups.iter_mut().find(|g| g.id == gid)
        {
            group.collapsed = false;
        }
        let ws_id = ws.id;
        self.workspaces.push(ws);
        self.active_workspace = Some(ws_id);

        let initial_cwd = default_start_dir();
        self.spawn_tab_in_workspace(ws_id, initial_cwd, window, cx);
        self.persist_session();
        cx.notify();
    }

    /// Creates a new terminal tab inside the currently active workspace, inheriting its CWD.
    pub fn create_tab_in_active_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_rename(window, cx);
        let Some(ws_id) = self.active_workspace else {
            self.create_workspace(None, window, cx);
            return;
        };
        let inherited_cwd = self
            .active_tab_id()
            .and_then(|tid| self.tab_meta.get(&tid))
            .and_then(|m| m.cwd.clone())
            .or_else(default_start_dir);

        self.spawn_tab_in_workspace(ws_id, inherited_cwd, window, cx);
        self.persist_session();
        cx.notify();
    }

    fn spawn_restored_tab(
        &mut self,
        ws_id: WorkspaceId,
        tab_id: TabId,
        title: String,
        custom_title: bool,
        cwd: Option<PathBuf>,
        resume_command: Option<String>,
        workflow: Option<TabWorkflow>,
        cx: &mut Context<Self>,
    ) {
        let mut meta = TabMetadata::new(title, cwd.clone());
        meta.id = tab_id;
        meta.custom_title = custom_title;
        meta.resume_command = resume_command.clone();
        meta.workflow = workflow;

        let shell_override = self.preferences.shell_override().map(ToOwned::to_owned);
        match TerminalSession::spawn(
            tab_id,
            cwd,
            shell_override.as_deref(),
            100,
            32,
            self.events_tx.clone(),
        ) {
            Ok(session) => {
                let session = Arc::new(session);
                let font_family = self.preferences.font_family.clone();
                let font_size = self.preferences.font_size;
                let option_click = self.preferences.option_click_moves_cursor;
                let view = cx.new(|cx| {
                    let mut v = TerminalView::new(Arc::clone(&session), cx);
                    v.apply_preferences(&font_family, font_size, option_click, cx);
                    v
                });

                if let Some(cmd) = resume_command {
                    self.restore_grace_until
                        .insert(tab_id, Instant::now() + Duration::from_secs(6));
                    let session_for_resume = Arc::clone(&session);
                    let timer = cx.background_executor().timer(Duration::from_millis(350));
                    cx.background_executor()
                        .spawn(async move {
                            // Brief pause so the interactive shell loads rc files cleanly.
                            timer.await;
                            let line = format!("{cmd}\r");
                            session_for_resume.write_bytes(line.as_bytes());
                        })
                        .detach();
                }

                self.tab_meta.insert(tab_id, meta);
                self.tab_sessions.insert(tab_id, session);
                self.tab_views.insert(tab_id, view);

                if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
                    ws.add_tab(tab_id);
                }
            }
            Err(err) => {
                eprintln!("[Switchboard] Failed to restore terminal tab: {err}");
            }
        }
    }

    fn spawn_tab_in_workspace(
        &mut self,
        ws_id: WorkspaceId,
        cwd: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell_override = self.preferences.shell_override().map(ToOwned::to_owned);
        let initial_title = shell_override
            .as_deref()
            .and_then(|s| std::path::Path::new(s).file_name().and_then(|n| n.to_str()))
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(default_shell_name);
        let meta = TabMetadata::new(initial_title, cwd.clone());
        let tab_id = meta.id;

        match TerminalSession::spawn(
            tab_id,
            cwd,
            shell_override.as_deref(),
            100,
            32,
            self.events_tx.clone(),
        ) {
            Ok(session) => {
                let session = Arc::new(session);
                let font_family = self.preferences.font_family.clone();
                let font_size = self.preferences.font_size;
                let option_click = self.preferences.option_click_moves_cursor;
                let view = cx.new(|cx| {
                    let mut v = TerminalView::new(Arc::clone(&session), cx);
                    v.apply_preferences(&font_family, font_size, option_click, cx);
                    v
                });
                let focus_handle = view.read(cx).focus_handle(cx);

                self.tab_meta.insert(tab_id, meta);
                self.tab_sessions.insert(tab_id, session);
                self.tab_views.insert(tab_id, view);

                if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id) {
                    ws.add_tab(tab_id);
                }

                window.focus(&focus_handle, cx);
            }
            Err(err) => {
                eprintln!("[Switchboard] Failed to spawn terminal tab: {err}");
            }
        }
    }

    pub fn select_workspace(
        &mut self,
        ws_id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_rename(window, cx);
        if self.identity_picker_workspace != Some(ws_id) {
            self.identity_picker_workspace = None;
        }
        if self.active_workspace == Some(ws_id) {
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
            return;
        }
        if let Some(target_group) = self
            .workspaces
            .iter()
            .find(|ws| ws.id == ws_id)
            .map(|ws| ws.group_id)
        {
            if let Some(gid) = target_group
                && let Some(group) = self.groups.iter_mut().find(|g| g.id == gid)
            {
                group.collapsed = false;
            }
            self.active_workspace = Some(ws_id);
            if let Some(tab_id) = self.active_tab_id() {
                self.clear_unread(tab_id);
                self.focus_tab(tab_id, window, cx);
            }
            if self.workflow_drawer_visible {
                self.reload_workflow_configs(cx);
            }
            self.persist_session();
            cx.notify();
        }
    }

    pub fn select_tab(&mut self, tab_id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_rename(window, cx);
        if self.active_tab_id() == Some(tab_id) {
            self.focus_tab(tab_id, window, cx);
            return;
        }
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.tabs.contains(&tab_id)) {
            let ws_id = ws.id;
            let group_id = ws.group_id;
            ws.active_tab = Some(tab_id);
            self.active_workspace = Some(ws_id);
            if let Some(gid) = group_id
                && let Some(group) = self.groups.iter_mut().find(|g| g.id == gid)
            {
                group.collapsed = false;
            }
            self.clear_unread(tab_id);
            self.focus_tab(tab_id, window, cx);
            if self.workflow_drawer_visible {
                self.reload_workflow_configs(cx);
            }
            self.persist_session();
            cx.notify();
        }
    }

    /// Releases all per-tab runtime state when a tab is closed.
    fn remove_tab_state(&mut self, tab_id: TabId) {
        self.tab_meta.remove(&tab_id);
        self.tab_sessions.remove(&tab_id);
        self.tab_views.remove(&tab_id);
        self.restore_grace_until.remove(&tab_id);
        self.notification_throttler.remove(tab_id);
        self.unread_queue.retain(|&id| id != tab_id);
    }

    /// Closes `tab_id` immediately if idle (or confirmation is disabled), otherwise opens
    /// a busy-tab confirmation dialog showing the running child process.
    pub fn request_close_tab(
        &mut self,
        tab_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.preferences.confirm_close_busy_tab {
            let is_exited = self
                .tab_meta
                .get(&tab_id)
                .map(|m| m.exited)
                .unwrap_or(false);
            if !is_exited
                && let Some(pid) = self.tab_sessions.get(&tab_id).and_then(|s| s.child_pid())
                && let Some(process_name) = platform::foreground_child_command(pid)
            {
                let tab_title = self
                    .tab_meta
                    .get(&tab_id)
                    .map(|m| m.title.clone())
                    .unwrap_or_else(|| "Terminal".to_string());
                self.palette_open = false;
                self.preferences_open = false;
                self.pending_close_tab = Some(PendingCloseTab {
                    tab_id,
                    tab_title,
                    process_name,
                });
                self.pending_confirm_focus = true;
                window.focus(&self.confirm_focus, cx);
                cx.notify();
                return;
            }
        }
        self.close_tab(tab_id, window, cx);
    }

    /// Force-closes the tab awaiting busy-tab confirmation.
    pub fn confirm_close_pending_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_close_tab.take() {
            self.close_tab(pending.tab_id, window, cx);
        }
    }

    /// Dismisses the busy-tab close confirmation dialog and restores terminal focus.
    pub fn cancel_close_confirmation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_close_tab.take().is_some() {
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
            cx.notify();
        }
    }

    /// Handles Enter (confirm close) and Escape (cancel) inside the busy-tab dialog.
    pub fn handle_close_confirm_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending_close_tab.is_none() {
            return;
        }
        cx.stop_propagation();
        match event.keystroke.key.as_str() {
            "enter" => self.confirm_close_pending_tab(window, cx),
            "escape" => self.cancel_close_confirmation(window, cx),
            _ => {}
        }
    }

    /// Opens or closes the fuzzy Command Palette (`⌘P`).
    pub fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            self.close_command_palette(window, cx);
            return;
        }
        self.commit_rename(window, cx);
        self.preferences_open = false;
        self.pending_close_tab = None;
        self.reload_workflow_configs(cx);
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_selected = 0;
        self.pending_palette_focus = true;
        window.focus(&self.palette_focus, cx);
        cx.notify();
    }

    /// Closes the Command Palette and returns keyboard focus to the active terminal.
    pub fn close_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            self.palette_open = false;
            self.palette_query.clear();
            self.palette_selected = 0;
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
            cx.notify();
        }
    }

    /// Executes the selected Command Palette action and closes the palette.
    pub fn execute_palette_action(
        &mut self,
        action: PaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_query.clear();
        self.palette_selected = 0;

        match action {
            PaletteAction::SelectWorkspace(ws_id) => self.select_workspace(ws_id, window, cx),
            PaletteAction::SelectTab(tab_id) => self.select_tab(tab_id, window, cx),
            PaletteAction::ApplyWorkflowTemplate(idx) => {
                self.workflow_drawer_visible = true;
                self.apply_workflow_template(idx, cx);
                if let Some(tab_id) = self.active_tab_id() {
                    self.focus_tab(tab_id, window, cx);
                }
            }
            PaletteAction::NewWorkspace => self.create_workspace(None, window, cx),
            PaletteAction::NewTab => self.create_tab_in_active_workspace(window, cx),
            PaletteAction::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                self.persist_session();
                if let Some(tab_id) = self.active_tab_id() {
                    self.focus_tab(tab_id, window, cx);
                }
            }
            PaletteAction::ToggleWorkflowDrawer => {
                self.toggle_workflow_drawer(cx);
                if let Some(tab_id) = self.active_tab_id() {
                    self.focus_tab(tab_id, window, cx);
                }
            }
            PaletteAction::RunNextWorkflowStep => self.run_next_workflow_step(window, cx),
            PaletteAction::JumpToUnread => self.jump_to_unread(window, cx),
            PaletteAction::ClearScrollback => {
                if let Some(tab_id) = self.active_tab_id() {
                    if let Some(session) = self.tab_sessions.get(&tab_id) {
                        session.clear_scrollback();
                    }
                    if let Some(view) = self.tab_views.get(&tab_id) {
                        view.update(cx, |_, cx| cx.notify());
                    }
                    self.focus_tab(tab_id, window, cx);
                }
            }
            PaletteAction::OpenPreferences => self.toggle_preferences(window, cx),
        }
        cx.notify();
    }

    /// Handles typing, arrow navigation, Enter, and Escape inside the Command Palette.
    pub fn handle_palette_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.palette_open {
            return;
        }
        cx.stop_propagation();

        let ks = &event.keystroke;
        let items = build_palette_items(self, &self.palette_query);
        let len = items.len();

        match ks.key.as_str() {
            "escape" => {
                self.close_command_palette(window, cx);
                return;
            }
            "enter" => {
                if let Some(item) = items.get(self.palette_selected.min(len.saturating_sub(1))) {
                    self.execute_palette_action(item.action, window, cx);
                } else {
                    self.close_command_palette(window, cx);
                }
                return;
            }
            "down" => {
                if len > 0 {
                    self.palette_selected = (self.palette_selected + 1) % len;
                    cx.notify();
                }
                return;
            }
            "up" => {
                if len > 0 {
                    self.palette_selected = (self.palette_selected + len - 1) % len;
                    cx.notify();
                }
                return;
            }
            "n" if ks.modifiers.control => {
                if len > 0 {
                    self.palette_selected = (self.palette_selected + 1) % len;
                    cx.notify();
                }
                return;
            }
            "p" if ks.modifiers.control => {
                if len > 0 {
                    self.palette_selected = (self.palette_selected + len - 1) % len;
                    cx.notify();
                }
                return;
            }
            "backspace" => {
                if ks.modifiers.secondary(cx) {
                    self.palette_query.clear();
                } else {
                    self.palette_query.pop();
                }
                self.palette_selected = 0;
                cx.notify();
                return;
            }
            "space" if !ks.modifiers.platform && !ks.modifiers.control => {
                self.palette_query.push(' ');
                self.palette_selected = 0;
                cx.notify();
                return;
            }
            "v" if ks.modifiers.secondary(cx) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let single_line: String =
                        text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    self.palette_query.push_str(&single_line);
                    self.palette_selected = 0;
                    cx.notify();
                }
                return;
            }
            _ => {}
        }

        if !ks.modifiers.platform
            && !ks.modifiers.control
            && let Some(ch) = ks.key_char.as_deref().filter(|s| !s.is_empty())
        {
            self.palette_query.push_str(ch);
            self.palette_selected = 0;
            cx.notify();
        }
    }

    /// Opens or closes the Preferences modal (`⌘,`).
    pub fn toggle_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preferences_open {
            self.close_preferences(window, cx);
            return;
        }
        self.commit_rename(window, cx);
        self.palette_open = false;
        self.pending_close_tab = None;
        self.preferences_open = true;
        self.preferences_field = None;
        self.pending_preferences_focus = true;
        window.focus(&self.preferences_focus, cx);
        cx.notify();
    }

    /// Closes the Preferences modal and returns keyboard focus to the active terminal.
    pub fn close_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preferences_open {
            self.preferences_open = false;
            self.preferences_field = None;
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
            cx.notify();
        }
    }

    /// Focuses a text input field inside the Preferences modal.
    pub fn focus_preferences_field(
        &mut self,
        field: PreferencesField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preferences_field = Some(field);
        window.focus(&self.preferences_focus, cx);
        cx.notify();
    }

    /// Applies current preferences live to the global theme and every open `TerminalView`,
    /// then persists `preferences.json`.
    fn apply_and_persist_preferences(&mut self, cx: &mut Context<Self>) {
        self.preferences = self.preferences.clone().normalized();
        Theme::set_preset(self.preferences.theme);

        let font_family = self.preferences.font_family.clone();
        let font_size = self.preferences.font_size;
        let option_click = self.preferences.option_click_moves_cursor;
        for view in self.tab_views.values() {
            view.update(cx, |v, cx| {
                v.apply_preferences(&font_family, font_size, option_click, cx);
            });
        }

        if let Err(err) = preferences::save_preferences(&self.preferences) {
            eprintln!("[Switchboard] Failed to persist preferences: {err}");
        }
        cx.notify();
    }

    /// Switches the active color theme preset and persists preferences.
    pub fn set_theme_preset(&mut self, preset: ThemePreset, cx: &mut Context<Self>) {
        self.preferences.theme = preset;
        self.apply_and_persist_preferences(cx);
    }

    /// Updates the terminal font family override and applies it live.
    pub fn set_font_family(&mut self, family: String, cx: &mut Context<Self>) {
        self.preferences.font_family = family;
        self.apply_and_persist_preferences(cx);
    }

    /// Adjusts the terminal font size by `delta` points and applies it live.
    pub fn adjust_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.preferences.font_size = (self.preferences.font_size + delta).clamp(9.0, 28.0);
        self.apply_and_persist_preferences(cx);
    }

    /// Updates the default shell path used for newly created tabs.
    pub fn set_default_shell(&mut self, shell: String, cx: &mut Context<Self>) {
        self.preferences.default_shell = shell;
        self.apply_and_persist_preferences(cx);
    }

    /// Toggles Option+Click shell cursor repositioning live across all tabs.
    pub fn toggle_option_click_moves_cursor(&mut self, cx: &mut Context<Self>) {
        self.preferences.option_click_moves_cursor = !self.preferences.option_click_moves_cursor;
        self.apply_and_persist_preferences(cx);
    }

    /// Toggles busy-tab close confirmation.
    pub fn toggle_confirm_close_busy_tab(&mut self, cx: &mut Context<Self>) {
        self.preferences.confirm_close_busy_tab = !self.preferences.confirm_close_busy_tab;
        self.apply_and_persist_preferences(cx);
    }

    /// Restores all preferences to factory defaults and applies them live.
    pub fn reset_preferences(&mut self, cx: &mut Context<Self>) {
        self.preferences = AppPreferences::default();
        self.apply_and_persist_preferences(cx);
    }

    /// Handles Escape, Tab, typing, backspace, and paste inside the Preferences modal.
    pub fn handle_preferences_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.preferences_open {
            return;
        }
        cx.stop_propagation();

        let ks = &event.keystroke;
        match ks.key.as_str() {
            "escape" => {
                self.close_preferences(window, cx);
                return;
            }
            "tab" => {
                self.preferences_field = match self.preferences_field {
                    Some(PreferencesField::FontFamily) => Some(PreferencesField::DefaultShell),
                    _ => Some(PreferencesField::FontFamily),
                };
                cx.notify();
                return;
            }
            "enter" => {
                self.preferences_field = None;
                cx.notify();
                return;
            }
            _ => {}
        }

        let Some(field) = self.preferences_field else {
            return;
        };

        let mut modified = false;
        match ks.key.as_str() {
            "backspace" => {
                let buf = match field {
                    PreferencesField::FontFamily => &mut self.preferences.font_family,
                    PreferencesField::DefaultShell => &mut self.preferences.default_shell,
                };
                if ks.modifiers.secondary(cx) {
                    buf.clear();
                } else {
                    buf.pop();
                }
                modified = true;
            }
            "space" if !ks.modifiers.platform && !ks.modifiers.control => {
                let buf = match field {
                    PreferencesField::FontFamily => &mut self.preferences.font_family,
                    PreferencesField::DefaultShell => &mut self.preferences.default_shell,
                };
                buf.push(' ');
                modified = true;
            }
            "v" if ks.modifiers.secondary(cx) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let single_line: String =
                        text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    let buf = match field {
                        PreferencesField::FontFamily => &mut self.preferences.font_family,
                        PreferencesField::DefaultShell => &mut self.preferences.default_shell,
                    };
                    buf.push_str(&single_line);
                    modified = true;
                }
            }
            _ => {
                if !ks.modifiers.platform
                    && !ks.modifiers.control
                    && let Some(ch) = ks.key_char.as_deref().filter(|s| !s.is_empty())
                {
                    let buf = match field {
                        PreferencesField::FontFamily => &mut self.preferences.font_family,
                        PreferencesField::DefaultShell => &mut self.preferences.default_shell,
                    };
                    buf.push_str(ch);
                    modified = true;
                }
            }
        }

        if modified {
            self.apply_and_persist_preferences(cx);
        }
    }

    pub fn close_tab(&mut self, tab_id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let mut owning_ws_id = None;
        for ws in &mut self.workspaces {
            if ws.tabs.contains(&tab_id) {
                ws.remove_tab(tab_id);
                owning_ws_id = Some(ws.id);
                break;
            }
        }

        self.remove_tab_state(tab_id);

        // If the workspace became empty: close it if other workspaces exist, else open a fresh tab.
        if let Some(ws_id) = owning_ws_id {
            let is_empty = self
                .workspaces
                .iter()
                .find(|w| w.id == ws_id)
                .map(|w| w.tabs.is_empty())
                .unwrap_or(false);

            if is_empty {
                if self.workspaces.len() > 1 {
                    self.close_workspace(ws_id, window, cx);
                    return;
                } else {
                    self.spawn_tab_in_workspace(ws_id, default_start_dir(), window, cx);
                }
            } else if let Some(next_tab) = self.active_tab_id() {
                self.focus_tab(next_tab, window, cx);
            }
        }

        self.persist_session();
        cx.notify();
    }

    pub fn close_workspace(
        &mut self,
        ws_id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspaces.len() <= 1 {
            return;
        }
        if let Some(pos) = self.workspaces.iter().position(|w| w.id == ws_id) {
            let removed = self.workspaces.remove(pos);
            self.workspace_git.remove(&ws_id);
            if self.identity_picker_workspace == Some(ws_id) {
                self.identity_picker_workspace = None;
            }
            for tab_id in removed.tabs {
                self.remove_tab_state(tab_id);
            }

            if self.active_workspace == Some(ws_id) {
                let next_idx = pos.min(self.workspaces.len() - 1);
                let next_ws_id = self.workspaces[next_idx].id;
                self.select_workspace(next_ws_id, window, cx);
                return;
            }
        }
        self.persist_session();
        cx.notify();
    }

    /// Reorders workspaces in the sidebar when a workspace is dropped onto another,
    /// adopting the target workspace's group if they differ.
    pub fn reorder_workspace(
        &mut self,
        dragged_id: WorkspaceId,
        target_id: WorkspaceId,
        cx: &mut Context<Self>,
    ) {
        if dragged_id == target_id {
            return;
        }
        let Some(from_idx) = self.workspaces.iter().position(|w| w.id == dragged_id) else {
            return;
        };
        let Some(to_idx) = self.workspaces.iter().position(|w| w.id == target_id) else {
            return;
        };
        let target_group = self.workspaces[to_idx].group_id;
        let mut ws = self.workspaces.remove(from_idx);
        ws.group_id = target_group;
        let insert_idx = self
            .workspaces
            .iter()
            .position(|w| w.id == target_id)
            .unwrap_or(self.workspaces.len());
        self.workspaces.insert(insert_idx, ws);
        self.persist_session();
        cx.notify();
    }

    /// Reorders tabs within the active workspace when a tab is dropped onto another tab.
    pub fn reorder_tab(&mut self, dragged_id: TabId, target_id: TabId, cx: &mut Context<Self>) {
        if dragged_id == target_id {
            return;
        }
        let Some(active_ws_id) = self.active_workspace else {
            return;
        };
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == active_ws_id) else {
            return;
        };
        let Some(from_idx) = ws.tabs.iter().position(|&id| id == dragged_id) else {
            return;
        };
        let Some(to_idx) = ws.tabs.iter().position(|&id| id == target_id) else {
            return;
        };
        let tab = ws.tabs.remove(from_idx);
        ws.tabs.insert(to_idx, tab);
        self.persist_session();
        cx.notify();
    }

    /// Moves a dragged tab into another workspace when dropped onto a sidebar workspace row.
    pub fn move_tab_to_workspace(
        &mut self,
        tab_id: TabId,
        target_ws_id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source_ws_id) = self
            .workspaces
            .iter()
            .find(|w| w.tabs.contains(&tab_id))
            .map(|w| w.id)
        else {
            return;
        };
        if source_ws_id == target_ws_id {
            return;
        }

        if let Some(src) = self.workspaces.iter_mut().find(|w| w.id == source_ws_id) {
            src.remove_tab(tab_id);
        }
        if let Some(dst) = self.workspaces.iter_mut().find(|w| w.id == target_ws_id) {
            dst.add_tab(tab_id);
        }

        // Keep source workspace non-empty or remove it if another workspace exists.
        let src_empty = self
            .workspaces
            .iter()
            .find(|w| w.id == source_ws_id)
            .map(|w| w.tabs.is_empty())
            .unwrap_or(false);
        if src_empty && self.workspaces.len() > 1 {
            self.workspaces.retain(|w| w.id != source_ws_id);
            self.workspace_git.remove(&source_ws_id);
        }

        self.select_tab(tab_id, window, cx);
    }

    fn focus_tab(&self, tab_id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.tab_views.get(&tab_id) {
            let handle = view.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    fn cycle_tab(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.current_workspace() else {
            return;
        };
        if ws.tabs.len() <= 1 {
            return;
        }
        let current_idx = ws
            .active_tab
            .and_then(|active| ws.tabs.iter().position(|&id| id == active))
            .unwrap_or(0);
        let len = ws.tabs.len() as isize;
        let next_idx = (current_idx as isize + delta).rem_euclid(len) as usize;
        let next_tab = ws.tabs[next_idx];
        self.select_tab(next_tab, window, cx);
    }

    fn cycle_workspace(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let ordered = self.ordered_workspace_ids();
        if ordered.len() <= 1 {
            return;
        }
        let current_idx = self
            .active_workspace
            .and_then(|active| ordered.iter().position(|&id| id == active))
            .unwrap_or(0);
        let len = ordered.len() as isize;
        let next_idx = (current_idx as isize + delta).rem_euclid(len) as usize;
        let next_ws = ordered[next_idx];
        self.select_workspace(next_ws, window, cx);
    }

    fn switch_workspace_by_index(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let ordered = self.ordered_workspace_ids();
        if let Some(&ws_id) = ordered.get(idx) {
            self.select_workspace(ws_id, window, cx);
        }
    }

    fn jump_to_unread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(tab_id) = self.unread_queue.pop_front() {
            if self.tab_meta.contains_key(&tab_id) {
                self.select_tab(tab_id, window, cx);
                return;
            }
        }
    }

    /// Returns a reference to the active tab's workflow, if attached.
    pub fn active_workflow(&self) -> Option<&TabWorkflow> {
        let tab_id = self.active_tab_id()?;
        self.tab_meta.get(&tab_id)?.workflow.as_ref()
    }

    /// Reloads global and optional per-repo `workflows.toml` templates for the active tab's CWD.
    pub fn reload_workflow_configs(&mut self, cx: &mut Context<Self>) {
        let cwd = self
            .active_tab_id()
            .and_then(|tid| self.tab_meta.get(&tid))
            .and_then(|m| m.cwd.clone());
        let snapshot = workflows::load_workflows_for_cwd(cwd.as_deref());
        self.workflow_templates = snapshot.templates;
        self.workflow_global_path = snapshot.global_path;
        self.workflow_repo_path = snapshot.repo_path;
        self.workflow_config_error = snapshot.error;
        cx.notify();
    }

    /// Toggles the right-hand per-tab workflow drawer (`⌘⇧L`).
    pub fn toggle_workflow_drawer(&mut self, cx: &mut Context<Self>) {
        self.workflow_drawer_visible = !self.workflow_drawer_visible;
        self.workflow_status_notice = None;
        if self.workflow_drawer_visible {
            self.reload_workflow_configs(cx);
        } else {
            self.adding_workflow_step = false;
        }
        self.persist_session();
        cx.notify();
    }

    /// Applies a loaded workflow template to the currently active terminal tab.
    pub fn apply_workflow_template(&mut self, template_idx: usize, cx: &mut Context<Self>) {
        let Some(loaded) = self.workflow_templates.get(template_idx).cloned() else {
            return;
        };
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
            meta.workflow = Some(TabWorkflow::from_template(&loaded.template));
            self.workflow_status_notice = None;
            self.persist_session();
            cx.notify();
        }
    }

    /// Removes the attached workflow from the active tab.
    pub fn clear_active_workflow(&mut self, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(meta) = self.tab_meta.get_mut(&tab_id) {
            meta.workflow = None;
            self.adding_workflow_step = false;
            self.workflow_status_notice = None;
            self.persist_session();
            cx.notify();
        }
    }

    /// Toggles the default execution mode (`Paste` <-> `Run`) on the active tab's workflow.
    pub fn toggle_workflow_default_mode(&mut self, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(wf) = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
        {
            wf.default_mode = wf.default_mode.toggled();
            self.persist_session();
            cx.notify();
        }
    }

    /// Toggles the completed checkbox for a single workflow step.
    pub fn toggle_workflow_step_done(&mut self, step_id: WorkflowStepId, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(step) = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
            .and_then(|wf| wf.steps.iter_mut().find(|s| s.id == step_id))
        {
            step.done = !step.done;
            self.persist_session();
            cx.notify();
        }
    }

    /// Toggles a single step's effective execution mode (`Paste` <-> `Run`).
    pub fn toggle_workflow_step_mode(&mut self, step_id: WorkflowStepId, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(wf) = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
        {
            let default_mode = wf.default_mode;
            if let Some(step) = wf.steps.iter_mut().find(|s| s.id == step_id) {
                let next = step.effective_mode(default_mode).toggled();
                step.mode = Some(next);
                self.persist_session();
                cx.notify();
            }
        }
    }

    /// Moves a workflow step up (`delta = -1`) or down (`delta = 1`).
    pub fn move_workflow_step(
        &mut self,
        step_id: WorkflowStepId,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(wf) = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
        {
            let Some(pos) = wf.steps.iter().position(|s| s.id == step_id) else {
                return;
            };
            let target = pos as isize + delta;
            if target >= 0 && (target as usize) < wf.steps.len() {
                wf.steps.swap(pos, target as usize);
                self.persist_session();
                cx.notify();
            }
        }
    }

    /// Deletes a single step from the active tab's workflow.
    pub fn delete_workflow_step(&mut self, step_id: WorkflowStepId, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(wf) = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
        {
            wf.steps.retain(|s| s.id != step_id);
            self.persist_session();
            cx.notify();
        }
    }

    /// Resets all checkmarks on the active tab's workflow so it can be re-run cleanly.
    pub fn reset_workflow_checks(&mut self, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        if let Some(wf) = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
        {
            for step in &mut wf.steps {
                step.done = false;
            }
            self.persist_session();
            cx.notify();
        }
    }

    /// Sends a step's command to the active terminal (Paste or Run), marks it done, and focuses the terminal.
    pub fn execute_workflow_step(
        &mut self,
        step_id: WorkflowStepId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        let payload = self
            .tab_meta
            .get_mut(&tab_id)
            .and_then(|m| m.workflow.as_mut())
            .and_then(|wf| {
                let default_mode = wf.default_mode;
                wf.steps.iter_mut().find(|s| s.id == step_id).map(|step| {
                    step.done = true;
                    let mode = step.effective_mode(default_mode);
                    (step.command.clone(), mode)
                })
            });

        if let Some((Some(cmd), mode)) = payload
            && let Some(session) = self.tab_sessions.get(&tab_id)
        {
            match mode {
                StepExecutionMode::Paste => session.write_bytes(cmd.as_bytes()),
                StepExecutionMode::Run => {
                    let line = format!("{cmd}\r");
                    session.write_bytes(line.as_bytes());
                }
            }
        }

        self.persist_session();
        self.focus_tab(tab_id, window, cx);
        cx.notify();
    }

    /// Runs or pastes the next unchecked step in the active tab's workflow (`⌘⇧R`).
    pub fn run_next_workflow_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let step_id = self.active_workflow().and_then(|wf| {
            wf.next_step_index(true)
                .or_else(|| wf.next_step_index(false))
                .map(|idx| wf.steps[idx].id)
        });
        if let Some(id) = step_id {
            self.execute_workflow_step(id, window, cx);
        }
    }

    /// Opens the inline "+ Add Step" composer inside the workflow drawer.
    pub fn start_add_workflow_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_rename(window, cx);
        // Ensure the active tab has a workflow container even if starting from scratch.
        if let Some(tab_id) = self.active_tab_id()
            && let Some(meta) = self.tab_meta.get_mut(&tab_id)
            && meta.workflow.is_none()
        {
            meta.workflow = Some(TabWorkflow {
                name: "Custom Checklist".to_string(),
                default_mode: StepExecutionMode::Paste,
                steps: Vec::new(),
            });
        }
        self.adding_workflow_step = true;
        self.step_draft_title.clear();
        self.step_draft_command.clear();
        self.step_draft_field = WorkflowDraftField::Title;
        self.pending_step_draft_focus = true;
        window.focus(&self.step_draft_focus, cx);
        cx.notify();
    }

    /// Focuses either the title or command field inside the inline "+ Add Step" composer.
    pub fn focus_step_draft_field(
        &mut self,
        field: WorkflowDraftField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.step_draft_field = field;
        window.focus(&self.step_draft_focus, cx);
        cx.notify();
    }

    /// Commits the drafted step to the active tab's workflow.
    pub fn commit_add_workflow_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.adding_workflow_step {
            return;
        }
        let title = self.step_draft_title.trim().to_string();
        let command = self.step_draft_command.trim().to_string();
        self.adding_workflow_step = false;
        self.step_draft_title.clear();
        self.step_draft_command.clear();

        if !title.is_empty()
            && let Some(tab_id) = self.active_tab_id()
            && let Some(wf) = self
                .tab_meta
                .get_mut(&tab_id)
                .and_then(|m| m.workflow.as_mut())
        {
            let cmd_opt = (!command.is_empty()).then_some(command);
            wf.steps.push(WorkflowStep::new(title, cmd_opt, None));
            self.persist_session();
        }

        if let Some(tab_id) = self.active_tab_id() {
            self.focus_tab(tab_id, window, cx);
        }
        cx.notify();
    }

    /// Cancels adding a new workflow step and returns focus to the active terminal.
    pub fn cancel_add_workflow_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.adding_workflow_step {
            self.adding_workflow_step = false;
            self.step_draft_title.clear();
            self.step_draft_command.clear();
            if let Some(tab_id) = self.active_tab_id() {
                self.focus_tab(tab_id, window, cx);
            }
            cx.notify();
        }
    }

    /// Handles typing, Tab switching between Title/Command, Enter, and Escape in the step composer.
    pub fn handle_step_draft_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.adding_workflow_step {
            return;
        }
        cx.stop_propagation();

        let ks = &event.keystroke;
        match ks.key.as_str() {
            "tab" => {
                self.step_draft_field = match self.step_draft_field {
                    WorkflowDraftField::Title => WorkflowDraftField::Command,
                    WorkflowDraftField::Command => WorkflowDraftField::Title,
                };
                cx.notify();
                return;
            }
            "enter" => {
                if self.step_draft_field == WorkflowDraftField::Title
                    && !self.step_draft_title.trim().is_empty()
                    && self.step_draft_command.is_empty()
                {
                    // Pressing Enter in Title advances to Command; pressing Enter again commits.
                    self.step_draft_field = WorkflowDraftField::Command;
                    cx.notify();
                } else {
                    self.commit_add_workflow_step(window, cx);
                }
                return;
            }
            "escape" => {
                self.cancel_add_workflow_step(window, cx);
                return;
            }
            "backspace" => {
                let buf = match self.step_draft_field {
                    WorkflowDraftField::Title => &mut self.step_draft_title,
                    WorkflowDraftField::Command => &mut self.step_draft_command,
                };
                if ks.modifiers.secondary(cx) {
                    buf.clear();
                } else {
                    buf.pop();
                }
                cx.notify();
                return;
            }
            "space" if !ks.modifiers.platform && !ks.modifiers.control => {
                let buf = match self.step_draft_field {
                    WorkflowDraftField::Title => &mut self.step_draft_title,
                    WorkflowDraftField::Command => &mut self.step_draft_command,
                };
                buf.push(' ');
                cx.notify();
                return;
            }
            "v" if ks.modifiers.secondary(cx) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let single_line: String =
                        text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    let buf = match self.step_draft_field {
                        WorkflowDraftField::Title => &mut self.step_draft_title,
                        WorkflowDraftField::Command => &mut self.step_draft_command,
                    };
                    buf.push_str(&single_line);
                    cx.notify();
                }
                return;
            }
            _ => {}
        }

        if !ks.modifiers.platform
            && !ks.modifiers.control
            && let Some(ch) = ks.key_char.as_deref().filter(|s| !s.is_empty())
        {
            let buf = match self.step_draft_field {
                WorkflowDraftField::Title => &mut self.step_draft_title,
                WorkflowDraftField::Command => &mut self.step_draft_command,
            };
            buf.push_str(ch);
            cx.notify();
        }
    }

    /// Saves the active tab's workflow into the global `workflows.toml` file and reloads templates.
    pub fn save_active_workflow_as_template(&mut self, cx: &mut Context<Self>) {
        let Some(template) = self.active_workflow().map(TabWorkflow::to_template) else {
            return;
        };
        match workflows::save_template_to_global(&template) {
            Ok(_) => {
                self.workflow_status_notice =
                    Some(format!("Saved \"{}\" to workflows.toml", template.name));
                self.reload_workflow_configs(cx);
            }
            Err(err) => {
                self.workflow_config_error = Some(err);
                cx.notify();
            }
        }
    }

    /// Opens the repo `.switchboard/workflows.toml` (when `prefer_repo` and present) or global
    /// `workflows.toml` in the user's default editor.
    pub fn open_workflow_config(&mut self, prefer_repo: bool, cx: &mut Context<Self>) {
        let path = if prefer_repo {
            self.workflow_repo_path
                .clone()
                .or_else(|| self.workflow_global_path.clone())
        } else {
            self.workflow_global_path
                .clone()
                .or_else(|| workflows::ensure_global_workflows_file().ok())
        };
        if let Some(p) = path {
            workflows::open_config_in_editor(&p);
            self.workflow_status_notice = Some("Opened config — saves auto-reload".to_string());
            cx.notify();
        }
    }
}

impl Focusable for SwitchboardWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.root_focus.clone()
    }
}

impl Render for SwitchboardWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.pending_rename_focus {
            self.pending_rename_focus = false;
            window.focus(&self.rename_focus, cx);
        }
        if self.pending_step_draft_focus {
            self.pending_step_draft_focus = false;
            window.focus(&self.step_draft_focus, cx);
        }
        if self.pending_palette_focus {
            self.pending_palette_focus = false;
            window.focus(&self.palette_focus, cx);
        }
        if self.pending_preferences_focus {
            self.pending_preferences_focus = false;
            window.focus(&self.preferences_focus, cx);
        }
        if self.pending_confirm_focus {
            self.pending_confirm_focus = false;
            window.focus(&self.confirm_focus, cx);
        }

        let active_terminal = self
            .active_tab_id()
            .and_then(|tid| self.tab_views.get(&tid).cloned());

        div()
            .id("switchboard-root")
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .bg(Theme::terminal_bg())
            .text_color(Theme::text_primary())
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(Self::handle_rename_key_down))
            .on_action(cx.listener(|this, _: &NewWorkspace, window, cx| {
                this.create_workspace(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| {
                this.create_tab_in_active_workspace(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                if let Some(tab_id) = this.active_tab_id() {
                    this.request_close_tab(tab_id, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.cycle_tab(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                this.cycle_tab(-1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextWorkspace, window, cx| {
                this.cycle_workspace(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevWorkspace, window, cx| {
                this.cycle_workspace(-1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace1, window, cx| {
                this.switch_workspace_by_index(0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace2, window, cx| {
                this.switch_workspace_by_index(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace3, window, cx| {
                this.switch_workspace_by_index(2, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace4, window, cx| {
                this.switch_workspace_by_index(3, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace5, window, cx| {
                this.switch_workspace_by_index(4, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace6, window, cx| {
                this.switch_workspace_by_index(5, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace7, window, cx| {
                this.switch_workspace_by_index(6, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace8, window, cx| {
                this.switch_workspace_by_index(7, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchWorkspace9, window, cx| {
                this.switch_workspace_by_index(8, window, cx);
            }))
            .on_action(cx.listener(|this, _: &JumpToUnread, window, cx| {
                this.jump_to_unread(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _window, cx| {
                this.sidebar_visible = !this.sidebar_visible;
                this.persist_session();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleWorkflowDrawer, _window, cx| {
                this.toggle_workflow_drawer(cx);
            }))
            .on_action(cx.listener(|this, _: &RunNextWorkflowStep, window, cx| {
                this.run_next_workflow_step(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.toggle_command_palette(window, cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePreferences, window, cx| {
                this.toggle_preferences(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Quit, _window, cx| {
                this.refresh_all_cwds_sync();
                this.persist_session();
                cx.quit();
            }))
            .when(self.sidebar_visible, |el| el.child(render_sidebar(self, cx)))
            .child(
                // Right main column: Top Tab Bar + Full-Bleed Terminal + Bottom Status Bar.
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(render_tab_bar(self, cx))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_1()
                            .w_full()
                            .min_h_0()
                            .child(
                                div()
                                    .flex_1()
                                    .h_full()
                                    .min_w_0()
                                    .bg(Theme::terminal_bg())
                                    .when_some(active_terminal, |el, term_view| el.child(term_view)),
                            )
                            .when(self.workflow_drawer_visible, |el| {
                                el.child(render_workflow_drawer(self, cx))
                            }),
                    )
                    .child(render_status_bar(self)),
            )
            .when(self.palette_open, |el| {
                el.child(render_command_palette(self, cx))
            })
            .when(self.preferences_open, |el| {
                el.child(render_preferences_modal(self, cx))
            })
            .when_some(self.pending_close_tab.clone(), |el, pending| {
                el.child(render_close_confirm_modal(&pending, self, cx))
            })
    }
}
