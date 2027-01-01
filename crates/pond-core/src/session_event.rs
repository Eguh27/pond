use std::fmt;

use serde::Serialize;

pub const MAX_SESSION_ID_LEN: usize = 64;
pub const MAX_PROMPT_BYTES: usize = 64 * 1024;
pub const MAX_CHUNK_BYTES: usize = 16 * 1024;
pub const MAX_ASSISTANT_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_RUNTIME_THOUGHT_BYTES: usize = 32 * 1024;
pub const MAX_TOOL_NAME_LEN: usize = 128;
pub const MAX_TOOL_SUMMARY_BYTES: usize = 4096;
pub const MAX_TOOL_ACTIVITIES: usize = 64;
pub const MAX_PERMISSION_ID_LEN: usize = 128;
pub const MAX_ERROR_MESSAGE_BYTES: usize = 1024;

/// Stable, engine-independent Pond session identifier.
///
/// Identifiers are supplied by the caller (no UUID/clock dependency in `pond-core`)
/// and strictly validated so they are safe as path components without traversal or
/// separator characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct SessionId(String);

impl SessionId {
    pub fn new(raw: impl Into<String>) -> Result<Self, SessionError> {
        let value = raw.into();
        if value.is_empty() {
            return Err(SessionError::InvalidSessionId {
                reason: "must not be empty",
            });
        }
        if value.len() > MAX_SESSION_ID_LEN {
            return Err(SessionError::InvalidSessionId {
                reason: "exceeds maximum length",
            });
        }
        let mut chars = value.chars();
        let Some(first) = chars.next() else {
            return Err(SessionError::InvalidSessionId {
                reason: "must not be empty",
            });
        };
        if !first.is_ascii_alphanumeric() {
            return Err(SessionError::InvalidSessionId {
                reason: "must start with an ASCII letter or digit",
            });
        }
        if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
            return Err(SessionError::InvalidSessionId {
                reason: "must contain only ASCII letters, digits, '-', or '_'",
            });
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Explicit single-session lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPhase {
    Idle,
    Starting,
    Ready,
    Streaming,
    AwaitingPermission,
    Cancelling,
    Error,
}

impl SessionPhase {
    pub fn label(self) -> &'static str {
        match self {
            SessionPhase::Idle => "Idle",
            SessionPhase::Starting => "Starting",
            SessionPhase::Ready => "Ready",
            SessionPhase::Streaming => "Streaming",
            SessionPhase::AwaitingPermission => "Awaiting permission",
            SessionPhase::Cancelling => "Cancelling",
            SessionPhase::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolActivityStatus {
    Started,
    Updated,
    Finished,
    Failed,
}

/// Runtime-only tool metadata (no raw tool inputs or outputs are stored here).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolActivityRecord {
    pub tool_name: String,
    pub status: ToolActivityStatus,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    Approve,
    Deny,
}

/// Runtime-only permission prompt awaiting explicit user resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPrompt {
    pub request_id: String,
    pub tool_name: String,
    pub summary: String,
}

/// Bounded, non-secret session failure payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionFailure {
    pub message: String,
}

/// Engine-independent event addressed to a specific `SessionId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEvent {
    pub session_id: SessionId,
    pub kind: SessionEventKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEventKind {
    Start,
    Initialized,
    SubmitPrompt {
        text: String,
    },
    TextChunk {
        delta: String,
    },
    ThoughtChunk {
        delta: String,
    },
    ToolActivity(ToolActivityRecord),
    PermissionRequested(PermissionPrompt),
    PermissionResolved {
        request_id: String,
        decision: PermissionDecision,
    },
    Completed,
    RequestCancel,
    Cancelled,
    Failed(SessionFailure),
    Reset,
}

impl SessionEventKind {
    pub fn name(&self) -> &'static str {
        match self {
            SessionEventKind::Start => "start",
            SessionEventKind::Initialized => "initialized",
            SessionEventKind::SubmitPrompt { .. } => "submit_prompt",
            SessionEventKind::TextChunk { .. } => "text_chunk",
            SessionEventKind::ThoughtChunk { .. } => "thought_chunk",
            SessionEventKind::ToolActivity(_) => "tool_activity",
            SessionEventKind::PermissionRequested(_) => "permission_requested",
            SessionEventKind::PermissionResolved { .. } => "permission_resolved",
            SessionEventKind::Completed => "completed",
            SessionEventKind::RequestCancel => "request_cancel",
            SessionEventKind::Cancelled => "cancelled",
            SessionEventKind::Failed(_) => "failed",
            SessionEventKind::Reset => "reset",
        }
    }
}

/// Typed session validation and lifecycle errors. Never echoes raw payloads or secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    InvalidSessionId {
        reason: &'static str,
    },
    SessionMismatch,
    InvalidTransition {
        from: SessionPhase,
        event: &'static str,
    },
    PermissionRequestMismatch,
    InvalidPayload {
        field: &'static str,
        reason: &'static str,
    },
    PayloadLimitExceeded {
        field: &'static str,
        limit_bytes: usize,
    },
    ActivityLimitExceeded {
        limit: usize,
    },
    InvalidSequence {
        expected: u64,
        found: u64,
    },
    SequenceOverflow,
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::InvalidSessionId { reason } => {
                write!(f, "invalid session id: {reason}")
            }
            SessionError::SessionMismatch => {
                write!(f, "session event does not match active session id")
            }
            SessionError::InvalidTransition { from, event } => {
                write!(
                    f,
                    "invalid session transition from {} on `{event}`",
                    from.label()
                )
            }
            SessionError::PermissionRequestMismatch => {
                write!(f, "permission resolution does not match pending request")
            }
            SessionError::InvalidPayload { field, reason } => {
                write!(f, "invalid payload field `{field}`: {reason}")
            }
            SessionError::PayloadLimitExceeded { field, limit_bytes } => {
                write!(
                    f,
                    "payload field `{field}` exceeds limit of {limit_bytes} bytes"
                )
            }
            SessionError::ActivityLimitExceeded { limit } => {
                write!(
                    f,
                    "runtime tool activity buffer exceeded limit of {limit} entries"
                )
            }
            SessionError::InvalidSequence { expected, found } => {
                write!(f, "transcript sequence must be {expected}, found {found}")
            }
            SessionError::SequenceOverflow => {
                write!(f, "transcript sequence overflowed u64::MAX")
            }
        }
    }
}

impl std::error::Error for SessionError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_id_accepts_valid_engine_independent_ids() {
        for raw in ["a", "session-1", "sess_2026_01", "A9-b_8"] {
            let id = SessionId::new(raw).unwrap();
            assert_eq!(id.as_str(), raw);
            assert_eq!(id.to_string(), raw);
        }
        assert_eq!(
            SessionId::new("sess-1").unwrap(),
            SessionId::new("sess-1").unwrap()
        );
        assert_ne!(
            SessionId::new("sess-1").unwrap(),
            SessionId::new("sess-2").unwrap()
        );
    }

    #[test]
    fn session_id_rejects_empty_long_separators_and_traversal() {
        let too_long = "a".repeat(MAX_SESSION_ID_LEN + 1);
        for bad in [
            "",
            too_long.as_str(),
            ".",
            "..",
            "../escape",
            "foo/bar",
            "foo\\bar",
            "-leading-dash",
            "_leading_underscore",
            "has space",
            "has:colon",
            "has\nnewline",
            "has\0nul",
            "unicode-é",
        ] {
            let err = SessionId::new(bad).unwrap_err();
            assert!(matches!(err, SessionError::InvalidSessionId { .. }));
            // Ensure raw rejected text is never echoed in diagnostics.
            if !bad.is_empty() && bad.len() < 40 {
                assert!(!err.to_string().contains(bad));
            }
        }
    }
}
