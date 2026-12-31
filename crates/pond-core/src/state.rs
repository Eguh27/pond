use std::path::{Path, PathBuf};

use crate::config::{ConfigError, ConfigSource, EngineMode, PondConfig, validate_workspace_dir};
use crate::config_store::ConfigLoadOutcome;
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

/// Point-in-time snapshot of non-secret runtime execution context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionContext {
    pub selected_engine: EngineMode,
    pub agent_status: AgentStatus,
    pub execution_mode: ExecutionMode,
    pub workspace_dir: Option<PathBuf>,
    pub config_source: ConfigSource,
}

impl ExecutionContext {
    pub fn is_sandboxed(&self) -> bool {
        false
    }

    pub fn isolation_note(&self) -> &'static str {
        self.execution_mode.isolation_note()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    config: PondConfig,
    config_source: ConfigSource,
    active_route: Route,
    runtime_workspace_dir: Option<PathBuf>,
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
        let normalized_dir = normalize_runtime_workspace(workspace_dir);
        let workspace_label = format_workspace_label(normalized_dir.as_deref());

        Self {
            config: PondConfig::default(),
            config_source: ConfigSource::InMemoryDefault,
            active_route: Route::Overview,
            runtime_workspace_dir: normalized_dir,
            workspace_label,
            agent_status: AgentStatus::Disconnected,
            execution_mode: ExecutionMode::HostEnvironment,
            conversation_draft: String::new(),
            send_notice_visible: false,
        }
    }

    pub fn from_config(
        config: PondConfig,
        config_source: ConfigSource,
        fallback_workspace_dir: Option<PathBuf>,
    ) -> Result<Self, ConfigError> {
        config.validate()?;
        let effective_dir = config
            .workspace_dir
            .clone()
            .or_else(|| normalize_runtime_workspace(fallback_workspace_dir));
        let workspace_label = format_workspace_label(effective_dir.as_deref());

        Ok(Self {
            config,
            config_source,
            active_route: Route::Overview,
            runtime_workspace_dir: effective_dir,
            workspace_label,
            agent_status: AgentStatus::Disconnected,
            execution_mode: ExecutionMode::HostEnvironment,
            conversation_draft: String::new(),
            send_notice_visible: false,
        })
    }

    pub fn from_load_outcome(
        outcome: ConfigLoadOutcome,
        fallback_workspace_dir: Option<PathBuf>,
    ) -> Result<Self, ConfigError> {
        let source = outcome.source();
        Self::from_config(outcome.into_config(), source, fallback_workspace_dir)
    }

    pub fn config(&self) -> &PondConfig {
        &self.config
    }

    pub fn config_source(&self) -> &ConfigSource {
        &self.config_source
    }

    pub fn config_path(&self) -> Option<&Path> {
        self.config_source.path()
    }

    pub fn selected_engine(&self) -> EngineMode {
        self.config.engine
    }

    /// Explicitly updates the selected engine without starting an adapter or falling back.
    pub fn select_engine(&mut self, engine: EngineMode) {
        self.config.engine = engine;
    }

    pub fn active_route(&self) -> Route {
        self.active_route
    }

    pub fn navigate(&mut self, route: Route) {
        self.active_route = route;
    }

    pub fn workspace_dir(&self) -> Option<&Path> {
        self.runtime_workspace_dir.as_deref()
    }

    pub fn workspace_label(&self) -> &str {
        &self.workspace_label
    }

    /// Validates and updates the configured workspace path in memory without writing disk.
    pub fn set_configured_workspace_dir(
        &mut self,
        workspace_dir: Option<PathBuf>,
        fallback_workspace_dir: Option<PathBuf>,
    ) -> Result<(), ConfigError> {
        if let Some(dir) = &workspace_dir {
            validate_workspace_dir(dir)?;
        }
        self.config.workspace_dir = workspace_dir;
        let effective_dir = self
            .config
            .workspace_dir
            .clone()
            .or_else(|| normalize_runtime_workspace(fallback_workspace_dir));
        self.workspace_label = format_workspace_label(effective_dir.as_deref());
        self.runtime_workspace_dir = effective_dir;
        Ok(())
    }

    pub fn agent_status(&self) -> AgentStatus {
        self.agent_status
    }

    pub fn execution_mode(&self) -> ExecutionMode {
        self.execution_mode
    }

    pub fn execution_context(&self) -> ExecutionContext {
        ExecutionContext {
            selected_engine: self.config.engine,
            agent_status: self.agent_status,
            execution_mode: self.execution_mode,
            workspace_dir: self.runtime_workspace_dir.clone(),
            config_source: self.config_source.clone(),
        }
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

fn normalize_runtime_workspace(dir: Option<PathBuf>) -> Option<PathBuf> {
    dir.filter(|path| !path.as_os_str().is_empty())
}

fn format_workspace_label(dir: Option<&Path>) -> String {
    dir.map(|path| path.to_string_lossy().into_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| FALLBACK_WORKSPACE_LABEL.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CURRENT_SCHEMA_VERSION;

    #[test]
    fn defaults_reflect_disconnected_host_foundation() {
        let state = AppState::new(Some(PathBuf::from("/tmp/example-workspace")));
        assert_eq!(state.active_route(), Route::Overview);
        assert_eq!(state.agent_status(), AgentStatus::Disconnected);
        assert_eq!(state.execution_mode(), ExecutionMode::HostEnvironment);
        assert_eq!(state.selected_engine(), EngineMode::Goose);
        assert_eq!(state.config_source(), &ConfigSource::InMemoryDefault);
        assert_eq!(state.config_path(), None);
        assert_eq!(
            state.workspace_dir(),
            Some(Path::new("/tmp/example-workspace"))
        );
        assert_eq!(state.workspace_label(), "/tmp/example-workspace");
        assert!(!state.has_draft());
        assert!(!state.send_notice_visible());
    }

    #[test]
    fn from_config_separates_persistent_config_and_runtime_state() {
        let cfg = PondConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            engine: EngineMode::Mock,
            workspace_dir: None,
        };
        let path = PathBuf::from("/tmp/pond-cfg/pond.toml");
        let mut state = AppState::from_config(
            cfg.clone(),
            ConfigSource::File(path.clone()),
            Some(PathBuf::from("/tmp/fallback-cwd")),
        )
        .unwrap();

        assert_eq!(state.config(), &cfg);
        assert_eq!(state.config_path(), Some(path.as_path()));
        assert_eq!(state.workspace_dir(), Some(Path::new("/tmp/fallback-cwd")));
        assert_eq!(state.workspace_label(), "/tmp/fallback-cwd");

        // Runtime mutations must not leak into persistent config.
        state.navigate(Route::Conversation);
        state.append_draft("transient draft");
        state.attempt_send_draft();
        assert_eq!(state.config(), &cfg);
        assert_eq!(state.config().workspace_dir, None);

        let ctx = state.execution_context();
        assert_eq!(ctx.selected_engine, EngineMode::Mock);
        assert_eq!(ctx.agent_status, AgentStatus::Disconnected);
        assert_eq!(ctx.execution_mode, ExecutionMode::HostEnvironment);
        assert_eq!(ctx.workspace_dir, Some(PathBuf::from("/tmp/fallback-cwd")));
        assert_eq!(ctx.config_source, ConfigSource::File(path));
        assert!(!ctx.is_sandboxed());
        assert_eq!(
            ctx.isolation_note(),
            ExecutionMode::HostEnvironment.isolation_note()
        );
    }

    #[test]
    fn from_config_rejects_invalid_config_and_preserves_explicit_engine_selection() {
        let invalid = PondConfig {
            schema_version: 99,
            engine: EngineMode::Goose,
            workspace_dir: None,
        };
        assert!(matches!(
            AppState::from_config(invalid, ConfigSource::InMemoryDefault, None),
            Err(ConfigError::UnsupportedSchemaVersion { found: 99, .. })
        ));

        let mut state = AppState::new(Some(PathBuf::from("/tmp/init")));
        assert_eq!(state.selected_engine(), EngineMode::Goose);
        state.select_engine(EngineMode::Mock);
        assert_eq!(state.selected_engine(), EngineMode::Mock);
        assert_eq!(state.agent_status(), AgentStatus::Disconnected);

        assert!(matches!(
            state.set_configured_workspace_dir(Some(PathBuf::from("relative/path")), None),
            Err(ConfigError::InvalidWorkspaceDir { .. })
        ));
        assert_eq!(state.config().workspace_dir, None);
        assert_eq!(state.workspace_dir(), Some(Path::new("/tmp/init")));

        state
            .set_configured_workspace_dir(Some(PathBuf::from("/tmp/configured")), None)
            .unwrap();
        assert_eq!(
            state.config().workspace_dir,
            Some(PathBuf::from("/tmp/configured"))
        );
        assert_eq!(state.workspace_dir(), Some(Path::new("/tmp/configured")));
    }

    #[test]
    fn from_load_outcome_uses_configured_workspace_or_fallback() {
        let path = PathBuf::from("/tmp/missing/pond.toml");
        let missing = ConfigLoadOutcome::DefaultMissing {
            config: PondConfig::default(),
            path: path.clone(),
        };
        let state = AppState::from_load_outcome(missing, Some(PathBuf::from("/tmp/cwd"))).unwrap();
        assert_eq!(state.config_source(), &ConfigSource::DefaultMissing(path));
        assert_eq!(state.selected_engine(), EngineMode::Goose);
        assert_eq!(state.workspace_dir(), Some(Path::new("/tmp/cwd")));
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
