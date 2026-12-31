use std::path::PathBuf;

use crate::route::Route;

const MAX_DRAFT_CHARS: usize = 4_000;
const FALLBACK_WORKSPACE_LABEL: &str = "Workspace not set";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Disconnected,
}

impl AgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            AgentStatus::Disconnected => "No agent connected",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            AgentStatus::Disconnected => {
                "Agent adapters are not connected in this foundation slice."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMode {
    HostEnvironment,
}

impl ExecutionMode {
    pub fn label(self) -> &'static str {
        match self {
            ExecutionMode::HostEnvironment => "Host environment",
        }
    }

    pub fn isolation_note(self) -> &'static str {
        match self {
            ExecutionMode::HostEnvironment => {
                "Runs in the user's host environment (no sandbox isolation)."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    active_route: Route,
    workspace_label: String,
    agent_status: AgentStatus,
    execution_mode: ExecutionMode,
    conversation_draft: String,
    send_notice_visible: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(std::env::current_dir().ok())
    }
}

impl AppState {
    pub fn new(workspace_dir: Option<PathBuf>) -> Self {
        let workspace_label = workspace_dir
            .map(|path| path.to_string_lossy().into_owned())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| FALLBACK_WORKSPACE_LABEL.to_string());

        Self {
            active_route: Route::Overview,
            workspace_label,
            agent_status: AgentStatus::Disconnected,
            execution_mode: ExecutionMode::HostEnvironment,
            conversation_draft: String::new(),
            send_notice_visible: false,
        }
    }

    pub fn active_route(&self) -> Route {
        self.active_route
    }

    pub fn navigate(&mut self, route: Route) {
        self.active_route = route;
    }

    pub fn workspace_label(&self) -> &str {
        &self.workspace_label
    }

    pub fn agent_status(&self) -> AgentStatus {
        self.agent_status
    }

    pub fn execution_mode(&self) -> ExecutionMode {
        self.execution_mode
    }

    pub fn conversation_draft(&self) -> &str {
        &self.conversation_draft
    }

    pub fn has_draft(&self) -> bool {
        !self.conversation_draft.is_empty()
    }

    pub fn send_notice_visible(&self) -> bool {
        self.send_notice_visible
    }

    pub fn append_draft(&mut self, text: &str) {
        let mut current_chars = self.conversation_draft.chars().count();
        let mut changed = false;

        for ch in text.chars() {
            if current_chars >= MAX_DRAFT_CHARS {
                break;
            }
            if ch.is_control() && ch != '\n' {
                continue;
            }
            self.conversation_draft.push(ch);
            current_chars += 1;
            changed = true;
        }

        if changed {
            self.send_notice_visible = false;
        }
    }

    pub fn append_newline(&mut self) {
        self.append_draft("\n");
    }

    pub fn backspace_draft(&mut self) {
        if self.conversation_draft.pop().is_some() {
            self.send_notice_visible = false;
        }
    }

    pub fn clear_draft(&mut self) {
        self.conversation_draft.clear();
        self.send_notice_visible = false;
    }

    /// Always returns `false` while no agent is connected. Keeps the draft intact
    /// and surfaces an honest notice when the user attempts to submit text.
    pub fn attempt_send_draft(&mut self) -> bool {
        if !self.conversation_draft.trim().is_empty() {
            self.send_notice_visible = true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_reflect_disconnected_host_foundation() {
        let state = AppState::new(Some(PathBuf::from("/tmp/example-workspace")));
        assert_eq!(state.active_route(), Route::Overview);
        assert_eq!(state.agent_status(), AgentStatus::Disconnected);
        assert_eq!(state.execution_mode(), ExecutionMode::HostEnvironment);
        assert_eq!(state.workspace_label(), "/tmp/example-workspace");
        assert!(!state.has_draft());
        assert!(!state.send_notice_visible());
    }

    #[test]
    fn missing_workspace_falls_back_gracefully() {
        let state = AppState::new(None);
        assert_eq!(state.workspace_label(), FALLBACK_WORKSPACE_LABEL);

        let empty = AppState::new(Some(PathBuf::from("")));
        assert_eq!(empty.workspace_label(), FALLBACK_WORKSPACE_LABEL);
    }

    #[test]
    fn navigation_switches_routes_and_preserves_draft() {
        let mut state = AppState::new(None);
        state.navigate(Route::Conversation);
        assert_eq!(state.active_route(), Route::Conversation);

        state.append_draft("local note");
        state.navigate(Route::Settings);
        assert_eq!(state.active_route(), Route::Settings);
        assert_eq!(state.conversation_draft(), "local note");

        state.navigate(Route::Overview);
        assert_eq!(state.active_route(), Route::Overview);
        assert_eq!(state.conversation_draft(), "local note");
    }

    #[test]
    fn draft_editing_filters_controls_and_supports_backspace_and_clear() {
        let mut state = AppState::new(None);
        state.append_draft("hi\r\t\0!");
        assert_eq!(state.conversation_draft(), "hi!");
        assert!(state.has_draft());

        state.backspace_draft();
        assert_eq!(state.conversation_draft(), "hi");

        state.clear_draft();
        assert_eq!(state.conversation_draft(), "");
        assert!(!state.has_draft());
    }

    #[test]
    fn draft_supports_multiline_newlines_and_rejects_blank_send() {
        let mut state = AppState::new(None);
        state.append_draft("line 1");
        state.append_newline();
        state.append_draft("line 2");
        assert_eq!(state.conversation_draft(), "line 1\nline 2");

        state.backspace_draft();
        state.append_draft("3");
        assert_eq!(state.conversation_draft(), "line 1\nline 3");

        state.clear_draft();
        state.append_newline();
        state.append_draft("   ");
        assert!(!state.attempt_send_draft());
        assert!(!state.send_notice_visible());
    }

    #[test]
    fn draft_respects_max_character_limit() {
        let mut state = AppState::new(None);
        let oversized = "a".repeat(MAX_DRAFT_CHARS + 50);
        state.append_draft(&oversized);
        assert_eq!(state.conversation_draft().chars().count(), MAX_DRAFT_CHARS);
    }

    #[test]
    fn attempt_send_never_fakes_response_and_preserves_draft() {
        let mut state = AppState::new(None);
        assert!(!state.attempt_send_draft());
        assert!(!state.send_notice_visible());

        state.append_draft("   ");
        assert!(!state.attempt_send_draft());
        assert!(!state.send_notice_visible());

        state.clear_draft();
        state.append_draft("hello");
        assert!(!state.attempt_send_draft());
        assert!(state.send_notice_visible());
        assert_eq!(state.conversation_draft(), "hello");
        assert_eq!(state.agent_status(), AgentStatus::Disconnected);

        state.backspace_draft();
        assert!(!state.send_notice_visible());
    }
}
