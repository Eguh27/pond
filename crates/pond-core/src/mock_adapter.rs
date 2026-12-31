use std::collections::VecDeque;
use std::path::PathBuf;

use crate::adapter::{
    AdapterError, AdapterEvent, AdapterEventKind, AdapterHandle, AdapterInfo, AgentAdapter,
    MAX_EVENT_BATCH, ensure_mock_engine_selected,
};
use crate::config::EngineMode;
use crate::session_event::{
    PermissionDecision, PermissionPrompt, SessionFailure, SessionId, ToolActivityRecord,
    ToolActivityStatus,
};

/// Declarative, deterministic turn script consumed by `MockAdapter`.
///
/// Zero randomness, clocks, filesystem, network, or subprocess I/O.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MockTurnScript {
    /// Emits ordered text chunks followed by `Completed`.
    TextChunks(Vec<String>),
    /// Emits thought, tool metadata, text chunks, and `Completed`.
    WithThoughtAndTool {
        thought: String,
        tool: ToolActivityRecord,
        chunks: Vec<String>,
    },
    /// Emits `PermissionRequested` and pauses until `resolve_permission`.
    /// `on_approve` or `on_deny` is queued once resolved.
    WithPermission {
        prompt: PermissionPrompt,
        on_approve: Vec<AdapterEventKind>,
        on_deny: Vec<AdapterEventKind>,
    },
    /// Completes immediately with zero text chunks.
    EmptyResponse,
    /// Emits partial chunks and remains active so callers can cancel.
    Cancellable { partial_chunks: Vec<String> },
    /// Emits a non-terminal `RecoverableError`, then text chunks and `Completed`.
    RecoverableErrorThenComplete {
        message: String,
        chunks: Vec<String>,
    },
    /// Emits partial chunks followed by a `TerminalFailure`.
    TerminalFailure {
        partial_chunks: Vec<String>,
        message: String,
    },
    /// Emits arbitrary caller-supplied events (including invalid/wrong-session events)
    /// to test coordinator and reducer boundary handling.
    RawInjection(Vec<AdapterEvent>),
}

/// Reusable deterministic scenario configuration for `MockAdapter`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockScenario {
    pub startup_error: Option<AdapterError>,
    pub init_events: Vec<AdapterEventKind>,
    pub turns: Vec<MockTurnScript>,
    pub repeat_last_turn: bool,
}

impl MockScenario {
    /// Default clearly simulated offline scenario.
    pub fn default_offline() -> Self {
        Self::happy_path(vec![
            "[Mock — Offline Synthetic] ".to_string(),
            "Deterministic local response.".to_string(),
        ])
    }

    pub fn happy_path(chunks: Vec<String>) -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::TextChunks(chunks)],
            repeat_last_turn: true,
        }
    }

    pub fn startup_failure(error: AdapterError) -> Self {
        Self {
            startup_error: Some(error),
            init_events: Vec::new(),
            turns: Vec::new(),
            repeat_last_turn: false,
        }
    }

    pub fn with_thought_and_tool(
        thought: impl Into<String>,
        tool_name: impl Into<String>,
        chunks: Vec<String>,
    ) -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::WithThoughtAndTool {
                thought: thought.into(),
                tool: ToolActivityRecord {
                    tool_name: tool_name.into(),
                    status: ToolActivityStatus::Finished,
                    summary: Some("[Mock] simulated metadata only".to_string()),
                },
                chunks,
            }],
            repeat_last_turn: false,
        }
    }

    pub fn with_permission(
        prompt: PermissionPrompt,
        on_approve: Vec<AdapterEventKind>,
        on_deny: Vec<AdapterEventKind>,
    ) -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::WithPermission {
                prompt,
                on_approve,
                on_deny,
            }],
            repeat_last_turn: false,
        }
    }

    pub fn empty_response() -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::EmptyResponse],
            repeat_last_turn: false,
        }
    }

    pub fn cancellable(partial_chunks: Vec<String>) -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::Cancellable { partial_chunks }],
            repeat_last_turn: false,
        }
    }

    pub fn recoverable_error_then_complete(
        message: impl Into<String>,
        chunks: Vec<String>,
    ) -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::RecoverableErrorThenComplete {
                message: message.into(),
                chunks,
            }],
            repeat_last_turn: false,
        }
    }

    pub fn terminal_failure(partial_chunks: Vec<String>, message: impl Into<String>) -> Self {
        Self {
            startup_error: None,
            init_events: vec![AdapterEventKind::Initialized],
            turns: vec![MockTurnScript::TerminalFailure {
                partial_chunks,
                message: message.into(),
            }],
            repeat_last_turn: false,
        }
    }

    pub fn raw_injection(init_events: Vec<AdapterEventKind>, events: Vec<AdapterEvent>) -> Self {
        Self {
            startup_error: None,
            init_events,
            turns: vec![MockTurnScript::RawInjection(events)],
            repeat_last_turn: false,
        }
    }

    fn turn_at(&self, index: usize) -> Option<&MockTurnScript> {
        if let Some(turn) = self.turns.get(index) {
            return Some(turn);
        }
        if self.repeat_last_turn {
            return self.turns.last();
        }
        None
    }
}

struct PendingPermissionScript {
    request_id: String,
    on_approve: Vec<AdapterEventKind>,
    on_deny: Vec<AdapterEventKind>,
}

/// Deterministic offline `AgentAdapter` for testing and explicit opt-in mock mode.
///
/// Does not perform network, subprocess, filesystem, clock, random, or thread operations.
pub struct MockAdapter {
    scenario: MockScenario,
    active_handle: Option<AdapterHandle>,
    next_generation: u64,
    turn_index: usize,
    queue: VecDeque<AdapterEvent>,
    pending_permission: Option<PendingPermissionScript>,
    cancel_requested: bool,
}

impl MockAdapter {
    pub fn new(scenario: MockScenario) -> Self {
        Self {
            scenario,
            active_handle: None,
            next_generation: 1,
            turn_index: 0,
            queue: VecDeque::new(),
            pending_permission: None,
            cancel_requested: false,
        }
    }

    /// Constructs a `MockAdapter` only when `EngineMode::Mock` is explicitly selected.
    /// Rejects `EngineMode::Goose` with `EngineNotImplemented` (no silent fallback).
    pub fn for_engine_mode(mode: EngineMode, scenario: MockScenario) -> Result<Self, AdapterError> {
        ensure_mock_engine_selected(mode)?;
        Ok(Self::new(scenario))
    }

    fn verify_handle(&self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        match &self.active_handle {
            Some(active) if active == handle => Ok(()),
            _ => Err(AdapterError::InvalidHandle),
        }
    }

    fn push_event(&mut self, session_id: &SessionId, kind: AdapterEventKind) {
        self.queue.push_back(AdapterEvent {
            session_id: session_id.clone(),
            kind,
        });
    }
}

impl AgentAdapter for MockAdapter {
    fn engine_mode(&self) -> EngineMode {
        EngineMode::Mock
    }

    fn info(&self) -> AdapterInfo {
        AdapterInfo {
            display_name: "Mock Engine (Offline Synthetic)",
            is_simulated: true,
        }
    }

    fn start_session(
        &mut self,
        session_id: SessionId,
        _workspace_dir: Option<PathBuf>,
    ) -> Result<AdapterHandle, AdapterError> {
        if self.active_handle.is_some() {
            return Err(AdapterError::InvalidState {
                detail: "mock adapter already has an active session",
            });
        }
        if let Some(err) = &self.scenario.startup_error {
            return Err(err.clone());
        }

        let generation = self.next_generation;
        self.next_generation = generation
            .checked_add(1)
            .ok_or(AdapterError::InvalidState {
                detail: "mock handle generation overflowed",
            })?;
        let handle = AdapterHandle::new(session_id.clone(), generation);
        self.active_handle = Some(handle.clone());
        self.turn_index = 0;
        self.queue.clear();
        self.pending_permission = None;
        self.cancel_requested = false;

        let init_events = self.scenario.init_events.clone();
        for kind in init_events {
            self.push_event(&session_id, kind);
        }

        Ok(handle)
    }

    fn submit_prompt(
        &mut self,
        handle: &AdapterHandle,
        _prompt: String,
    ) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        let session_id = handle.session_id().clone();
        let script =
            self.scenario
                .turn_at(self.turn_index)
                .cloned()
                .ok_or(AdapterError::InvalidState {
                    detail: "no mock turn script configured for this turn",
                })?;
        self.turn_index += 1;
        self.cancel_requested = false;

        match script {
            MockTurnScript::TextChunks(chunks) => {
                for delta in chunks {
                    self.push_event(&session_id, AdapterEventKind::TextChunk { delta });
                }
                self.push_event(&session_id, AdapterEventKind::Completed);
            }
            MockTurnScript::WithThoughtAndTool {
                thought,
                tool,
                chunks,
            } => {
                self.push_event(
                    &session_id,
                    AdapterEventKind::ThoughtChunk { delta: thought },
                );
                self.push_event(&session_id, AdapterEventKind::ToolActivity(tool));
                for delta in chunks {
                    self.push_event(&session_id, AdapterEventKind::TextChunk { delta });
                }
                self.push_event(&session_id, AdapterEventKind::Completed);
            }
            MockTurnScript::WithPermission {
                prompt,
                on_approve,
                on_deny,
            } => {
                let request_id = prompt.request_id.clone();
                self.pending_permission = Some(PendingPermissionScript {
                    request_id,
                    on_approve,
                    on_deny,
                });
                self.push_event(&session_id, AdapterEventKind::PermissionRequested(prompt));
            }
            MockTurnScript::EmptyResponse => {
                self.push_event(&session_id, AdapterEventKind::Completed);
            }
            MockTurnScript::Cancellable { partial_chunks } => {
                for delta in partial_chunks {
                    self.push_event(&session_id, AdapterEventKind::TextChunk { delta });
                }
            }
            MockTurnScript::RecoverableErrorThenComplete { message, chunks } => {
                self.push_event(&session_id, AdapterEventKind::RecoverableError { message });
                for delta in chunks {
                    self.push_event(&session_id, AdapterEventKind::TextChunk { delta });
                }
                self.push_event(&session_id, AdapterEventKind::Completed);
            }
            MockTurnScript::TerminalFailure {
                partial_chunks,
                message,
            } => {
                for delta in partial_chunks {
                    self.push_event(&session_id, AdapterEventKind::TextChunk { delta });
                }
                self.push_event(
                    &session_id,
                    AdapterEventKind::TerminalFailure(SessionFailure { message }),
                );
            }
            MockTurnScript::RawInjection(events) => {
                for event in events {
                    self.queue.push_back(event);
                }
            }
        }

        Ok(())
    }

    fn resolve_permission(
        &mut self,
        handle: &AdapterHandle,
        request_id: String,
        decision: PermissionDecision,
    ) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        let Some(pending) = self.pending_permission.take() else {
            return Err(AdapterError::InvalidState {
                detail: "no pending mock permission prompt",
            });
        };
        if pending.request_id != request_id {
            self.pending_permission = Some(pending);
            return Err(AdapterError::InvalidInput {
                field: "request_id",
                reason: "does not match pending mock permission prompt",
            });
        }

        let follow_up = match decision {
            PermissionDecision::Approve => pending.on_approve,
            PermissionDecision::Deny => pending.on_deny,
        };
        let session_id = handle.session_id().clone();
        for kind in follow_up {
            self.push_event(&session_id, kind);
        }
        Ok(())
    }

    fn request_cancel(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        if self.cancel_requested {
            return Err(AdapterError::InvalidState {
                detail: "cancellation already requested",
            });
        }
        self.cancel_requested = true;
        self.pending_permission = None;
        self.queue.clear();
        let session_id = handle.session_id().clone();
        self.push_event(&session_id, AdapterEventKind::Cancelled);
        Ok(())
    }

    fn poll_events(
        &mut self,
        handle: &AdapterHandle,
        max_events: usize,
    ) -> Result<Vec<AdapterEvent>, AdapterError> {
        self.verify_handle(handle)?;
        if max_events == 0 || max_events > MAX_EVENT_BATCH {
            return Err(AdapterError::EventBatchLimitExceeded {
                limit: MAX_EVENT_BATCH,
            });
        }
        let count = self.queue.len().min(max_events);
        Ok(self.queue.drain(..count).collect())
    }

    fn shutdown_session(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        self.active_handle = None;
        self.queue.clear();
        self.pending_permission = None;
        self.cancel_requested = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sid(raw: &str) -> SessionId {
        SessionId::new(raw).unwrap()
    }

    #[test]
    fn for_engine_mode_rejects_goose_without_fallback() {
        assert!(matches!(
            MockAdapter::for_engine_mode(EngineMode::Goose, MockScenario::default_offline()),
            Err(AdapterError::EngineNotImplemented {
                engine: EngineMode::Goose
            })
        ));
        let mock = MockAdapter::for_engine_mode(EngineMode::Mock, MockScenario::default_offline())
            .unwrap();
        assert_eq!(mock.engine_mode(), EngineMode::Mock);
        assert!(mock.info().is_simulated);
    }

    #[test]
    fn startup_failure_leaves_adapter_inactive() {
        let mut adapter = MockAdapter::new(MockScenario::startup_failure(AdapterError::NotFound {
            detail: "simulated missing binary",
        }));
        let err = adapter.start_session(sid("sess-fail"), None).unwrap_err();
        assert_eq!(
            err,
            AdapterError::NotFound {
                detail: "simulated missing binary"
            }
        );
    }

    #[test]
    fn deterministic_repeated_runs_and_stale_handle_rejection() {
        let run_once = || {
            let mut adapter = MockAdapter::new(MockScenario::default_offline());
            let h = adapter.start_session(sid("sess-1"), None).unwrap();
            let init = adapter.poll_events(&h, 10).unwrap();
            adapter.submit_prompt(&h, "hello".to_string()).unwrap();
            let turn = adapter.poll_events(&h, 10).unwrap();
            adapter.shutdown_session(&h).unwrap();
            (h, init, turn)
        };

        let (h1, init1, turn1) = run_once();
        let (h2, init2, turn2) = run_once();
        assert_eq!(init1, init2);
        assert_eq!(turn1, turn2);
        assert_eq!(h1, h2);

        // Stale handle across repeated start/shutdown on same adapter instance.
        let mut adapter = MockAdapter::new(MockScenario::default_offline());
        let first = adapter.start_session(sid("sess-1"), None).unwrap();
        adapter.shutdown_session(&first).unwrap();
        assert_eq!(
            adapter.shutdown_session(&first),
            Err(AdapterError::InvalidHandle)
        );
        let second = adapter.start_session(sid("sess-1"), None).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            adapter.poll_events(&first, 4),
            Err(AdapterError::InvalidHandle)
        );
        assert_eq!(
            adapter.poll_events(&second, 0),
            Err(AdapterError::EventBatchLimitExceeded {
                limit: MAX_EVENT_BATCH
            })
        );
        adapter.shutdown_session(&second).unwrap();
    }

    #[test]
    fn permission_and_cancellation_scripts_behave_deterministically() {
        let id = sid("sess-perm");
        let mut adapter = MockAdapter::new(MockScenario::with_permission(
            PermissionPrompt {
                request_id: "req-1".to_string(),
                tool_name: "write_file".to_string(),
                summary: "[Mock] simulated write".to_string(),
            },
            vec![
                AdapterEventKind::TextChunk {
                    delta: "[Mock] approved".to_string(),
                },
                AdapterEventKind::Completed,
            ],
            vec![AdapterEventKind::Completed],
        ));
        let h = adapter.start_session(id, None).unwrap();
        let _ = adapter.poll_events(&h, 4).unwrap();
        adapter.submit_prompt(&h, "do it".to_string()).unwrap();
        let evs = adapter.poll_events(&h, 4).unwrap();
        assert!(matches!(
            evs[0].kind,
            AdapterEventKind::PermissionRequested(_)
        ));

        assert!(matches!(
            adapter.resolve_permission(&h, "wrong".to_string(), PermissionDecision::Approve),
            Err(AdapterError::InvalidInput {
                field: "request_id",
                ..
            })
        ));
        adapter
            .resolve_permission(&h, "req-1".to_string(), PermissionDecision::Approve)
            .unwrap();
        let after = adapter.poll_events(&h, 4).unwrap();
        assert_eq!(after.len(), 2);
        assert!(matches!(after[1].kind, AdapterEventKind::Completed));

        // Cancel drops queued events and emits Cancelled.
        let mut cancellable =
            MockAdapter::new(MockScenario::cancellable(vec!["part-1".to_string()]));
        let hc = cancellable.start_session(sid("sess-c"), None).unwrap();
        let _ = cancellable.poll_events(&hc, 4).unwrap();
        cancellable.submit_prompt(&hc, "stop".to_string()).unwrap();
        cancellable.request_cancel(&hc).unwrap();
        let cancelled = cancellable.poll_events(&hc, 4).unwrap();
        assert_eq!(cancelled.len(), 1);
        assert!(matches!(cancelled[0].kind, AdapterEventKind::Cancelled));
    }
}
