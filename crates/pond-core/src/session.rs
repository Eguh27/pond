use crate::session_event::{
    MAX_ASSISTANT_TEXT_BYTES, MAX_CHUNK_BYTES, MAX_ERROR_MESSAGE_BYTES, MAX_PERMISSION_ID_LEN,
    MAX_PROMPT_BYTES, MAX_RUNTIME_THOUGHT_BYTES, MAX_TOOL_ACTIVITIES, MAX_TOOL_NAME_LEN,
    MAX_TOOL_SUMMARY_BYTES, PermissionPrompt, SessionError, SessionEvent, SessionEventKind,
    SessionFailure, SessionId, SessionPhase, ToolActivityRecord,
};
use crate::transcript::TranscriptRecord;

/// Output of applying one event to a `Session`.
///
/// `persist_record` is populated only for finalized user prompts and completed
/// non-empty assistant messages. Persistence is performed separately by the caller
/// via `transcript_store::append_record` so append failures never silently corrupt
/// or mutate session lifecycle state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReduceOutcome {
    pub phase: SessionPhase,
    pub persist_record: Option<TranscriptRecord>,
}

/// Pure, single-active-session lifecycle and bounded event reducer.
///
/// Sibling-owned alongside `AppState`; zero GPUI, subprocess, network, or filesystem access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    id: SessionId,
    phase: SessionPhase,
    streaming_text: String,
    streaming_thoughts: String,
    recent_tools: Vec<ToolActivityRecord>,
    pending_permission: Option<PermissionPrompt>,
    last_error: Option<SessionFailure>,
    next_sequence: u64,
}

impl Session {
    pub fn new(id: SessionId) -> Self {
        Self {
            id,
            phase: SessionPhase::Idle,
            streaming_text: String::new(),
            streaming_thoughts: String::new(),
            recent_tools: Vec::new(),
            pending_permission: None,
            last_error: None,
            next_sequence: 1,
        }
    }

    /// Initializes a fresh `Idle` session continuing contiguous 1-based sequence numbers
    /// after reloaded history.
    pub fn from_reloaded(
        id: SessionId,
        records: &[TranscriptRecord],
    ) -> Result<Self, SessionError> {
        let mut expected = 1u64;
        for record in records {
            if record.session_id() != &id {
                return Err(SessionError::SessionMismatch);
            }
            if record.sequence() != expected {
                return Err(SessionError::InvalidSequence {
                    expected,
                    found: record.sequence(),
                });
            }
            expected = record
                .sequence()
                .checked_add(1)
                .ok_or(SessionError::SequenceOverflow)?;
        }

        let mut session = Self::new(id);
        session.next_sequence = expected;
        Ok(session)
    }

    pub fn id(&self) -> &SessionId {
        &self.id
    }

    pub fn phase(&self) -> SessionPhase {
        self.phase
    }

    pub fn streaming_text(&self) -> &str {
        &self.streaming_text
    }

    pub fn streaming_thoughts(&self) -> &str {
        &self.streaming_thoughts
    }

    pub fn recent_tools(&self) -> &[ToolActivityRecord] {
        &self.recent_tools
    }

    pub fn pending_permission(&self) -> Option<&PermissionPrompt> {
        self.pending_permission.as_ref()
    }

    pub fn last_error(&self) -> Option<&SessionFailure> {
        self.last_error.as_ref()
    }

    pub fn next_sequence(&self) -> u64 {
        self.next_sequence
    }

    /// Validates and applies one event atomically. On error, `self` is unchanged.
    pub fn apply(&mut self, event: SessionEvent) -> Result<ReduceOutcome, SessionError> {
        if event.session_id != self.id {
            return Err(SessionError::SessionMismatch);
        }

        let event_name = event.kind.name();
        match (self.phase, event.kind) {
            (SessionPhase::Idle, SessionEventKind::Start) => {
                self.phase = SessionPhase::Starting;
                Ok(self.outcome(None))
            }
            (SessionPhase::Starting, SessionEventKind::Initialized) => {
                self.phase = SessionPhase::Ready;
                Ok(self.outcome(None))
            }
            (SessionPhase::Ready, SessionEventKind::SubmitPrompt { text }) => {
                validate_non_empty_bounded("prompt", &text, MAX_PROMPT_BYTES)?;
                let seq = self.next_sequence;
                let record =
                    TranscriptRecord::user_message(self.id.clone(), seq, text).map_err(|_| {
                        SessionError::PayloadLimitExceeded {
                            field: "prompt",
                            limit_bytes: MAX_PROMPT_BYTES,
                        }
                    })?;
                let next = seq.checked_add(1).ok_or(SessionError::SequenceOverflow)?;
                self.next_sequence = next;
                self.clear_turn_buffers();
                self.phase = SessionPhase::Streaming;
                Ok(self.outcome(Some(record)))
            }
            (SessionPhase::Streaming, SessionEventKind::TextChunk { delta }) => {
                validate_bounded("text_chunk", &delta, MAX_CHUNK_BYTES)?;
                if self.streaming_text.len().saturating_add(delta.len()) > MAX_ASSISTANT_TEXT_BYTES
                {
                    return Err(SessionError::PayloadLimitExceeded {
                        field: "assistant_text",
                        limit_bytes: MAX_ASSISTANT_TEXT_BYTES,
                    });
                }
                self.streaming_text.push_str(&delta);
                Ok(self.outcome(None))
            }
            (SessionPhase::Streaming, SessionEventKind::ThoughtChunk { delta }) => {
                validate_bounded("thought_chunk", &delta, MAX_CHUNK_BYTES)?;
                if self.streaming_thoughts.len().saturating_add(delta.len())
                    > MAX_RUNTIME_THOUGHT_BYTES
                {
                    return Err(SessionError::PayloadLimitExceeded {
                        field: "thought_text",
                        limit_bytes: MAX_RUNTIME_THOUGHT_BYTES,
                    });
                }
                self.streaming_thoughts.push_str(&delta);
                Ok(self.outcome(None))
            }
            (SessionPhase::Streaming, SessionEventKind::ToolActivity(record)) => {
                validate_tool_activity(&record)?;
                if self.recent_tools.len() >= MAX_TOOL_ACTIVITIES {
                    return Err(SessionError::ActivityLimitExceeded {
                        limit: MAX_TOOL_ACTIVITIES,
                    });
                }
                self.recent_tools.push(record);
                Ok(self.outcome(None))
            }
            (SessionPhase::Streaming, SessionEventKind::PermissionRequested(prompt)) => {
                validate_permission_prompt(&prompt)?;
                self.pending_permission = Some(prompt);
                self.phase = SessionPhase::AwaitingPermission;
                Ok(self.outcome(None))
            }
            (
                SessionPhase::AwaitingPermission,
                SessionEventKind::PermissionResolved {
                    request_id,
                    decision: _,
                },
            ) => {
                let Some(pending) = &self.pending_permission else {
                    return Err(SessionError::PermissionRequestMismatch);
                };
                if pending.request_id != request_id {
                    return Err(SessionError::PermissionRequestMismatch);
                }
                self.pending_permission = None;
                self.phase = SessionPhase::Streaming;
                Ok(self.outcome(None))
            }
            (SessionPhase::Streaming, SessionEventKind::Completed) => {
                let record = if !self.streaming_text.is_empty() {
                    let seq = self.next_sequence;
                    let text = std::mem::take(&mut self.streaming_text);
                    let rec = TranscriptRecord::assistant_message(self.id.clone(), seq, text)
                        .map_err(|_| SessionError::PayloadLimitExceeded {
                            field: "assistant_text",
                            limit_bytes: MAX_ASSISTANT_TEXT_BYTES,
                        })?;
                    let next = seq.checked_add(1).ok_or(SessionError::SequenceOverflow)?;
                    self.next_sequence = next;
                    Some(rec)
                } else {
                    None
                };
                self.clear_turn_buffers();
                self.phase = SessionPhase::Ready;
                Ok(self.outcome(record))
            }
            (
                SessionPhase::Starting | SessionPhase::Streaming | SessionPhase::AwaitingPermission,
                SessionEventKind::RequestCancel,
            ) => {
                self.pending_permission = None;
                self.phase = SessionPhase::Cancelling;
                Ok(self.outcome(None))
            }
            (SessionPhase::Cancelling, SessionEventKind::Cancelled) => {
                // Cancelled partial assistant output is intentionally discarded from persistence.
                self.clear_turn_buffers();
                self.phase = SessionPhase::Ready;
                Ok(self.outcome(None))
            }
            (
                SessionPhase::Idle
                | SessionPhase::Starting
                | SessionPhase::Ready
                | SessionPhase::Streaming
                | SessionPhase::AwaitingPermission
                | SessionPhase::Cancelling,
                SessionEventKind::Failed(failure),
            ) => {
                validate_non_empty_bounded(
                    "error_message",
                    &failure.message,
                    MAX_ERROR_MESSAGE_BYTES,
                )?;
                self.clear_turn_buffers();
                self.last_error = Some(failure);
                self.phase = SessionPhase::Error;
                Ok(self.outcome(None))
            }
            (SessionPhase::Ready | SessionPhase::Error, SessionEventKind::Reset) => {
                self.clear_turn_buffers();
                self.last_error = None;
                self.phase = SessionPhase::Idle;
                Ok(self.outcome(None))
            }
            (from, _) => Err(SessionError::InvalidTransition {
                from,
                event: event_name,
            }),
        }
    }

    fn outcome(&self, persist_record: Option<TranscriptRecord>) -> ReduceOutcome {
        ReduceOutcome {
            phase: self.phase,
            persist_record,
        }
    }

    fn clear_turn_buffers(&mut self) {
        self.streaming_text.clear();
        self.streaming_thoughts.clear();
        self.recent_tools.clear();
        self.pending_permission = None;
    }
}

fn validate_bounded(
    field: &'static str,
    value: &str,
    limit_bytes: usize,
) -> Result<(), SessionError> {
    if value.len() > limit_bytes {
        return Err(SessionError::PayloadLimitExceeded { field, limit_bytes });
    }
    Ok(())
}

fn validate_non_empty_bounded(
    field: &'static str,
    value: &str,
    limit_bytes: usize,
) -> Result<(), SessionError> {
    if value.trim().is_empty() {
        return Err(SessionError::InvalidPayload {
            field,
            reason: "must not be empty or whitespace",
        });
    }
    validate_bounded(field, value, limit_bytes)
}

fn validate_tool_activity(record: &ToolActivityRecord) -> Result<(), SessionError> {
    validate_non_empty_bounded("tool_name", &record.tool_name, MAX_TOOL_NAME_LEN)?;
    if let Some(summary) = &record.summary {
        validate_bounded("tool_summary", summary, MAX_TOOL_SUMMARY_BYTES)?;
    }
    Ok(())
}

fn validate_permission_prompt(prompt: &PermissionPrompt) -> Result<(), SessionError> {
    validate_non_empty_bounded("request_id", &prompt.request_id, MAX_PERMISSION_ID_LEN)?;
    validate_non_empty_bounded("tool_name", &prompt.tool_name, MAX_TOOL_NAME_LEN)?;
    validate_non_empty_bounded("summary", &prompt.summary, MAX_TOOL_SUMMARY_BYTES)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_event::{PermissionDecision, ToolActivityStatus};
    use crate::transcript::TranscriptEntryKind;

    fn ev(id: &SessionId, kind: SessionEventKind) -> SessionEvent {
        SessionEvent {
            session_id: id.clone(),
            kind,
        }
    }

    fn start_ready(session: &mut Session) {
        let id = session.id().clone();
        assert_eq!(
            session
                .apply(ev(&id, SessionEventKind::Start))
                .unwrap()
                .phase,
            SessionPhase::Starting
        );
        assert_eq!(
            session
                .apply(ev(&id, SessionEventKind::Initialized))
                .unwrap()
                .phase,
            SessionPhase::Ready
        );
    }

    #[test]
    fn full_turn_lifecycle_persists_only_finalized_messages() {
        let id = SessionId::new("sess-full").unwrap();
        let mut s = Session::new(id.clone());
        assert_eq!(s.phase(), SessionPhase::Idle);

        start_ready(&mut s);

        let submit = s
            .apply(ev(
                &id,
                SessionEventKind::SubmitPrompt {
                    text: "Hello Pond".to_string(),
                },
            ))
            .unwrap();
        assert_eq!(submit.phase, SessionPhase::Streaming);
        let user_rec = submit.persist_record.unwrap();
        assert_eq!(user_rec.kind(), TranscriptEntryKind::UserMessage);
        assert_eq!(user_rec.sequence(), 1);
        assert_eq!(user_rec.text(), "Hello Pond");

        assert!(
            s.apply(ev(
                &id,
                SessionEventKind::ThoughtChunk {
                    delta: "thinking...".to_string(),
                },
            ))
            .unwrap()
            .persist_record
            .is_none()
        );
        assert!(
            s.apply(ev(
                &id,
                SessionEventKind::ToolActivity(ToolActivityRecord {
                    tool_name: "read_file".to_string(),
                    status: ToolActivityStatus::Started,
                    summary: Some("reading README".to_string()),
                }),
            ))
            .unwrap()
            .persist_record
            .is_none()
        );

        let perm = s
            .apply(ev(
                &id,
                SessionEventKind::PermissionRequested(PermissionPrompt {
                    request_id: "req-1".to_string(),
                    tool_name: "write_file".to_string(),
                    summary: "write local file".to_string(),
                }),
            ))
            .unwrap();
        assert_eq!(perm.phase, SessionPhase::AwaitingPermission);
        assert!(perm.persist_record.is_none());

        // Mismatched permission request ID must fail without mutating state.
        let before_bad = s.clone();
        assert_eq!(
            s.apply(ev(
                &id,
                SessionEventKind::PermissionResolved {
                    request_id: "wrong-id".to_string(),
                    decision: PermissionDecision::Approve,
                },
            )),
            Err(SessionError::PermissionRequestMismatch)
        );
        assert_eq!(s, before_bad);

        let resolved = s
            .apply(ev(
                &id,
                SessionEventKind::PermissionResolved {
                    request_id: "req-1".to_string(),
                    decision: PermissionDecision::Approve,
                },
            ))
            .unwrap();
        assert_eq!(resolved.phase, SessionPhase::Streaming);
        assert!(resolved.persist_record.is_none());

        assert!(
            s.apply(ev(
                &id,
                SessionEventKind::TextChunk {
                    delta: "Hi ".to_string(),
                },
            ))
            .unwrap()
            .persist_record
            .is_none()
        );
        s.apply(ev(
            &id,
            SessionEventKind::TextChunk {
                delta: "there.".to_string(),
            },
        ))
        .unwrap();

        let done = s.apply(ev(&id, SessionEventKind::Completed)).unwrap();
        assert_eq!(done.phase, SessionPhase::Ready);
        let assistant_rec = done.persist_record.unwrap();
        assert_eq!(assistant_rec.kind(), TranscriptEntryKind::AssistantMessage);
        assert_eq!(assistant_rec.sequence(), 2);
        assert_eq!(assistant_rec.text(), "Hi there.");
        assert!(s.streaming_text().is_empty());
        assert!(s.streaming_thoughts().is_empty());
        assert!(s.recent_tools().is_empty());
    }

    #[test]
    fn cancellation_discards_partial_assistant_output() {
        let id = SessionId::new("sess-cancel").unwrap();
        let mut s = Session::new(id.clone());
        start_ready(&mut s);

        s.apply(ev(
            &id,
            SessionEventKind::SubmitPrompt {
                text: "Start".to_string(),
            },
        ))
        .unwrap();
        s.apply(ev(
            &id,
            SessionEventKind::TextChunk {
                delta: "partial...".to_string(),
            },
        ))
        .unwrap();

        let req = s.apply(ev(&id, SessionEventKind::RequestCancel)).unwrap();
        assert_eq!(req.phase, SessionPhase::Cancelling);
        assert!(req.persist_record.is_none());

        // Duplicate cancel request rejected without mutating state.
        let before_dup = s.clone();
        assert!(matches!(
            s.apply(ev(&id, SessionEventKind::RequestCancel)),
            Err(SessionError::InvalidTransition {
                from: SessionPhase::Cancelling,
                event: "request_cancel"
            })
        ));
        assert_eq!(s, before_dup);

        let ack = s.apply(ev(&id, SessionEventKind::Cancelled)).unwrap();
        assert_eq!(ack.phase, SessionPhase::Ready);
        assert!(ack.persist_record.is_none());
        assert!(s.streaming_text().is_empty());
        // Sequence incremented only by the finalized user prompt.
        assert_eq!(s.next_sequence(), 2);

        // Stale chunk after cancel must fail cleanly.
        let before_stale = s.clone();
        assert!(matches!(
            s.apply(ev(
                &id,
                SessionEventKind::TextChunk {
                    delta: "late".to_string()
                }
            )),
            Err(SessionError::InvalidTransition {
                from: SessionPhase::Ready,
                event: "text_chunk"
            })
        ));
        assert_eq!(s, before_stale);
    }

    #[test]
    fn rejects_invalid_duplicate_stale_and_wrong_session_events_atomically() {
        let id = SessionId::new("sess-a").unwrap();
        let other = SessionId::new("sess-b").unwrap();
        let mut s = Session::new(id.clone());

        let snapshot = s.clone();
        assert_eq!(
            s.apply(ev(&other, SessionEventKind::Start)),
            Err(SessionError::SessionMismatch)
        );
        assert_eq!(s, snapshot);

        assert!(matches!(
            s.apply(ev(&id, SessionEventKind::Completed)),
            Err(SessionError::InvalidTransition {
                from: SessionPhase::Idle,
                event: "completed"
            })
        ));
        assert_eq!(s, snapshot);

        start_ready(&mut s);
        s.apply(ev(
            &id,
            SessionEventKind::SubmitPrompt {
                text: "q".to_string(),
            },
        ))
        .unwrap();
        s.apply(ev(&id, SessionEventKind::Completed)).unwrap();

        let after_done = s.clone();
        assert!(matches!(
            s.apply(ev(&id, SessionEventKind::Completed)),
            Err(SessionError::InvalidTransition {
                from: SessionPhase::Ready,
                event: "completed"
            })
        ));
        assert_eq!(s, after_done);

        // Failure -> Error -> Reset -> Idle.
        let fail = s
            .apply(ev(
                &id,
                SessionEventKind::Failed(SessionFailure {
                    message: "engine exited".to_string(),
                }),
            ))
            .unwrap();
        assert_eq!(fail.phase, SessionPhase::Error);
        assert_eq!(s.last_error().unwrap().message, "engine exited");

        let reset = s.apply(ev(&id, SessionEventKind::Reset)).unwrap();
        assert_eq!(reset.phase, SessionPhase::Idle);
        assert!(s.last_error().is_none());
    }

    #[test]
    fn enforces_payload_and_activity_bounds_atomically() {
        let id = SessionId::new("sess-bounds").unwrap();
        let mut s = Session::new(id.clone());
        start_ready(&mut s);

        let before_prompt = s.clone();
        assert!(matches!(
            s.apply(ev(
                &id,
                SessionEventKind::SubmitPrompt {
                    text: "x".repeat(MAX_PROMPT_BYTES + 1),
                },
            )),
            Err(SessionError::PayloadLimitExceeded {
                field: "prompt",
                ..
            })
        ));
        assert_eq!(s, before_prompt);

        s.apply(ev(
            &id,
            SessionEventKind::SubmitPrompt {
                text: "ok".to_string(),
            },
        ))
        .unwrap();

        // Single oversized chunk rejected.
        let before_chunk = s.clone();
        assert!(matches!(
            s.apply(ev(
                &id,
                SessionEventKind::TextChunk {
                    delta: "x".repeat(MAX_CHUNK_BYTES + 1),
                },
            )),
            Err(SessionError::PayloadLimitExceeded {
                field: "text_chunk",
                ..
            })
        ));
        assert_eq!(s, before_chunk);

        // Bounded thought accumulation.
        let half = "t".repeat(MAX_CHUNK_BYTES);
        s.apply(ev(
            &id,
            SessionEventKind::ThoughtChunk {
                delta: half.clone(),
            },
        ))
        .unwrap();
        s.apply(ev(&id, SessionEventKind::ThoughtChunk { delta: half }))
            .unwrap();
        let before_thought_overflow = s.clone();
        assert!(matches!(
            s.apply(ev(
                &id,
                SessionEventKind::ThoughtChunk {
                    delta: "!".to_string()
                }
            )),
            Err(SessionError::PayloadLimitExceeded {
                field: "thought_text",
                ..
            })
        ));
        assert_eq!(s, before_thought_overflow);

        // Bounded assistant text accumulation.
        let chunk = "a".repeat(MAX_CHUNK_BYTES);
        for _ in 0..(MAX_ASSISTANT_TEXT_BYTES / MAX_CHUNK_BYTES) {
            s.apply(ev(
                &id,
                SessionEventKind::TextChunk {
                    delta: chunk.clone(),
                },
            ))
            .unwrap();
        }
        let before_text_overflow = s.clone();
        assert!(matches!(
            s.apply(ev(
                &id,
                SessionEventKind::TextChunk {
                    delta: "!".to_string()
                }
            )),
            Err(SessionError::PayloadLimitExceeded {
                field: "assistant_text",
                ..
            })
        ));
        assert_eq!(s, before_text_overflow);

        // Bounded tool activity count.
        for i in 0..MAX_TOOL_ACTIVITIES {
            s.apply(ev(
                &id,
                SessionEventKind::ToolActivity(ToolActivityRecord {
                    tool_name: format!("tool-{i}"),
                    status: ToolActivityStatus::Finished,
                    summary: None,
                }),
            ))
            .unwrap();
        }
        let before_tool_overflow = s.clone();
        assert_eq!(
            s.apply(ev(
                &id,
                SessionEventKind::ToolActivity(ToolActivityRecord {
                    tool_name: "tool-overflow".to_string(),
                    status: ToolActivityStatus::Started,
                    summary: None,
                }),
            )),
            Err(SessionError::ActivityLimitExceeded {
                limit: MAX_TOOL_ACTIVITIES
            })
        );
        assert_eq!(s, before_tool_overflow);
    }

    #[test]
    fn from_reloaded_continues_sequence_and_rejects_bad_history() {
        let id = SessionId::new("sess-reload").unwrap();
        let other = SessionId::new("sess-other").unwrap();
        let records = vec![
            TranscriptRecord::user_message(id.clone(), 1, "first").unwrap(),
            TranscriptRecord::assistant_message(id.clone(), 2, "second").unwrap(),
        ];

        let mut s = Session::from_reloaded(id.clone(), &records).unwrap();
        assert_eq!(s.phase(), SessionPhase::Idle);
        assert_eq!(s.next_sequence(), 3);

        start_ready(&mut s);
        let next = s
            .apply(ev(
                &id,
                SessionEventKind::SubmitPrompt {
                    text: "third".to_string(),
                },
            ))
            .unwrap();
        assert_eq!(next.persist_record.unwrap().sequence(), 3);

        let wrong = vec![TranscriptRecord::user_message(other, 1, "bad").unwrap()];
        assert_eq!(
            Session::from_reloaded(id.clone(), &wrong),
            Err(SessionError::SessionMismatch)
        );

        let dup_seq = vec![
            TranscriptRecord::user_message(id.clone(), 1, "a").unwrap(),
            TranscriptRecord::assistant_message(id.clone(), 1, "b").unwrap(),
        ];
        assert_eq!(
            Session::from_reloaded(id.clone(), &dup_seq),
            Err(SessionError::InvalidSequence {
                expected: 2,
                found: 1,
            })
        );

        let gap_seq = vec![
            TranscriptRecord::user_message(id.clone(), 1, "a").unwrap(),
            TranscriptRecord::assistant_message(id.clone(), 3, "b").unwrap(),
        ];
        assert_eq!(
            Session::from_reloaded(id.clone(), &gap_seq),
            Err(SessionError::InvalidSequence {
                expected: 2,
                found: 3,
            })
        );

        let overflow = vec![TranscriptRecord::user_message(id.clone(), u64::MAX, "end").unwrap()];
        assert_eq!(
            Session::from_reloaded(id.clone(), &overflow),
            Err(SessionError::InvalidSequence {
                expected: 1,
                found: u64::MAX,
            })
        );
    }

    #[test]
    fn empty_completed_and_failed_turn_emit_no_record() {
        let id = SessionId::new("sess-empty-done").unwrap();
        let mut s = Session::new(id.clone());
        start_ready(&mut s);

        let submit = s
            .apply(ev(
                &id,
                SessionEventKind::SubmitPrompt {
                    text: "ask".to_string(),
                },
            ))
            .unwrap();
        assert_eq!(submit.persist_record.unwrap().sequence(), 1);
        assert_eq!(s.next_sequence(), 2);

        let empty_done = s.apply(ev(&id, SessionEventKind::Completed)).unwrap();
        assert_eq!(empty_done.phase, SessionPhase::Ready);
        assert!(empty_done.persist_record.is_none());
        assert_eq!(s.next_sequence(), 2);

        s.apply(ev(
            &id,
            SessionEventKind::SubmitPrompt {
                text: "ask 2".to_string(),
            },
        ))
        .unwrap();
        s.apply(ev(
            &id,
            SessionEventKind::TextChunk {
                delta: "partial".to_string(),
            },
        ))
        .unwrap();
        let fail = s
            .apply(ev(
                &id,
                SessionEventKind::Failed(SessionFailure {
                    message: "engine crashed".to_string(),
                }),
            ))
            .unwrap();
        assert_eq!(fail.phase, SessionPhase::Error);
        assert!(fail.persist_record.is_none());
        assert!(s.streaming_text().is_empty());
        assert_eq!(s.next_sequence(), 3);
    }
}
