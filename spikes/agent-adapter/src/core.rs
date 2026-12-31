//! Engine-independent agent contracts owned by Pond.
//!
//! Zero imports from `agent-client-protocol` or Goose belong in this module.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// Metadata returned by an engine during connection initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    pub name: String,
    pub title: Option<String>,
    pub version: Option<String>,
    pub protocol_version: String,
    pub supports_load_session: bool,
}

/// Opaque session identifier assigned by an engine adapter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(pub String);

/// Normalized execution status for an agent tool invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

/// Engine-independent events delivered to Pond Core / UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    TextChunk(String),
    ThoughtChunk(String),
    ToolActivity {
        id: String,
        title: String,
        status: ToolStatus,
    },
    PermissionRequested {
        id: String,
        title: String,
    },
    Completed {
        stop_reason: String,
    },
    Failed(String),
}

/// Human/policy decision returned in response to a permission request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    AllowOnce,
    Deny,
}

/// Request metadata passed to Pond's permission callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPrompt {
    pub id: String,
    pub title: String,
}

/// Result of a single prompt turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnOutcome {
    pub stop_reason: String,
}

/// Classified errors surfaced across the adapter boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    BinaryNotFound { binary: String },
    SpawnFailed(String),
    Protocol(String),
    ProcessExitedUnexpectedly(String),
    Cancelled,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::BinaryNotFound { binary } => {
                write!(f, "engine binary not found: {binary}")
            }
            EngineError::SpawnFailed(msg) => write!(f, "failed to launch engine: {msg}"),
            EngineError::Protocol(msg) => write!(f, "protocol error: {msg}"),
            EngineError::ProcessExitedUnexpectedly(msg) => {
                write!(f, "engine process exited unexpectedly: {msg}")
            }
            EngineError::Cancelled => write!(f, "turn cancelled"),
        }
    }
}

impl std::error::Error for EngineError {}

/// Callback receiving normalized streaming events.
pub type EventSink = Arc<dyn Fn(EngineEvent) + Send + Sync>;

/// Callback returning explicit permission approval or denial.
pub type PermissionHandler = Arc<dyn Fn(PermissionPrompt) -> PermissionDecision + Send + Sync>;

/// Generic subprocess launch configuration decoupled from any single engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubprocessSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Options for executing a single spike session run.
#[derive(Clone)]
pub struct RunOptions {
    pub cwd: PathBuf,
    pub prompt: Option<String>,
    pub cancel_after_first_chunk: bool,
    pub on_event: EventSink,
    pub on_permission: PermissionHandler,
}

/// Summary of an initialization probe (and optional session/prompt execution).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub engine: EngineInfo,
    pub session_id: Option<SessionId>,
    pub session_error: Option<String>,
    pub turn_outcome: Option<TurnOutcome>,
}
