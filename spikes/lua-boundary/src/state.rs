//! Rust-owned application state and validated configuration schema.
//!
//! Zero `mlua` imports belong in this module.

use serde::{Deserialize, Serialize};

pub const MIN_SIDEBAR_WIDTH: u16 = 120;
pub const MAX_SIDEBAR_WIDTH: u16 = 480;
pub const MAX_COMMANDS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    Overview,
    Conversation,
    Settings,
}

impl ViewKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewKind::Overview => "overview",
            ViewKind::Conversation => "conversation",
            ViewKind::Settings => "settings",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeConfig {
    pub background: String,
    pub surface: String,
    pub accent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutConfig {
    pub sidebar_width: u16,
    pub show_status_bar: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandBinding {
    pub name: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiConfig {
    pub title: String,
    pub initial_view: ViewKind,
    pub theme: ThemeConfig,
    pub layout: LayoutConfig,
    #[serde(default)]
    pub commands: Vec<CommandBinding>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            title: "Pond".to_string(),
            initial_view: ViewKind::Overview,
            theme: ThemeConfig {
                background: "#18181b".to_string(),
                surface: "#202024".to_string(),
                accent: "#7aa2f7".to_string(),
            },
            layout: LayoutConfig {
                sidebar_width: 220,
                show_status_bar: true,
            },
            commands: Vec::new(),
        }
    }
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl UiConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("title cannot be empty".to_string());
        }
        for (label, color) in [
            ("theme.background", self.theme.background.as_str()),
            ("theme.surface", self.theme.surface.as_str()),
            ("theme.accent", self.theme.accent.as_str()),
        ] {
            if !is_hex_color(color) {
                return Err(format!(
                    "{label} must be a #RRGGBB hex color, got '{color}'"
                ));
            }
        }
        if !(MIN_SIDEBAR_WIDTH..=MAX_SIDEBAR_WIDTH).contains(&self.layout.sidebar_width) {
            return Err(format!(
                "layout.sidebar_width must be in {MIN_SIDEBAR_WIDTH}..={MAX_SIDEBAR_WIDTH}, got {}",
                self.layout.sidebar_width
            ));
        }
        if self.commands.len() > MAX_COMMANDS {
            return Err(format!(
                "commands cannot exceed {MAX_COMMANDS} entries, got {}",
                self.commands.len()
            ));
        }
        Ok(())
    }
}

/// Action returned by a constrained Lua extension command.
/// Rust validates and applies it; Lua never mutates `AppState` directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExtensionAction {
    Noop,
    SetView { view: ViewKind },
    AdjustCounter { delta: i32 },
    Notify { message: String },
}

/// Rust-owned application state preserved across configuration reloads.
#[derive(Debug, Clone)]
pub struct AppState {
    pub active_view: ViewKind,
    pub counter: i32,
    pub workspace_label: String,
    pub config: UiConfig,
    pub reload_count: u64,
    pub last_error: Option<String>,
    pub notifications: Vec<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            active_view: ViewKind::Overview,
            counter: 0,
            workspace_label: "default".to_string(),
            config: UiConfig::default(),
            reload_count: 0,
            last_error: None,
            notifications: Vec::new(),
        }
    }
}

impl AppState {
    pub fn apply_config(&mut self, config: UiConfig) {
        self.config = config;
        self.reload_count = self.reload_count.saturating_add(1);
        self.last_error = None;
    }

    pub fn record_error(&mut self, message: String) {
        self.last_error = Some(message);
    }

    pub fn apply_action(&mut self, action: ExtensionAction) {
        match action {
            ExtensionAction::Noop => {}
            ExtensionAction::SetView { view } => self.active_view = view,
            ExtensionAction::AdjustCounter { delta } => {
                self.counter = self.counter.saturating_add(delta);
            }
            ExtensionAction::Notify { message } => self.notifications.push(message),
        }
    }
}
