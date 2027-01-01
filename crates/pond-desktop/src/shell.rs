use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, ScrollHandle, StatefulInteractiveElement, Styled, Task, Window, actions, div, px,
};
use pond_core::{
    AgentAdapter, AgentStatus, AppState, ChatController, CoordinatorError, EngineMode,
    GooseAcpAdapter, MockAdapter, MockScenario, PermissionDecision, Route, SessionId, load_config,
};

use crate::components::pond_mark_badge;
use crate::icons::Icon;
use crate::navigation::{nav_group, nav_item};
use crate::theme::{FONT_CAPTION, FONT_CARD_TITLE, FONT_META, SIDEBAR_WIDTH, Theme};
use crate::ui_state::{NavGroupId, UiShellState};
use crate::views::conversation::ChatViewSnapshot;
use crate::views::{conversation, overview, settings};
use crate::widgets::permission_dialog;

const CHAT_TICK_INTERVAL: Duration = Duration::from_millis(50);

actions!(
    pond,
    [
        FocusNext,
        FocusPrev,
        GoOverview,
        GoConversation,
        GoSettings,
        Quit
    ]
);

pub struct PondShell {
    pub state: AppState,
    pub ui_state: UiShellState,
    pub theme: Theme,
    pub root_focus: FocusHandle,
    pub composer_focus: FocusHandle,
    workspace_group_focus: FocusHandle,
    system_group_focus: FocusHandle,
    chat: Option<ChatController<Box<dyn AgentAdapter>>>,
    chat_error: Option<String>,
    recoverable_errors: Vec<String>,
    message_scroll: ScrollHandle,
    tick_task: Option<Task<()>>,
    session_counter: u64,
}

impl PondShell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let fallback_cwd = std::env::current_dir().ok();
        let (mut state, config_error) = load_initial_state(fallback_cwd);
        let session_counter = 1u64;

        let (chat, chat_error) = match config_error {
            Some(err) => (None, Some(err)),
            None => start_chat_for_state(&mut state, session_counter),
        };

        let mut shell = Self {
            state,
            ui_state: UiShellState::default(),
            theme: Theme::dark(),
            root_focus: cx.focus_handle(),
            composer_focus: cx.focus_handle().tab_stop(true),
            workspace_group_focus: cx.focus_handle().tab_stop(true),
            system_group_focus: cx.focus_handle().tab_stop(true),
            chat,
            chat_error,
            recoverable_errors: Vec::new(),
            message_scroll: ScrollHandle::new(),
            tick_task: None,
            session_counter,
        };

        cx.on_app_quit(|this, _cx| {
            this.shutdown_chat();
            async {}
        })
        .detach();

        shell.start_tick_loop(cx);
        shell
    }

    fn is_chat_busy(&self) -> bool {
        self.chat.as_ref().is_some_and(ChatController::is_busy)
    }

    fn clear_transient_chat_error(&mut self) {
        if self.chat.as_ref().is_some_and(|c| !c.is_failed()) {
            self.chat_error = None;
        }
    }

    pub fn shutdown_chat(&mut self) {
        drop(self.tick_task.take());
        if let Some(mut chat) = self.chat.take() {
            let _ = chat.shutdown();
        }
        self.state.set_agent_status(AgentStatus::Disconnected);
    }

    pub fn clear_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.clear_draft();
        self.clear_transient_chat_error();
        self.composer_focus.focus(window, cx);
        cx.notify();
    }

    pub fn send_draft(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.as_mut() else {
            self.chat_error = Some("No active chat session.".to_string());
            cx.notify();
            return;
        };

        let prompt = self.state.conversation_draft().to_string();
        match chat.send(&prompt) {
            Ok(()) => {
                self.state.clear_draft();
                self.chat_error = None;
                self.recoverable_errors.clear();
                self.message_scroll.scroll_to_bottom();
                self.start_tick_loop(cx);
            }
            Err(err) => {
                self.chat_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    pub fn resolve_permission(
        &mut self,
        request_id: String,
        decision: PermissionDecision,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        match chat.resolve_permission(&request_id, decision) {
            Ok(_) => {
                self.chat_error = None;
                self.start_tick_loop(cx);
            }
            Err(err) => {
                self.chat_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    pub fn cancel_turn(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        match chat.cancel() {
            Ok(_) => {
                self.chat_error = None;
                self.start_tick_loop(cx);
            }
            Err(err) => {
                self.chat_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    pub fn restart_session(&mut self, cx: &mut Context<Self>) {
        drop(self.tick_task.take());
        self.session_counter = self.session_counter.saturating_add(1);
        let session_id = match SessionId::new(format!("local-{}", self.session_counter)) {
            Ok(id) => id,
            Err(err) => {
                self.chat_error = Some(err.to_string());
                self.state.set_agent_status(AgentStatus::Disconnected);
                cx.notify();
                return;
            }
        };

        let engine_mode = self.state.selected_engine();
        let adapter = build_adapter(engine_mode);
        let workspace_dir = self.state.workspace_dir().map(Path::to_path_buf);

        let result = match self.chat.as_mut() {
            Some(chat) => chat.restart(session_id, adapter, workspace_dir),
            None => ChatController::start(session_id, adapter, workspace_dir).map(|controller| {
                self.chat = Some(controller);
            }),
        };

        match result {
            Ok(()) => {
                self.state.set_agent_status(status_for_engine(engine_mode));
                self.chat_error = None;
                self.recoverable_errors.clear();
                self.start_tick_loop(cx);
            }
            Err(err) => {
                self.state.set_agent_status(AgentStatus::Disconnected);
                self.chat_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn start_tick_loop(&mut self, cx: &mut Context<Self>) {
        drop(self.tick_task.take());
        if !self.is_chat_busy() {
            return;
        }

        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHAT_TICK_INTERVAL).await;
                let keep_going = this.update(cx, |shell, cx| shell.tick_chat(cx));
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        });
        self.tick_task = Some(task);
    }

    fn tick_chat(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(chat) = self.chat.as_mut() else {
            return false;
        };
        if !chat.is_busy() {
            return false;
        }

        let keep_going = match chat.tick() {
            Ok(report) => {
                self.recoverable_errors.extend(report.recoverable_errors);
                self.message_scroll.scroll_to_bottom();
                chat.is_busy()
            }
            Err(err) => {
                self.state.set_agent_status(AgentStatus::Disconnected);
                self.chat_error = Some(err.to_string());
                false
            }
        };
        cx.notify();
        keep_going
    }

    fn group_focus(&self, group: NavGroupId) -> &FocusHandle {
        match group {
            NavGroupId::Workspace => &self.workspace_group_focus,
            NavGroupId::System => &self.system_group_focus,
        }
    }

    pub fn set_nav_group_expanded(
        &mut self,
        group: NavGroupId,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.ui_state.set_group_expanded(group, expanded) {
            return;
        }
        // Keep focus on the disclosure header when collapsing so hiding a
        // focused child route item never strands keyboard shortcuts.
        if !expanded {
            self.group_focus(group).focus(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_nav_group(
        &mut self,
        group: NavGroupId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expanded = self.ui_state.toggle_group(group);
        if !expanded {
            self.group_focus(group).focus(window, cx);
        }
        cx.notify();
    }

    pub fn navigate_to(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_route() != route {
            self.state.navigate(route);
            // Refocus root so keyboard shortcuts remain active after unmounting
            // a focused control inside the previous view.
            self.root_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn handle_composer_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if key == "escape" {
            self.root_focus.focus(window, cx);
            cx.notify();
            return;
        }

        if key == "tab" || mods.control || mods.alt || mods.platform {
            return;
        }

        if key == "enter" {
            if mods.shift {
                self.state.append_newline();
                self.clear_transient_chat_error();
                cx.notify();
            } else {
                self.send_draft(cx);
            }
            return;
        }

        if key == "backspace" {
            self.state.backspace_draft();
            self.clear_transient_chat_error();
            cx.notify();
            return;
        }

        if let Some(ch) = &event.keystroke.key_char {
            self.state.append_draft(ch);
            self.clear_transient_chat_error();
            cx.notify();
        }
    }

    fn route_icon(route: Route) -> Icon {
        match route {
            Route::Overview => Icon::LayoutGrid,
            Route::Conversation => Icon::MessagesSquare,
            Route::Settings => Icon::Settings,
        }
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let active_route = self.state.active_route();
        let execution_label = self.state.execution_mode().label();
        let agent_label = self.state.agent_status().label();

        let mut nav_groups = div().flex().flex_col().gap(px(theme.space_4));
        for group in NavGroupId::ALL {
            let is_expanded = self.ui_state.is_group_expanded(group);
            let collapsed_active_label = self
                .ui_state
                .active_route_in_collapsed_group(group, active_route)
                .map(Route::label);

            let items = if is_expanded {
                group
                    .routes()
                    .iter()
                    .map(|&route| {
                        nav_item(
                            route.id(),
                            route.label(),
                            route.shortcut_hint(),
                            Self::route_icon(route),
                            active_route == route,
                            &theme,
                            cx.listener(move |this, _, window, cx| {
                                this.navigate_to(route, window, cx);
                            }),
                        )
                        .into_any_element()
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let shell_entity = cx.entity().downgrade();
            nav_groups = nav_groups.child(nav_group(
                group.id(),
                group.label(),
                is_expanded,
                collapsed_active_label,
                self.group_focus(group),
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.toggle_nav_group(group, window, cx);
                }),
                move |expanded, window, cx| {
                    let _ = shell_entity.update(cx, |this, cx| {
                        this.set_nav_group_expanded(group, expanded, window, cx);
                    });
                },
                items,
            ));
        }

        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(theme.space_5))
                    .p(px(theme.space_4))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(theme.space_3))
                            .child(pond_mark_badge(34.0, 20.0, theme.radius_md, &theme))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(FONT_CARD_TITLE))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Pond"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(FONT_CAPTION))
                                            .text_color(theme.text_muted)
                                            .child("Workspace"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("primary-nav")
                            .role(Role::Navigation)
                            .aria_label("Primary navigation")
                            .child(nav_groups),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .p(px(theme.space_4))
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(theme.space_1))
                    .child(
                        div()
                            .text_size(px(FONT_META))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_muted)
                            .child("EXECUTION MODE"),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child(execution_label),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .text_color(theme.text_muted)
                            .child(format!("No sandbox · {agent_label}")),
                    ),
            )
    }

    fn render_content(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let is_scrollable_page =
            matches!(self.state.active_route(), Route::Overview | Route::Settings);

        let body = match self.state.active_route() {
            Route::Overview => {
                overview::render_overview(&self.state, &theme, cx).into_any_element()
            }
            Route::Conversation => {
                let adapter_info = self.chat.as_ref().map(ChatController::adapter_info);
                let assistant_label = adapter_info
                    .map(|info| info.display_name)
                    .unwrap_or_else(|| self.state.selected_engine().label());
                let is_simulated = adapter_info
                    .map(|info| info.is_simulated)
                    .unwrap_or(self.state.selected_engine() == EngineMode::Mock);

                let chat_snapshot = ChatViewSnapshot {
                    messages: self.chat.as_ref().map_or(&[], ChatController::messages),
                    streaming_text: self
                        .chat
                        .as_ref()
                        .map_or("", ChatController::streaming_text),
                    phase: self.chat.as_ref().map(ChatController::phase),
                    is_busy: self.is_chat_busy(),
                    is_failed: self.chat.as_ref().is_some_and(ChatController::is_failed),
                    assistant_label,
                    is_simulated,
                    error: self.chat_error.as_deref(),
                    recoverable_errors: &self.recoverable_errors,
                    scroll_handle: &self.message_scroll,
                };
                conversation::render_conversation(
                    &self.state,
                    chat_snapshot,
                    &theme,
                    &self.composer_focus,
                    window,
                    cx,
                )
                .into_any_element()
            }
            Route::Settings => settings::render_settings(&self.state, &theme).into_any_element(),
        };

        let mut container = div()
            .id("pond-main")
            .flex_1()
            .min_w_0()
            .h_full()
            .role(Role::Main)
            .aria_label("Pond workspace")
            .p(px(theme.space_6))
            .bg(theme.app_bg);

        if is_scrollable_page {
            container = container.overflow_y_scroll();
        } else {
            container = container.overflow_hidden();
        }

        container.child(body)
    }
}

impl Render for PondShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let sidebar = self.render_sidebar(cx);
        let content = self.render_content(window, cx);
        let pending_permission = self
            .chat
            .as_ref()
            .and_then(ChatController::pending_permission)
            .cloned();

        let mut root = div()
            .id("pond-root")
            .relative()
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.app_bg)
            .text_color(theme.text_primary)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| {
                window.focus_prev(cx);
            }))
            .on_action(cx.listener(|this, _: &GoOverview, window, cx| {
                this.navigate_to(Route::Overview, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoConversation, window, cx| {
                this.navigate_to(Route::Conversation, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoSettings, window, cx| {
                this.navigate_to(Route::Settings, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Quit, _, cx| {
                this.shutdown_chat();
                cx.quit();
            }))
            .child(sidebar)
            .child(content);

        if let Some(prompt) = pending_permission {
            let approve_id = prompt.request_id.clone();
            let deny_id = prompt.request_id.clone();
            let cwd = self.state.workspace_label().to_string();
            root = root.child(permission_dialog(
                &prompt,
                &cwd,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.resolve_permission(approve_id.clone(), PermissionDecision::Approve, cx);
                }),
                cx.listener(move |this, _, _, cx| {
                    this.resolve_permission(deny_id.clone(), PermissionDecision::Deny, cx);
                }),
            ));
        }

        root
    }
}

fn default_config_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("POND_CONFIG")
        && !explicit.is_empty()
    {
        return Some(PathBuf::from(explicit));
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("pond").join("pond.toml"));
    }
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("pond")
                .join("pond.toml")
        })
}

fn load_initial_state(fallback_cwd: Option<PathBuf>) -> (AppState, Option<String>) {
    let Some(path) = default_config_path() else {
        return (AppState::new(fallback_cwd), None);
    };
    match load_config(&path) {
        Ok(outcome) => match AppState::from_load_outcome(outcome, fallback_cwd.clone()) {
            Ok(state) => (state, None),
            Err(err) => (AppState::new(fallback_cwd), Some(err.to_string())),
        },
        Err(err) => (AppState::new(fallback_cwd), Some(err.to_string())),
    }
}

fn build_adapter(mode: EngineMode) -> Box<dyn AgentAdapter> {
    match mode {
        EngineMode::Goose => Box::new(GooseAcpAdapter::default()),
        EngineMode::Mock => Box::new(MockAdapter::new(MockScenario::default_offline())),
    }
}

fn status_for_engine(mode: EngineMode) -> AgentStatus {
    match mode {
        EngineMode::Goose => AgentStatus::GooseAcp,
        EngineMode::Mock => AgentStatus::MockSimulated,
    }
}

fn start_chat_for_state(
    state: &mut AppState,
    session_counter: u64,
) -> (
    Option<ChatController<Box<dyn AgentAdapter>>>,
    Option<String>,
) {
    let engine_mode = state.selected_engine();
    let workspace_dir = state.workspace_dir().map(Path::to_path_buf);
    let chat_result = SessionId::new(format!("local-{session_counter}"))
        .map_err(CoordinatorError::from)
        .and_then(|id| ChatController::start(id, build_adapter(engine_mode), workspace_dir));

    match chat_result {
        Ok(controller) => {
            state.set_agent_status(status_for_engine(engine_mode));
            (Some(controller), None)
        }
        Err(err) => {
            state.set_agent_status(AgentStatus::Disconnected);
            (None, Some(err.to_string()))
        }
    }
}
