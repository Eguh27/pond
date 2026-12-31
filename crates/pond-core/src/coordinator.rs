use std::fmt;
use std::path::{Path, PathBuf};

use crate::adapter::{
    AdapterError, AdapterEventKind, AdapterHandle, AgentAdapter, MAX_EVENT_BATCH,
};
use crate::session::Session;
use crate::session_event::{
    MAX_ERROR_MESSAGE_BYTES, PermissionDecision, SessionError, SessionEvent, SessionEventKind,
    SessionPhase,
};
use crate::transcript::TranscriptRecord;

pub const MAX_DRAIN_STEPS: usize = 16;

/// Summary produced by `SessionCoordinator::step` or `drain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepReport {
    pub events_applied: usize,
    pub final_phase: SessionPhase,
    pub eligible_records: Vec<TranscriptRecord>,
    pub recoverable_errors: Vec<String>,
}

/// Typed coordinator errors keeping adapter, session, and coordinator failures distinct.
///
/// Transcript persistence errors stay outside this type because the coordinator performs
/// no transcript I/O. Never echoes raw prompts, chunks, or secret values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinatorError {
    Adapter(AdapterError),
    Session(SessionError),
    NoActiveAdapterSession,
    AdapterAlreadyStarted,
    SessionShutDown,
    InvalidBatchSize,
    DrainStepLimitExceeded { max_steps: usize },
    InvalidRecoverableError { reason: &'static str },
}

impl From<AdapterError> for CoordinatorError {
    fn from(value: AdapterError) -> Self {
        CoordinatorError::Adapter(value)
    }
}

impl From<SessionError> for CoordinatorError {
    fn from(value: SessionError) -> Self {
        CoordinatorError::Session(value)
    }
}

impl fmt::Display for CoordinatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoordinatorError::Adapter(err) => write!(f, "adapter error: {err}"),
            CoordinatorError::Session(err) => write!(f, "session error: {err}"),
            CoordinatorError::NoActiveAdapterSession => {
                write!(f, "no active adapter session has been started")
            }
            CoordinatorError::AdapterAlreadyStarted => {
                write!(f, "adapter session has already been started")
            }
            CoordinatorError::SessionShutDown => {
                write!(f, "coordinator session has already been shut down")
            }
            CoordinatorError::InvalidBatchSize => {
                write!(f, "event batch size must be within 1..={MAX_EVENT_BATCH}")
            }
            CoordinatorError::DrainStepLimitExceeded { max_steps } => {
                write!(
                    f,
                    "adapter still produced events after {max_steps} bounded drain steps"
                )
            }
            CoordinatorError::InvalidRecoverableError { reason } => {
                write!(f, "invalid recoverable error event: {reason}")
            }
        }
    }
}

impl std::error::Error for CoordinatorError {}

/// Minimal synchronous coordinator connecting one `Session` to one `AgentAdapter`.
///
/// Owns no transcript storage and does not duplicate the session lifecycle state
/// machine: outgoing commands are dry-run validated against `Session::apply` before
/// calling the adapter, and incoming adapter events are routed through `Session::apply`.
pub struct SessionCoordinator<A: AgentAdapter> {
    session: Session,
    adapter: A,
    handle: Option<AdapterHandle>,
    workspace_dir: Option<PathBuf>,
    shut_down: bool,
}

impl<A: AgentAdapter> SessionCoordinator<A> {
    pub fn new(session: Session, adapter: A, workspace_dir: Option<PathBuf>) -> Self {
        Self {
            session,
            adapter,
            handle: None,
            workspace_dir,
            shut_down: false,
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn adapter(&self) -> &A {
        &self.adapter
    }

    pub fn workspace_dir(&self) -> Option<&Path> {
        self.workspace_dir.as_deref()
    }

    pub fn is_active(&self) -> bool {
        self.handle.is_some() && !self.shut_down
    }

    pub fn is_shut_down(&self) -> bool {
        self.shut_down
    }

    pub fn start(&mut self) -> Result<SessionPhase, CoordinatorError> {
        if self.shut_down {
            return Err(CoordinatorError::SessionShutDown);
        }
        if self.handle.is_some() {
            return Err(CoordinatorError::AdapterAlreadyStarted);
        }

        let start_event = SessionEvent {
            session_id: self.session.id().clone(),
            kind: SessionEventKind::Start,
        };
        // Validate transition legality before starting the adapter.
        let mut preview = self.session.clone();
        preview.apply(start_event.clone())?;

        let handle = self
            .adapter
            .start_session(self.session.id().clone(), self.workspace_dir.clone())?;
        if handle.session_id() != self.session.id() {
            let _ = self.adapter.shutdown_session(&handle);
            return Err(CoordinatorError::Session(SessionError::SessionMismatch));
        }

        let outcome = self.session.apply(start_event)?;
        self.handle = Some(handle);
        Ok(outcome.phase)
    }

    /// Submits a user prompt and returns the eligible finalized user `TranscriptRecord`.
    /// Callers persist the record explicitly via `transcript_store::append_record`.
    pub fn submit_prompt(
        &mut self,
        text: impl Into<String>,
    ) -> Result<TranscriptRecord, CoordinatorError> {
        let handle = self.active_handle()?;
        let prompt = text.into();
        let event = SessionEvent {
            session_id: self.session.id().clone(),
            kind: SessionEventKind::SubmitPrompt {
                text: prompt.clone(),
            },
        };

        // Dry-run against a clone so overlapping or invalid prompts never invoke the adapter.
        let mut preview = self.session.clone();
        preview.apply(event.clone())?;

        self.adapter.submit_prompt(&handle, prompt)?;
        let outcome = self.session.apply(event)?;
        outcome
            .persist_record
            .ok_or(CoordinatorError::Session(SessionError::InvalidPayload {
                field: "prompt",
                reason: "expected finalized user record",
            }))
    }

    pub fn resolve_permission(
        &mut self,
        request_id: impl Into<String>,
        decision: PermissionDecision,
    ) -> Result<SessionPhase, CoordinatorError> {
        let handle = self.active_handle()?;
        let req_id = request_id.into();
        let event = SessionEvent {
            session_id: self.session.id().clone(),
            kind: SessionEventKind::PermissionResolved {
                request_id: req_id.clone(),
                decision,
            },
        };

        let mut preview = self.session.clone();
        preview.apply(event.clone())?;

        self.adapter.resolve_permission(&handle, req_id, decision)?;
        let outcome = self.session.apply(event)?;
        Ok(outcome.phase)
    }

    pub fn request_cancel(&mut self) -> Result<SessionPhase, CoordinatorError> {
        let handle = self.active_handle()?;
        let event = SessionEvent {
            session_id: self.session.id().clone(),
            kind: SessionEventKind::RequestCancel,
        };

        let mut preview = self.session.clone();
        preview.apply(event.clone())?;

        self.adapter.request_cancel(&handle)?;
        let outcome = self.session.apply(event)?;
        Ok(outcome.phase)
    }

    /// Polls at most `max_events` from the adapter and applies them sequentially.
    ///
    /// Returns immediately on the first rejected event (events earlier in the same
    /// batch that passed validation remain applied).
    pub fn step(&mut self, max_events: usize) -> Result<StepReport, CoordinatorError> {
        if max_events == 0 || max_events > MAX_EVENT_BATCH {
            return Err(CoordinatorError::InvalidBatchSize);
        }
        let handle = self.active_handle()?;
        let events = self.adapter.poll_events(&handle, max_events)?;
        if events.len() > max_events {
            return Err(CoordinatorError::Adapter(
                AdapterError::EventBatchLimitExceeded { limit: max_events },
            ));
        }

        let mut report = StepReport {
            events_applied: 0,
            final_phase: self.session.phase(),
            eligible_records: Vec::new(),
            recoverable_errors: Vec::new(),
        };

        for event in events {
            if event.session_id != *self.session.id() {
                return Err(CoordinatorError::Session(SessionError::SessionMismatch));
            }
            if event.generation != handle.generation() {
                return Err(CoordinatorError::Adapter(AdapterError::InvalidHandle));
            }
            match event.kind {
                AdapterEventKind::RecoverableError { message } => {
                    if message.trim().is_empty() {
                        return Err(CoordinatorError::InvalidRecoverableError {
                            reason: "must not be empty or whitespace",
                        });
                    }
                    if message.len() > MAX_ERROR_MESSAGE_BYTES {
                        return Err(CoordinatorError::InvalidRecoverableError {
                            reason: "exceeds maximum error message size",
                        });
                    }
                    report.recoverable_errors.push(message);
                    report.events_applied += 1;
                }
                other => {
                    let mapped = map_adapter_event(event.session_id, other);
                    let outcome = self.session.apply(mapped)?;
                    report.final_phase = outcome.phase;
                    if let Some(record) = outcome.persist_record {
                        report.eligible_records.push(record);
                    }
                    report.events_applied += 1;
                }
            }
        }

        Ok(report)
    }

    /// Repeatedly steps up to `max_steps` (`1..=MAX_DRAIN_STEPS`) until the adapter is idle.
    pub fn drain(
        &mut self,
        max_steps: usize,
        batch_size: usize,
    ) -> Result<StepReport, CoordinatorError> {
        if max_steps == 0 || max_steps > MAX_DRAIN_STEPS {
            return Err(CoordinatorError::DrainStepLimitExceeded {
                max_steps: MAX_DRAIN_STEPS,
            });
        }
        if batch_size == 0 || batch_size > MAX_EVENT_BATCH {
            return Err(CoordinatorError::InvalidBatchSize);
        }

        let mut total = StepReport {
            events_applied: 0,
            final_phase: self.session.phase(),
            eligible_records: Vec::new(),
            recoverable_errors: Vec::new(),
        };

        for _ in 0..max_steps {
            let step = self.step(batch_size)?;
            total.events_applied += step.events_applied;
            total.final_phase = step.final_phase;
            total.eligible_records.extend(step.eligible_records);
            total.recoverable_errors.extend(step.recoverable_errors);
            if step.events_applied == 0 {
                return Ok(total);
            }
        }

        Err(CoordinatorError::DrainStepLimitExceeded { max_steps })
    }

    pub fn shutdown(&mut self) -> Result<(), CoordinatorError> {
        if self.shut_down {
            return Err(CoordinatorError::SessionShutDown);
        }
        self.shut_down = true;
        if let Some(handle) = self.handle.take() {
            self.adapter.shutdown_session(&handle)?;
        }
        Ok(())
    }

    fn active_handle(&self) -> Result<AdapterHandle, CoordinatorError> {
        if self.shut_down {
            return Err(CoordinatorError::SessionShutDown);
        }
        self.handle
            .clone()
            .ok_or(CoordinatorError::NoActiveAdapterSession)
    }
}

fn map_adapter_event(
    session_id: crate::session_event::SessionId,
    kind: AdapterEventKind,
) -> SessionEvent {
    let mapped = match kind {
        AdapterEventKind::Initialized => SessionEventKind::Initialized,
        AdapterEventKind::TextChunk { delta } => SessionEventKind::TextChunk { delta },
        AdapterEventKind::ThoughtChunk { delta } => SessionEventKind::ThoughtChunk { delta },
        AdapterEventKind::ToolActivity(record) => SessionEventKind::ToolActivity(record),
        AdapterEventKind::PermissionRequested(prompt) => {
            SessionEventKind::PermissionRequested(prompt)
        }
        AdapterEventKind::Completed => SessionEventKind::Completed,
        AdapterEventKind::Cancelled => SessionEventKind::Cancelled,
        AdapterEventKind::TerminalFailure(failure) => SessionEventKind::Failed(failure),
        AdapterEventKind::RecoverableError { .. } => {
            unreachable!("recoverable errors are handled before mapping to SessionEvent")
        }
    };
    SessionEvent {
        session_id,
        kind: mapped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::{AdapterEvent, AdapterInfo};
    use crate::config::EngineMode;
    use crate::mock_adapter::{MockAdapter, MockScenario};
    use crate::session_event::{MAX_CHUNK_BYTES, PermissionPrompt, SessionId};
    use crate::transcript::TranscriptEntryKind;
    use crate::transcript_store::{TranscriptLoadOutcome, append_record, load_transcript};
    use tempfile::TempDir;

    const SECRET_SENTINEL: &str = "POND_SENTINEL_SECRET_123";

    fn sid(raw: &str) -> SessionId {
        SessionId::new(raw).unwrap()
    }

    fn start_ready(coord: &mut SessionCoordinator<MockAdapter>) {
        assert_eq!(coord.start().unwrap(), SessionPhase::Starting);
        let init = coord.drain(4, 8).unwrap();
        assert_eq!(init.final_phase, SessionPhase::Ready);
        assert!(init.eligible_records.is_empty());
    }

    #[test]
    fn happy_path_multi_chunk_and_transcript_round_trip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("sessions").join("sess-happy.jsonl");
        let id = sid("sess-happy");
        let adapter = MockAdapter::for_engine_mode(
            EngineMode::Mock,
            MockScenario::happy_path(vec!["[Mock] Hello ".to_string(), "from Pond.".to_string()]),
        )
        .unwrap();
        let mut coord = SessionCoordinator::new(Session::new(id.clone()), adapter, None);

        start_ready(&mut coord);
        let user_rec = coord.submit_prompt("Hi").unwrap();
        assert_eq!(user_rec.kind(), TranscriptEntryKind::UserMessage);
        assert_eq!(user_rec.sequence(), 1);
        append_record(&path, &user_rec).unwrap();

        let report = coord.drain(4, 8).unwrap();
        assert_eq!(report.final_phase, SessionPhase::Ready);
        assert_eq!(report.events_applied, 3);
        assert_eq!(report.eligible_records.len(), 1);
        let assistant_rec = &report.eligible_records[0];
        assert_eq!(assistant_rec.kind(), TranscriptEntryKind::AssistantMessage);
        assert_eq!(assistant_rec.sequence(), 2);
        assert_eq!(assistant_rec.text(), "[Mock] Hello from Pond.");
        append_record(&path, assistant_rec).unwrap();

        coord.shutdown().unwrap();
        assert!(coord.is_shut_down());
        assert!(!coord.is_active());
        assert_eq!(
            coord.submit_prompt("after shutdown"),
            Err(CoordinatorError::SessionShutDown)
        );
        assert_eq!(coord.shutdown(), Err(CoordinatorError::SessionShutDown));

        match load_transcript(&path, &id).unwrap() {
            TranscriptLoadOutcome::Loaded { records } => {
                assert_eq!(records, vec![user_rec, assistant_rec.clone()]);
            }
            other => panic!("expected Loaded, got {other:?}"),
        }
    }

    #[test]
    fn thought_tool_and_permission_stay_runtime_only_and_exclude_secrets() {
        let id = sid("sess-meta");
        let adapter = MockAdapter::new(MockScenario::with_thought_and_tool(
            "internal reasoning",
            "read_file",
            vec!["[Mock] done".to_string()],
        ));
        let mut coord = SessionCoordinator::new(Session::new(id.clone()), adapter, None);
        start_ready(&mut coord);
        let _user = coord.submit_prompt("inspect").unwrap();
        let report = coord.drain(4, 8).unwrap();
        assert_eq!(report.eligible_records.len(), 1);
        assert_eq!(report.eligible_records[0].text(), "[Mock] done");
        coord.shutdown().unwrap();

        // Permission prompt pauses until matching request_id resolves.
        let perm_adapter = MockAdapter::new(MockScenario::with_permission(
            PermissionPrompt {
                request_id: "perm-1".to_string(),
                tool_name: "write_file".to_string(),
                summary: "[Mock] write".to_string(),
            },
            vec![
                AdapterEventKind::TextChunk {
                    delta: "[Mock] allowed".to_string(),
                },
                AdapterEventKind::Completed,
            ],
            vec![AdapterEventKind::Completed],
        ));
        let mut pcoord =
            SessionCoordinator::new(Session::new(sid("sess-perm")), perm_adapter, None);
        start_ready(&mut pcoord);
        let _u = pcoord.submit_prompt("write").unwrap();
        let r1 = pcoord.drain(4, 8).unwrap();
        assert_eq!(r1.final_phase, SessionPhase::AwaitingPermission);
        assert!(r1.eligible_records.is_empty());

        let before = pcoord.session().clone();
        assert!(matches!(
            pcoord.resolve_permission("wrong-id", PermissionDecision::Approve),
            Err(CoordinatorError::Session(
                SessionError::PermissionRequestMismatch
            ))
        ));
        assert_eq!(pcoord.session(), &before);

        assert_eq!(
            pcoord
                .resolve_permission("perm-1", PermissionDecision::Approve)
                .unwrap(),
            SessionPhase::Streaming
        );
        let r2 = pcoord.drain(4, 8).unwrap();
        assert_eq!(r2.final_phase, SessionPhase::Ready);
        assert_eq!(r2.eligible_records.len(), 1);
        assert_eq!(r2.eligible_records[0].text(), "[Mock] allowed");
    }

    #[test]
    fn empty_response_cancellation_recoverable_and_terminal_failures() {
        // 1. Empty assistant response emits no assistant transcript record.
        let mut empty = SessionCoordinator::new(
            Session::new(sid("sess-empty")),
            MockAdapter::new(MockScenario::empty_response()),
            None,
        );
        start_ready(&mut empty);
        let u = empty.submit_prompt("hello").unwrap();
        assert_eq!(u.sequence(), 1);
        let rep = empty.drain(4, 8).unwrap();
        assert_eq!(rep.final_phase, SessionPhase::Ready);
        assert!(rep.eligible_records.is_empty());
        assert_eq!(empty.session().next_sequence(), 2);

        // 2. Cancellation discards partial output.
        let mut cancel = SessionCoordinator::new(
            Session::new(sid("sess-cancel")),
            MockAdapter::new(MockScenario::cancellable(vec!["partial".to_string()])),
            None,
        );
        start_ready(&mut cancel);
        let _u = cancel.submit_prompt("go").unwrap();
        let part = cancel.step(4).unwrap();
        assert_eq!(part.final_phase, SessionPhase::Streaming);
        assert_eq!(cancel.session().streaming_text(), "partial");
        assert!(part.eligible_records.is_empty());

        // Overlapping submit while streaming is rejected cleanly.
        let before_overlap = cancel.session().clone();
        assert!(matches!(
            cancel.submit_prompt("overlap"),
            Err(CoordinatorError::Session(SessionError::InvalidTransition {
                from: SessionPhase::Streaming,
                event: "submit_prompt",
            }))
        ));
        assert_eq!(cancel.session(), &before_overlap);

        assert_eq!(cancel.request_cancel().unwrap(), SessionPhase::Cancelling);
        let done = cancel.drain(4, 8).unwrap();
        assert_eq!(done.final_phase, SessionPhase::Ready);
        assert!(done.eligible_records.is_empty());
        assert!(cancel.session().streaming_text().is_empty());

        // 3. Recoverable error does not enter Error and is not persisted.
        let mut recov = SessionCoordinator::new(
            Session::new(sid("sess-recov")),
            MockAdapter::new(MockScenario::recoverable_error_then_complete(
                "transient warning",
                vec!["[Mock] recovered".to_string()],
            )),
            None,
        );
        start_ready(&mut recov);
        let _u = recov.submit_prompt("try").unwrap();
        let rep = recov.drain(4, 8).unwrap();
        assert_eq!(rep.final_phase, SessionPhase::Ready);
        assert_eq!(
            rep.recoverable_errors,
            vec!["transient warning".to_string()]
        );
        assert_eq!(rep.eligible_records.len(), 1);

        // 4. Terminal failure transitions to Error and discards partial text.
        let mut term = SessionCoordinator::new(
            Session::new(sid("sess-term")),
            MockAdapter::new(MockScenario::terminal_failure(
                vec!["partial".to_string()],
                "engine crashed",
            )),
            None,
        );
        start_ready(&mut term);
        let _u = term.submit_prompt("crash").unwrap();
        let rep = term.drain(4, 8).unwrap();
        assert_eq!(rep.final_phase, SessionPhase::Error);
        assert!(rep.eligible_records.is_empty());
        assert!(term.session().streaming_text().is_empty());
        assert_eq!(
            term.session().last_error().unwrap().message,
            "engine crashed"
        );
    }

    #[test]
    fn rejects_wrong_session_duplicate_terminal_oversized_and_bad_secrets() {
        let id = sid("sess-guard");
        let other = sid("sess-other");

        // Wrong session event rejected without mutating session.
        let mut wrong = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![AdapterEvent {
                    session_id: other,
                    generation: 1,
                    kind: AdapterEventKind::TextChunk {
                        delta: SECRET_SENTINEL.to_string(),
                    },
                }],
            )),
            None,
        );
        start_ready(&mut wrong);
        let _u = wrong.submit_prompt("q").unwrap();
        let before = wrong.session().clone();
        let err = wrong.step(4).unwrap_err();
        assert_eq!(
            err,
            CoordinatorError::Session(SessionError::SessionMismatch)
        );
        assert!(!err.to_string().contains(SECRET_SENTINEL));
        assert!(!format!("{err:?}").contains(SECRET_SENTINEL));
        assert_eq!(wrong.session(), &before);

        // Duplicate Completed rejected.
        let mut dup = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::Completed,
                    },
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::Completed,
                    },
                ],
            )),
            None,
        );
        start_ready(&mut dup);
        let _u = dup.submit_prompt("q").unwrap();
        assert!(matches!(
            dup.step(4),
            Err(CoordinatorError::Session(SessionError::InvalidTransition {
                from: SessionPhase::Ready,
                event: "completed",
            }))
        ));

        // Oversized chunk rejected cleanly without leaking content.
        let mut big = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![AdapterEvent {
                    session_id: id,
                    generation: 1,
                    kind: AdapterEventKind::TextChunk {
                        delta: "x".repeat(MAX_CHUNK_BYTES + 1),
                    },
                }],
            )),
            None,
        );
        start_ready(&mut big);
        let _u = big.submit_prompt("q").unwrap();
        assert!(matches!(
            big.step(4),
            Err(CoordinatorError::Session(
                SessionError::PayloadLimitExceeded {
                    field: "text_chunk",
                    ..
                }
            ))
        ));
    }

    #[test]
    fn persistence_failure_remains_separate_from_coordinator_lifecycle() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-persist");
        let mut coord = SessionCoordinator::new(
            Session::new(id),
            MockAdapter::new(MockScenario::happy_path(vec!["[Mock] ok".to_string()])),
            None,
        );
        start_ready(&mut coord);
        let user_rec = coord.submit_prompt("hello").unwrap();
        // Writing to a directory fails with TranscriptError, leaving coordinator Streaming.
        assert!(append_record(tmp.path(), &user_rec).is_err());
        assert_eq!(coord.session().phase(), SessionPhase::Streaming);
        assert!(coord.session().last_error().is_none());

        let rep = coord.drain(4, 8).unwrap();
        assert_eq!(rep.final_phase, SessionPhase::Ready);
        assert_eq!(rep.eligible_records.len(), 1);
    }

    /// Test-only misbehaving adapter verifying coordinator bounds on batches and drain loops.
    struct MisbehavingAdapter {
        oversized_batch: bool,
        sid: Option<SessionId>,
    }

    impl AgentAdapter for MisbehavingAdapter {
        fn engine_mode(&self) -> EngineMode {
            EngineMode::Mock
        }
        fn info(&self) -> AdapterInfo {
            AdapterInfo {
                display_name: "Test Misbehaving",
                is_simulated: true,
            }
        }
        fn start_session(
            &mut self,
            session_id: SessionId,
            _workspace_dir: Option<PathBuf>,
        ) -> Result<AdapterHandle, AdapterError> {
            self.sid = Some(session_id.clone());
            Ok(AdapterHandle::new(session_id, 1))
        }
        fn submit_prompt(
            &mut self,
            _handle: &AdapterHandle,
            _prompt: String,
        ) -> Result<(), AdapterError> {
            Ok(())
        }
        fn resolve_permission(
            &mut self,
            _handle: &AdapterHandle,
            _request_id: String,
            _decision: PermissionDecision,
        ) -> Result<(), AdapterError> {
            Ok(())
        }
        fn request_cancel(&mut self, _handle: &AdapterHandle) -> Result<(), AdapterError> {
            Ok(())
        }
        fn poll_events(
            &mut self,
            handle: &AdapterHandle,
            max_events: usize,
        ) -> Result<Vec<AdapterEvent>, AdapterError> {
            let sid = self.sid.clone().unwrap();
            if self.oversized_batch {
                return Ok((0..=max_events)
                    .map(|_| AdapterEvent {
                        session_id: sid.clone(),
                        generation: handle.generation(),
                        kind: AdapterEventKind::TextChunk {
                            delta: "a".to_string(),
                        },
                    })
                    .collect());
            }
            // Infinite non-empty stream of valid recoverable warnings.
            Ok(vec![AdapterEvent {
                session_id: sid,
                generation: handle.generation(),
                kind: AdapterEventKind::RecoverableError {
                    message: "looping".to_string(),
                },
            }])
        }
        fn shutdown_session(&mut self, _handle: &AdapterHandle) -> Result<(), AdapterError> {
            Ok(())
        }
    }

    #[test]
    fn guards_against_oversized_batch_and_infinite_drain() {
        let mut bad_batch = SessionCoordinator::new(
            Session::new(sid("sess-batch")),
            MisbehavingAdapter {
                oversized_batch: true,
                sid: None,
            },
            None,
        );
        bad_batch.start().unwrap();
        assert_eq!(
            bad_batch.step(2),
            Err(CoordinatorError::Adapter(
                AdapterError::EventBatchLimitExceeded { limit: 2 }
            ))
        );

        let mut looping = SessionCoordinator::new(
            Session::new(sid("sess-loop")),
            MisbehavingAdapter {
                oversized_batch: false,
                sid: None,
            },
            None,
        );
        looping.start().unwrap();
        assert_eq!(
            looping.drain(3, 2),
            Err(CoordinatorError::DrainStepLimitExceeded { max_steps: 3 })
        );
    }
}
