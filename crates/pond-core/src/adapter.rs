use std::fmt;
use std::path::PathBuf;

use crate::config::EngineMode;
use crate::session_event::{
    PermissionDecision, PermissionPrompt, SessionFailure, SessionId, ToolActivityRecord,
};

pub const MAX_EVENT_BATCH: usize = 128;

/// Descriptive identity for an adapter implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterInfo {
    pub display_name: &'static str,
    pub is_simulated: bool,
}

/// Opaque handle binding operations to one Pond session and start generation.
///
/// Generation tagging prevents stale handles from affecting restarted sessions.
/// Any engine-native session identifier stays private to the concrete adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterHandle {
    session_id: SessionId,
    generation: u64,
}

impl AdapterHandle {
    pub fn new(session_id: SessionId, generation: u64) -> Self {
        Self {
            session_id,
            generation,
        }
    }

    pub fn session_id(&self) -> &SessionId {
        &self.session_id
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// Engine-independent event emitted by an `AgentAdapter` for a specific `SessionId`
/// and handle generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterEvent {
    pub session_id: SessionId,
    pub generation: u64,
    pub kind: AdapterEventKind,
}

/// Normalized adapter event kinds.
///
/// `ThoughtChunk`, `ToolActivity`, `PermissionRequested`, and `RecoverableError`
/// remain runtime-only and are never persisted by `pond-core`'s transcript store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterEventKind {
    Initialized,
    TextChunk { delta: String },
    ThoughtChunk { delta: String },
    ToolActivity(ToolActivityRecord),
    PermissionRequested(PermissionPrompt),
    Completed,
    Cancelled,
    RecoverableError { message: String },
    TerminalFailure(SessionFailure),
}

/// Typed adapter errors. Never echoes raw prompts, chunks, transport payloads, or secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    NotFound {
        detail: &'static str,
    },
    NotConfigured {
        detail: &'static str,
    },
    EngineNotImplemented {
        engine: EngineMode,
    },
    PermissionDenied {
        detail: &'static str,
    },
    Timeout {
        detail: &'static str,
    },
    ProcessExited {
        code: Option<i32>,
        detail: &'static str,
    },
    ProtocolError {
        detail: &'static str,
    },
    InvalidHandle,
    InvalidState {
        detail: &'static str,
    },
    InvalidInput {
        field: &'static str,
        reason: &'static str,
    },
    PayloadLimitExceeded {
        field: &'static str,
        limit_bytes: usize,
    },
    EventBatchLimitExceeded {
        limit: usize,
    },
    QueueLimitExceeded {
        limit: usize,
    },
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdapterError::NotFound { detail } => write!(f, "agent engine not found: {detail}"),
            AdapterError::NotConfigured { detail } => {
                write!(f, "agent engine not configured: {detail}")
            }
            AdapterError::EngineNotImplemented { engine } => {
                write!(
                    f,
                    "agent engine `{}` adapter is not implemented in this slice",
                    engine.id()
                )
            }
            AdapterError::PermissionDenied { detail } => {
                write!(f, "agent permission denied: {detail}")
            }
            AdapterError::Timeout { detail } => write!(f, "agent operation timed out: {detail}"),
            AdapterError::ProcessExited { code, detail } => match code {
                Some(code) => write!(f, "agent process exited with code {code}: {detail}"),
                None => write!(f, "agent process exited unexpectedly: {detail}"),
            },
            AdapterError::ProtocolError { detail } => write!(f, "agent protocol error: {detail}"),
            AdapterError::InvalidHandle => {
                write!(f, "adapter handle is invalid, stale, or already shut down")
            }
            AdapterError::InvalidState { detail } => write!(f, "invalid adapter state: {detail}"),
            AdapterError::InvalidInput { field, reason } => {
                write!(f, "invalid adapter input `{field}`: {reason}")
            }
            AdapterError::PayloadLimitExceeded { field, limit_bytes } => {
                write!(
                    f,
                    "adapter payload `{field}` exceeds limit of {limit_bytes} bytes"
                )
            }
            AdapterError::EventBatchLimitExceeded { limit } => {
                write!(f, "adapter event batch exceeded limit of {limit} events")
            }
            AdapterError::QueueLimitExceeded { limit } => {
                write!(f, "adapter event queue exceeded limit of {limit} events")
            }
        }
    }
}

impl std::error::Error for AdapterError {}

/// Synchronous, engine-independent boundary between Pond Core and concrete agent adapters.
///
/// Implementations translate engine-specific operations and output into Pond-owned
/// events and typed errors without owning `Session` lifecycle transitions or
/// transcript persistence.
pub trait AgentAdapter {
    fn engine_mode(&self) -> EngineMode;
    fn info(&self) -> AdapterInfo;
    fn start_session(
        &mut self,
        session_id: SessionId,
        workspace_dir: Option<PathBuf>,
    ) -> Result<AdapterHandle, AdapterError>;
    fn submit_prompt(&mut self, handle: &AdapterHandle, prompt: String)
    -> Result<(), AdapterError>;
    fn resolve_permission(
        &mut self,
        handle: &AdapterHandle,
        request_id: String,
        decision: PermissionDecision,
    ) -> Result<(), AdapterError>;
    fn request_cancel(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError>;
    fn poll_events(
        &mut self,
        handle: &AdapterHandle,
        max_events: usize,
    ) -> Result<Vec<AdapterEvent>, AdapterError>;
    fn shutdown_session(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError>;
}

impl AgentAdapter for Box<dyn AgentAdapter> {
    fn engine_mode(&self) -> EngineMode {
        (**self).engine_mode()
    }

    fn info(&self) -> AdapterInfo {
        (**self).info()
    }

    fn start_session(
        &mut self,
        session_id: SessionId,
        workspace_dir: Option<PathBuf>,
    ) -> Result<AdapterHandle, AdapterError> {
        (**self).start_session(session_id, workspace_dir)
    }

    fn submit_prompt(
        &mut self,
        handle: &AdapterHandle,
        prompt: String,
    ) -> Result<(), AdapterError> {
        (**self).submit_prompt(handle, prompt)
    }

    fn resolve_permission(
        &mut self,
        handle: &AdapterHandle,
        request_id: String,
        decision: PermissionDecision,
    ) -> Result<(), AdapterError> {
        (**self).resolve_permission(handle, request_id, decision)
    }

    fn request_cancel(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        (**self).request_cancel(handle)
    }

    fn poll_events(
        &mut self,
        handle: &AdapterHandle,
        max_events: usize,
    ) -> Result<Vec<AdapterEvent>, AdapterError> {
        (**self).poll_events(handle, max_events)
    }

    fn shutdown_session(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        (**self).shutdown_session(handle)
    }
}

/// Explicit engine-selection gate for Slice 4.
///
/// Returns `Ok(())` only when `EngineMode::Mock` is explicitly selected.
/// Selecting `EngineMode::Goose` returns `EngineNotImplemented` rather than
/// silently falling back to the mock adapter.
pub fn ensure_mock_engine_selected(mode: EngineMode) -> Result<(), AdapterError> {
    match mode {
        EngineMode::Mock => Ok(()),
        EngineMode::Goose => Err(AdapterError::EngineNotImplemented {
            engine: EngineMode::Goose,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_engine_gate_never_falls_back_from_goose_to_mock() {
        assert_eq!(ensure_mock_engine_selected(EngineMode::Mock), Ok(()));
        assert_eq!(
            ensure_mock_engine_selected(EngineMode::Goose),
            Err(AdapterError::EngineNotImplemented {
                engine: EngineMode::Goose
            })
        );
    }

    #[test]
    fn adapter_handle_preserves_session_identity_and_generation() {
        let id = SessionId::new("sess-1").unwrap();
        let h1 = AdapterHandle::new(id.clone(), 1);
        let h2 = AdapterHandle::new(id.clone(), 2);
        assert_eq!(h1.session_id(), &id);
        assert_eq!(h1.generation(), 1);
        assert_ne!(h1, h2);
    }

    #[test]
    fn adapter_error_display_contains_no_dynamic_secrets() {
        let err = AdapterError::ProcessExited {
            code: Some(42),
            detail: "unexpected termination",
        };
        assert_eq!(
            err.to_string(),
            "agent process exited with code 42: unexpected termination"
        );
    }
}
