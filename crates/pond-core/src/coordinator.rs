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

/// Outcome classification returned inside `StepReport` by `step` and `drain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepStatus {
    /// Adapter returned zero events for this poll/drain call.
    NoEvents,
    /// All polled events were validated and applied cleanly.
    Applied,
    /// Event processing stopped on an error; earlier valid events, eligible
    /// records, and recoverable diagnostics remain preserved in `StepReport`.
    StoppedOnError { error: CoordinatorError },
    /// `drain` exhausted its bounded `max_steps` budget while the adapter
    /// was still returning events; all accumulated records remain preserved.
    DrainLimitReached { max_steps: usize },
}

/// Summary produced by `SessionCoordinator::step` or `drain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepReport {
    pub events_applied: usize,
    pub events_discarded: usize,
    pub final_phase: SessionPhase,
    pub eligible_records: Vec<TranscriptRecord>,
    pub recoverable_errors: Vec<String>,
    pub status: StepStatus,
}

impl StepReport {
    pub fn is_ok(&self) -> bool {
        matches!(self.status, StepStatus::NoEvents | StepStatus::Applied)
    }

    pub fn is_partial(&self) -> bool {
        self.events_applied > 0
            && matches!(
                self.status,
                StepStatus::StoppedOnError { .. } | StepStatus::DrainLimitReached { .. }
            )
    }

    pub fn error(&self) -> Option<&CoordinatorError> {
        match &self.status {
            StepStatus::StoppedOnError { error } => Some(error),
            _ => None,
        }
    }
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
    AdapterProtocolFaulted,
    InvalidBatchSize,
    InvalidDrainStepLimit,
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
            CoordinatorError::AdapterProtocolFaulted => {
                write!(
                    f,
                    "adapter stream faulted after a protocol or validation failure; explicit shutdown required"
                )
            }
            CoordinatorError::InvalidBatchSize => {
                write!(f, "event batch size must be within 1..={MAX_EVENT_BATCH}")
            }
            CoordinatorError::InvalidDrainStepLimit => {
                write!(f, "drain step limit must be within 1..={MAX_DRAIN_STEPS}")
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
    faulted: bool,
}

impl<A: AgentAdapter> SessionCoordinator<A> {
    pub fn new(session: Session, adapter: A, workspace_dir: Option<PathBuf>) -> Self {
        Self {
            session,
            adapter,
            handle: None,
            workspace_dir,
            shut_down: false,
            faulted: false,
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
        self.handle.is_some() && !self.shut_down && !self.faulted
    }

    pub fn is_faulted(&self) -> bool {
        self.faulted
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
    /// Returns `Err` only for pre-poll boundary/poll failures or an oversized batch.
    /// When an individual event in a polled batch fails validation, earlier valid
    /// events, eligible records, and recoverable diagnostics remain preserved inside
    /// `StepReport` with `StepStatus::StoppedOnError`. Remaining unprocessed events
    /// in that already-polled batch are discarded (counted in `events_discarded`) and
    /// the coordinator latches `faulted = true` until explicit `shutdown`.
    pub fn step(&mut self, max_events: usize) -> Result<StepReport, CoordinatorError> {
        if max_events == 0 || max_events > MAX_EVENT_BATCH {
            return Err(CoordinatorError::InvalidBatchSize);
        }
        let handle = self.active_handle()?;
        let events = self.adapter.poll_events(&handle, max_events)?;
        if events.len() > max_events {
            self.faulted = true;
            return Err(CoordinatorError::Adapter(
                AdapterError::EventBatchLimitExceeded { limit: max_events },
            ));
        }

        if events.is_empty() {
            return Ok(StepReport {
                events_applied: 0,
                events_discarded: 0,
                final_phase: self.session.phase(),
                eligible_records: Vec::new(),
                recoverable_errors: Vec::new(),
                status: StepStatus::NoEvents,
            });
        }

        let total_polled = events.len();
        let mut report = StepReport {
            events_applied: 0,
            events_discarded: 0,
            final_phase: self.session.phase(),
            eligible_records: Vec::new(),
            recoverable_errors: Vec::new(),
            status: StepStatus::Applied,
        };

        for event in events {
            let error = if event.session_id != *self.session.id() {
                Some(CoordinatorError::Session(SessionError::SessionMismatch))
            } else if event.generation != handle.generation() {
                Some(CoordinatorError::Adapter(AdapterError::InvalidHandle))
            } else {
                match event.kind {
                    AdapterEventKind::RecoverableError { message } => {
                        if self.session.phase() == SessionPhase::Error {
                            Some(CoordinatorError::InvalidRecoverableError {
                                reason: "not allowed after terminal session failure",
                            })
                        } else if message.trim().is_empty() {
                            Some(CoordinatorError::InvalidRecoverableError {
                                reason: "must not be empty or whitespace",
                            })
                        } else if message.len() > MAX_ERROR_MESSAGE_BYTES {
                            Some(CoordinatorError::InvalidRecoverableError {
                                reason: "exceeds maximum error message size",
                            })
                        } else {
                            report.recoverable_errors.push(message);
                            report.events_applied += 1;
                            None
                        }
                    }
                    other => {
                        let mapped = map_adapter_event(event.session_id, other);
                        match self.session.apply(mapped) {
                            Ok(outcome) => {
                                report.final_phase = outcome.phase;
                                if let Some(record) = outcome.persist_record {
                                    report.eligible_records.push(record);
                                }
                                report.events_applied += 1;
                                None
                            }
                            Err(err) => Some(CoordinatorError::Session(err)),
                        }
                    }
                }
            };

            if let Some(err) = error {
                report.events_discarded = total_polled - report.events_applied - 1;
                report.status = StepStatus::StoppedOnError { error: err };
                self.faulted = true;
                return Ok(report);
            }
        }

        Ok(report)
    }

    /// Repeatedly steps up to `max_steps` (`1..=MAX_DRAIN_STEPS`) until the adapter is idle.
    ///
    /// Preserves all accumulated `eligible_records` and `recoverable_errors` across
    /// steps even when a later step stops on error, hits a poll failure, or reaches
    /// the bounded `max_steps` budget (`StepStatus::DrainLimitReached`).
    pub fn drain(
        &mut self,
        max_steps: usize,
        batch_size: usize,
    ) -> Result<StepReport, CoordinatorError> {
        if max_steps == 0 || max_steps > MAX_DRAIN_STEPS {
            return Err(CoordinatorError::InvalidDrainStepLimit);
        }
        if batch_size == 0 || batch_size > MAX_EVENT_BATCH {
            return Err(CoordinatorError::InvalidBatchSize);
        }
        let _ = self.active_handle()?;

        let mut total = StepReport {
            events_applied: 0,
            events_discarded: 0,
            final_phase: self.session.phase(),
            eligible_records: Vec::new(),
            recoverable_errors: Vec::new(),
            status: StepStatus::NoEvents,
        };

        for _ in 0..max_steps {
            match self.step(batch_size) {
                Ok(step) => {
                    total.events_applied += step.events_applied;
                    total.events_discarded += step.events_discarded;
                    total.final_phase = step.final_phase;
                    total.eligible_records.extend(step.eligible_records);
                    total.recoverable_errors.extend(step.recoverable_errors);
                    match step.status {
                        StepStatus::NoEvents => {
                            total.status = if total.events_applied == 0 {
                                StepStatus::NoEvents
                            } else {
                                StepStatus::Applied
                            };
                            return Ok(total);
                        }
                        StepStatus::Applied => continue,
                        StepStatus::StoppedOnError { error } => {
                            total.status = StepStatus::StoppedOnError { error };
                            return Ok(total);
                        }
                        StepStatus::DrainLimitReached { .. } => {
                            unreachable!("step() never returns DrainLimitReached")
                        }
                    }
                }
                Err(err) => {
                    if total.events_applied == 0
                        && total.eligible_records.is_empty()
                        && total.recoverable_errors.is_empty()
                    {
                        return Err(err);
                    }
                    total.status = StepStatus::StoppedOnError { error: err };
                    return Ok(total);
                }
            }
        }

        total.status = StepStatus::DrainLimitReached { max_steps };
        Ok(total)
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
        if self.faulted {
            return Err(CoordinatorError::AdapterProtocolFaulted);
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
    use crate::session_event::{MAX_CHUNK_BYTES, PermissionPrompt, SessionFailure, SessionId};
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
        let report = wrong.step(4).unwrap();
        assert_eq!(report.events_applied, 0);
        assert_eq!(report.events_discarded, 0);
        assert!(!report.is_ok());
        assert!(!report.is_partial());
        assert!(wrong.is_faulted());
        let err = report.error().unwrap();
        assert_eq!(
            err,
            &CoordinatorError::Session(SessionError::SessionMismatch)
        );
        assert!(!err.to_string().contains(SECRET_SENTINEL));
        assert!(!format!("{err:?}").contains(SECRET_SENTINEL));
        assert_eq!(wrong.session(), &before);

        // Duplicate Completed rejected as StoppedOnError while preserving first Completed.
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
        let dup_report = dup.step(4).unwrap();
        assert_eq!(dup_report.events_applied, 1);
        assert_eq!(dup_report.events_discarded, 0);
        assert!(dup_report.is_partial());
        assert!(dup.is_faulted());
        assert!(matches!(
            dup_report.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Session(SessionError::InvalidTransition {
                    from: SessionPhase::Ready,
                    event: "completed",
                })
            }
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
        let big_report = big.step(4).unwrap();
        assert_eq!(big_report.events_applied, 0);
        assert!(big.is_faulted());
        assert!(matches!(
            big_report.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Session(SessionError::PayloadLimitExceeded {
                    field: "text_chunk",
                    ..
                })
            }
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
        assert!(bad_batch.is_faulted());
        assert!(!bad_batch.is_active());
        assert_eq!(
            bad_batch.step(2),
            Err(CoordinatorError::AdapterProtocolFaulted)
        );
        bad_batch.shutdown().unwrap();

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
            looping.drain(0, 2),
            Err(CoordinatorError::InvalidDrainStepLimit)
        );
        assert_eq!(
            looping.drain(MAX_DRAIN_STEPS + 1, 2),
            Err(CoordinatorError::InvalidDrainStepLimit)
        );
        let limited = looping.drain(3, 2).unwrap();
        assert_eq!(limited.events_applied, 3);
        assert_eq!(limited.events_discarded, 0);
        assert_eq!(
            limited.recoverable_errors,
            vec!["looping", "looping", "looping"]
        );
        assert!(limited.is_partial());
        assert_eq!(
            limited.status,
            StepStatus::DrainLimitReached { max_steps: 3 }
        );
    }

    #[test]
    fn partial_batch_preserves_records_diagnostics_and_latches_fault() {
        let id = sid("sess-partial");
        let mut coord = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::RecoverableError {
                            message: "transient warning".to_string(),
                        },
                    },
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::TextChunk {
                            delta: "valid answer".to_string(),
                        },
                    },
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
                    AdapterEvent {
                        session_id: id,
                        generation: 1,
                        kind: AdapterEventKind::TextChunk {
                            delta: "trailing dropped".to_string(),
                        },
                    },
                ],
            )),
            None,
        );
        start_ready(&mut coord);
        let user_rec = coord.submit_prompt("q").unwrap();
        assert_eq!(user_rec.sequence(), 1);

        let report = coord.step(8).unwrap();
        assert_eq!(report.events_applied, 3);
        assert_eq!(report.events_discarded, 1);
        assert_eq!(report.final_phase, SessionPhase::Ready);
        assert_eq!(report.recoverable_errors, vec!["transient warning"]);
        assert_eq!(report.eligible_records.len(), 1);
        assert_eq!(report.eligible_records[0].sequence(), 2);
        assert_eq!(report.eligible_records[0].text(), "valid answer");
        assert!(report.is_partial());
        assert!(!report.is_ok());
        assert_eq!(
            report.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Session(SessionError::InvalidTransition {
                    from: SessionPhase::Ready,
                    event: "completed",
                })
            }
        );

        // Fault latch prevents resumed polling, duplicate records, or new prompts.
        assert!(coord.is_faulted());
        assert!(!coord.is_active());
        assert_eq!(coord.step(4), Err(CoordinatorError::AdapterProtocolFaulted));
        assert_eq!(
            coord.drain(2, 4),
            Err(CoordinatorError::AdapterProtocolFaulted)
        );
        assert_eq!(
            coord.submit_prompt("again"),
            Err(CoordinatorError::AdapterProtocolFaulted)
        );
        assert_eq!(
            coord.request_cancel(),
            Err(CoordinatorError::AdapterProtocolFaulted)
        );
        assert_eq!(
            coord.resolve_permission("req", PermissionDecision::Approve),
            Err(CoordinatorError::AdapterProtocolFaulted)
        );

        // Explicit shutdown still succeeds and closes the session cleanly.
        coord.shutdown().unwrap();
        assert!(coord.is_shut_down());
        assert_eq!(coord.shutdown(), Err(CoordinatorError::SessionShutDown));
    }

    #[test]
    fn multistep_drain_preserves_records_across_error_and_poll_failure() {
        // Test-only adapter yielding step 1 completion then a step 2 poll failure.
        struct FailOnSecondPoll {
            step: usize,
            sid: Option<SessionId>,
        }
        impl AgentAdapter for FailOnSecondPoll {
            fn engine_mode(&self) -> EngineMode {
                EngineMode::Mock
            }
            fn info(&self) -> AdapterInfo {
                AdapterInfo {
                    display_name: "Fail Second Poll",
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
                _max_events: usize,
            ) -> Result<Vec<AdapterEvent>, AdapterError> {
                self.step += 1;
                let sid = self.sid.clone().unwrap();
                match self.step {
                    1 => Ok(vec![AdapterEvent {
                        session_id: sid,
                        generation: handle.generation(),
                        kind: AdapterEventKind::Initialized,
                    }]),
                    2 => Ok(Vec::new()),
                    3 => Ok(vec![
                        AdapterEvent {
                            session_id: sid.clone(),
                            generation: handle.generation(),
                            kind: AdapterEventKind::TextChunk {
                                delta: "saved".to_string(),
                            },
                        },
                        AdapterEvent {
                            session_id: sid,
                            generation: handle.generation(),
                            kind: AdapterEventKind::Completed,
                        },
                    ]),
                    _ => Err(AdapterError::ProcessExited {
                        code: Some(9),
                        detail: "simulated crash on second poll",
                    }),
                }
            }
            fn shutdown_session(&mut self, _handle: &AdapterHandle) -> Result<(), AdapterError> {
                Ok(())
            }
        }

        let mut coord = SessionCoordinator::new(
            Session::new(sid("sess-drain-fail")),
            FailOnSecondPoll { step: 0, sid: None },
            None,
        );
        coord.start().unwrap();
        let init = coord.drain(4, 4).unwrap();
        assert_eq!(init.status, StepStatus::Applied);

        let _u = coord.submit_prompt("go").unwrap();
        let report = coord.drain(4, 4).unwrap();
        assert_eq!(report.events_applied, 2);
        assert_eq!(report.eligible_records.len(), 1);
        assert_eq!(report.eligible_records[0].text(), "saved");
        assert!(report.is_partial());
        assert_eq!(
            report.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Adapter(AdapterError::ProcessExited {
                    code: Some(9),
                    detail: "simulated crash on second poll",
                })
            }
        );

        // Multi-step drain where step 1 yields an eligible record and step 2 has an invalid event.
        let id = sid("sess-drain-invalid");
        let mut coord2 = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::TextChunk {
                            delta: "step1".to_string(),
                        },
                    },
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
                    AdapterEvent {
                        session_id: id,
                        generation: 1,
                        kind: AdapterEventKind::TextChunk {
                            delta: "after".to_string(),
                        },
                    },
                ],
            )),
            None,
        );
        start_ready(&mut coord2);
        let _u2 = coord2.submit_prompt("go").unwrap();
        let rep2 = coord2.drain(4, 2).unwrap();
        assert_eq!(rep2.events_applied, 2);
        assert_eq!(rep2.events_discarded, 1);
        assert_eq!(rep2.eligible_records.len(), 1);
        assert_eq!(rep2.eligible_records[0].text(), "step1");
        assert!(coord2.is_faulted());
        assert!(matches!(rep2.status, StepStatus::StoppedOnError { .. }));
    }

    #[test]
    fn rejects_stale_generation_event_for_same_session_id() {
        let id = sid("sess-same-id");
        let mut adapter = MockAdapter::new(MockScenario::raw_injection(
            vec![AdapterEventKind::Initialized],
            vec![AdapterEvent {
                session_id: id.clone(),
                generation: 1,
                kind: AdapterEventKind::TextChunk {
                    delta: "stale gen 1".to_string(),
                },
            }],
        ));
        // Advance MockAdapter generation to 2 for the same SessionId.
        let h1 = adapter.start_session(id.clone(), None).unwrap();
        assert_eq!(h1.generation(), 1);
        adapter.shutdown_session(&h1).unwrap();

        let mut coord = SessionCoordinator::new(Session::new(id), adapter, None);
        start_ready(&mut coord);
        let _u = coord.submit_prompt("hi").unwrap();
        let report = coord.step(4).unwrap();
        assert_eq!(report.events_applied, 0);
        assert_eq!(report.events_discarded, 0);
        assert!(coord.is_faulted());
        assert_eq!(
            report.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Adapter(AdapterError::InvalidHandle)
            }
        );
        assert!(coord.session().streaming_text().is_empty());
    }

    #[test]
    fn recoverable_error_validation_and_terminal_rejection() {
        let id = sid("sess-recov-val");
        let mut empty_err = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![AdapterEvent {
                    session_id: id.clone(),
                    generation: 1,
                    kind: AdapterEventKind::RecoverableError {
                        message: "   ".to_string(),
                    },
                }],
            )),
            None,
        );
        start_ready(&mut empty_err);
        let _u = empty_err.submit_prompt("q").unwrap();
        let rep = empty_err.step(4).unwrap();
        assert!(empty_err.is_faulted());
        assert!(matches!(
            rep.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::InvalidRecoverableError { .. }
            }
        ));

        let mut after_term = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::TerminalFailure(SessionFailure {
                            message: "fatal".to_string(),
                        }),
                    },
                    AdapterEvent {
                        session_id: id,
                        generation: 1,
                        kind: AdapterEventKind::RecoverableError {
                            message: "too late".to_string(),
                        },
                    },
                ],
            )),
            None,
        );
        start_ready(&mut after_term);
        let _u = after_term.submit_prompt("q").unwrap();
        let rep2 = after_term.step(4).unwrap();
        assert_eq!(rep2.events_applied, 1);
        assert_eq!(rep2.final_phase, SessionPhase::Error);
        assert!(rep2.recoverable_errors.is_empty());
        assert!(after_term.is_faulted());
        assert_eq!(
            rep2.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::InvalidRecoverableError {
                    reason: "not allowed after terminal session failure",
                }
            }
        );

        // Oversized recoverable error rejected without leaking sentinel payload.
        let mut big_err = SessionCoordinator::new(
            Session::new(sid("sess-recov-big")),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![AdapterEvent {
                    session_id: sid("sess-recov-big"),
                    generation: 1,
                    kind: AdapterEventKind::RecoverableError {
                        message: format!(
                            "{SECRET_SENTINEL}{}",
                            "e".repeat(MAX_ERROR_MESSAGE_BYTES)
                        ),
                    },
                }],
            )),
            None,
        );
        start_ready(&mut big_err);
        let _u = big_err.submit_prompt("q").unwrap();
        let rep3 = big_err.step(4).unwrap();
        assert!(big_err.is_faulted());
        let err3 = rep3.error().unwrap();
        assert!(!err3.to_string().contains(SECRET_SENTINEL));
        assert!(matches!(
            err3,
            CoordinatorError::InvalidRecoverableError {
                reason: "exceeds maximum error message size",
            }
        ));
    }

    #[test]
    fn repeated_polling_after_completion_returns_no_events_and_no_duplicates() {
        let mut coord = SessionCoordinator::new(
            Session::new(sid("sess-repeat-poll")),
            MockAdapter::new(MockScenario::happy_path(vec!["[Mock] once".to_string()])),
            None,
        );
        start_ready(&mut coord);
        let _u = coord.submit_prompt("hi").unwrap();
        let done = coord.drain(4, 8).unwrap();
        assert_eq!(done.status, StepStatus::Applied);
        assert_eq!(done.eligible_records.len(), 1);

        let idle_step = coord.step(4).unwrap();
        assert_eq!(idle_step.status, StepStatus::NoEvents);
        assert_eq!(idle_step.events_applied, 0);
        assert_eq!(idle_step.events_discarded, 0);
        assert!(idle_step.eligible_records.is_empty());
        assert!(idle_step.is_ok());

        let idle_drain = coord.drain(4, 4).unwrap();
        assert_eq!(idle_drain.status, StepStatus::NoEvents);
        assert_eq!(idle_drain.events_applied, 0);
        assert!(idle_drain.eligible_records.is_empty());
        assert!(idle_drain.is_ok());
    }

    #[test]
    fn rejects_duplicate_init_duplicate_cancel_and_completed_after_cancel() {
        let id = sid("sess-dups");
        // Duplicate Initialized
        let mut dup_init = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized, AdapterEventKind::Initialized],
                Vec::new(),
            )),
            None,
        );
        dup_init.start().unwrap();
        let rep = dup_init.step(4).unwrap();
        assert_eq!(rep.events_applied, 1);
        assert_eq!(rep.final_phase, SessionPhase::Ready);
        assert!(dup_init.is_faulted());
        assert!(matches!(
            rep.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Session(SessionError::InvalidTransition {
                    from: SessionPhase::Ready,
                    event: "initialized",
                })
            }
        ));

        // Duplicate Cancelled and Completed after a real request_cancel()
        let mut cancel_seq = SessionCoordinator::new(
            Session::new(id.clone()),
            MockAdapter::new(MockScenario::raw_injection(
                vec![AdapterEventKind::Initialized],
                vec![
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::Cancelled,
                    },
                    AdapterEvent {
                        session_id: id.clone(),
                        generation: 1,
                        kind: AdapterEventKind::Cancelled,
                    },
                    AdapterEvent {
                        session_id: id,
                        generation: 1,
                        kind: AdapterEventKind::Completed,
                    },
                ],
            )),
            None,
        );
        start_ready(&mut cancel_seq);
        let _u = cancel_seq.submit_prompt("q").unwrap();
        let rep_cancel = cancel_seq.step(4).unwrap();
        assert_eq!(rep_cancel.events_applied, 0);
        assert_eq!(rep_cancel.events_discarded, 2);
        assert!(cancel_seq.is_faulted());
        assert!(matches!(
            rep_cancel.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Session(SessionError::InvalidTransition {
                    from: SessionPhase::Streaming,
                    event: "cancelled",
                })
            }
        ));

        // After a real request_cancel(), duplicate Cancelled and trailing Completed fail.
        let id2 = sid("sess-after-cancel");
        let mut after_cancel_session = Session::new(id2.clone());
        after_cancel_session
            .apply(SessionEvent {
                session_id: id2.clone(),
                kind: SessionEventKind::Start,
            })
            .unwrap();
        after_cancel_session
            .apply(SessionEvent {
                session_id: id2.clone(),
                kind: SessionEventKind::Initialized,
            })
            .unwrap();
        after_cancel_session
            .apply(SessionEvent {
                session_id: id2.clone(),
                kind: SessionEventKind::SubmitPrompt {
                    text: "q".to_string(),
                },
            })
            .unwrap();
        after_cancel_session
            .apply(SessionEvent {
                session_id: id2.clone(),
                kind: SessionEventKind::RequestCancel,
            })
            .unwrap();

        struct FixedBatchAdapter {
            events: Vec<AdapterEvent>,
        }
        impl AgentAdapter for FixedBatchAdapter {
            fn engine_mode(&self) -> EngineMode {
                EngineMode::Mock
            }
            fn info(&self) -> AdapterInfo {
                AdapterInfo {
                    display_name: "Fixed Batch",
                    is_simulated: true,
                }
            }
            fn start_session(
                &mut self,
                session_id: SessionId,
                _workspace_dir: Option<PathBuf>,
            ) -> Result<AdapterHandle, AdapterError> {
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
                _handle: &AdapterHandle,
                _max_events: usize,
            ) -> Result<Vec<AdapterEvent>, AdapterError> {
                Ok(std::mem::take(&mut self.events))
            }
            fn shutdown_session(&mut self, _handle: &AdapterHandle) -> Result<(), AdapterError> {
                Ok(())
            }
        }

        let mut dup_after_cancel = SessionCoordinator {
            session: after_cancel_session,
            adapter: FixedBatchAdapter {
                events: vec![
                    AdapterEvent {
                        session_id: id2.clone(),
                        generation: 1,
                        kind: AdapterEventKind::Cancelled,
                    },
                    AdapterEvent {
                        session_id: id2.clone(),
                        generation: 1,
                        kind: AdapterEventKind::Cancelled,
                    },
                    AdapterEvent {
                        session_id: id2,
                        generation: 1,
                        kind: AdapterEventKind::Completed,
                    },
                ],
            },
            handle: Some(AdapterHandle::new(sid("sess-after-cancel"), 1)),
            workspace_dir: None,
            shut_down: false,
            faulted: false,
        };
        let rep_dup_cancel = dup_after_cancel.step(4).unwrap();
        assert_eq!(rep_dup_cancel.events_applied, 1);
        assert_eq!(rep_dup_cancel.events_discarded, 1);
        assert_eq!(rep_dup_cancel.final_phase, SessionPhase::Ready);
        assert!(rep_dup_cancel.eligible_records.is_empty());
        assert!(dup_after_cancel.is_faulted());
        assert!(matches!(
            rep_dup_cancel.status,
            StepStatus::StoppedOnError {
                error: CoordinatorError::Session(SessionError::InvalidTransition {
                    from: SessionPhase::Ready,
                    event: "cancelled",
                })
            }
        ));
    }
}
