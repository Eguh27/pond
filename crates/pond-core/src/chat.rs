use std::path::PathBuf;

use crate::adapter::{AdapterInfo, AgentAdapter};
use crate::coordinator::{CoordinatorError, SessionCoordinator, StepReport, StepStatus};
use crate::session::Session;
use crate::session_event::{PermissionDecision, PermissionPrompt, SessionId, SessionPhase};
use crate::transcript::TranscriptRecord;

const CHAT_TICK_BATCH_SIZE: usize = 32;

/// One conversation: the coordinator plus the finalized messages the UI renders.
pub struct ChatController<A: AgentAdapter> {
    coordinator: SessionCoordinator<A>,
    messages: Vec<TranscriptRecord>,
    failed: bool,
}

impl<A: AgentAdapter> ChatController<A> {
    pub fn start(
        id: SessionId,
        adapter: A,
        workspace_dir: Option<PathBuf>,
    ) -> Result<Self, CoordinatorError> {
        let mut coordinator = SessionCoordinator::new(Session::new(id), adapter, workspace_dir);
        coordinator.start()?;
        Ok(Self {
            coordinator,
            messages: Vec::new(),
            failed: false,
        })
    }

    pub fn send(&mut self, prompt: &str) -> Result<(), CoordinatorError> {
        let record = self.coordinator.submit_prompt(prompt)?;
        self.messages.push(record);
        Ok(())
    }

    /// Applies up to 32 adapter events per tick for responsive streaming updates.
    pub fn tick(&mut self) -> Result<StepReport, CoordinatorError> {
        let report = match self.coordinator.step(CHAT_TICK_BATCH_SIZE) {
            Ok(report) => report,
            Err(err) => {
                self.failed = true;
                return Err(err);
            }
        };
        self.messages.extend_from_slice(&report.eligible_records);
        if let StepStatus::StoppedOnError { error } = &report.status {
            self.failed = true;
            return Err(error.clone());
        }
        Ok(report)
    }

    pub fn resolve_permission(
        &mut self,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<SessionPhase, CoordinatorError> {
        self.coordinator.resolve_permission(request_id, decision)
    }

    pub fn cancel(&mut self) -> Result<SessionPhase, CoordinatorError> {
        self.coordinator.request_cancel()
    }

    pub fn restart(
        &mut self,
        id: SessionId,
        adapter: A,
        workspace_dir: Option<PathBuf>,
    ) -> Result<(), CoordinatorError> {
        if !self.coordinator.is_shut_down() {
            let _ = self.coordinator.shutdown();
        }
        let mut coordinator = SessionCoordinator::new(Session::new(id), adapter, workspace_dir);
        coordinator.start()?;
        self.coordinator = coordinator;
        self.messages.clear();
        self.failed = false;
        Ok(())
    }

    pub fn shutdown(&mut self) -> Result<(), CoordinatorError> {
        self.coordinator.shutdown()
    }

    pub fn messages(&self) -> &[TranscriptRecord] {
        &self.messages
    }

    pub fn streaming_text(&self) -> &str {
        self.coordinator.session().streaming_text()
    }

    pub fn pending_permission(&self) -> Option<&PermissionPrompt> {
        self.coordinator.session().pending_permission()
    }

    pub fn adapter_info(&self) -> AdapterInfo {
        self.coordinator.adapter().info()
    }

    pub fn phase(&self) -> SessionPhase {
        self.coordinator.session().phase()
    }

    pub fn is_failed(&self) -> bool {
        self.failed || self.phase() == SessionPhase::Error
    }

    /// True while the adapter still owes events and the UI should keep ticking.
    pub fn is_busy(&self) -> bool {
        !self.failed
            && self.coordinator.is_active()
            && matches!(
                self.phase(),
                SessionPhase::Starting | SessionPhase::Streaming | SessionPhase::Cancelling
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::AdapterEventKind;
    use crate::mock_adapter::{MockAdapter, MockScenario};

    fn ready_chat(scenario: MockScenario) -> ChatController<MockAdapter> {
        let adapter = MockAdapter::new(scenario);
        let id = SessionId::new("chat-test").unwrap();
        let mut chat = ChatController::start(id, adapter, None).unwrap();
        while chat.is_busy() {
            chat.tick().unwrap();
        }
        chat
    }

    #[test]
    fn reply_batches_events_and_becomes_a_message() {
        let chunks = vec!["Halo ".to_string(), "Eguh".to_string()];
        let mut chat = ready_chat(MockScenario::happy_path(chunks));
        assert!(chat.adapter_info().is_simulated);

        chat.send("hai").unwrap();
        let report = chat.tick().unwrap();
        assert_eq!(report.events_applied, 3);
        assert_eq!(chat.messages().len(), 2);
        assert_eq!(chat.messages()[1].text(), "Halo Eguh");
        assert_eq!(chat.phase(), SessionPhase::Ready);
        assert!(!chat.is_busy());
        assert!(!chat.is_failed());
    }

    #[test]
    fn blank_prompt_adds_no_message() {
        let mut chat = ready_chat(MockScenario::happy_path(vec!["ok".to_string()]));
        assert!(chat.send("   ").is_err());
        assert!(chat.messages().is_empty());
    }

    #[test]
    fn permission_and_cancel_flow_through_controller() {
        let prompt = PermissionPrompt {
            request_id: "req-1".to_string(),
            tool_name: "shell".to_string(),
            summary: "ls".to_string(),
        };
        let mut chat = ready_chat(MockScenario::with_permission(
            prompt,
            vec![
                AdapterEventKind::TextChunk {
                    delta: "approved".to_string(),
                },
                AdapterEventKind::Completed,
            ],
            vec![AdapterEventKind::Completed],
        ));
        chat.send("run").unwrap();
        chat.tick().unwrap();
        assert_eq!(chat.phase(), SessionPhase::AwaitingPermission);
        assert!(!chat.is_busy());
        assert_eq!(chat.pending_permission().unwrap().request_id, "req-1");

        chat.resolve_permission("req-1", PermissionDecision::Approve)
            .unwrap();
        assert!(chat.is_busy());
        chat.tick().unwrap();
        assert_eq!(chat.phase(), SessionPhase::Ready);
        assert_eq!(chat.messages().len(), 2);
        assert_eq!(chat.messages()[1].text(), "approved");

        let mut cancellable = ready_chat(MockScenario::cancellable(vec!["partial".to_string()]));
        cancellable.send("stop").unwrap();
        cancellable.tick().unwrap();
        assert_eq!(cancellable.streaming_text(), "partial");
        assert_eq!(cancellable.cancel().unwrap(), SessionPhase::Cancelling);
        cancellable.tick().unwrap();
        assert_eq!(cancellable.phase(), SessionPhase::Ready);
        assert!(cancellable.streaming_text().is_empty());
    }

    #[test]
    fn failure_sets_is_failed_and_restart_resets_session() {
        let mut chat = ready_chat(MockScenario::terminal_failure(
            vec!["partial".to_string()],
            "boom",
        ));
        chat.send("crash").unwrap();
        chat.tick().unwrap();
        assert!(chat.is_failed());
        assert!(!chat.is_busy());

        let new_id = SessionId::new("chat-restarted").unwrap();
        let new_adapter = MockAdapter::new(MockScenario::happy_path(vec!["ok".to_string()]));
        chat.restart(new_id, new_adapter, None).unwrap();
        assert!(!chat.is_failed());
        assert!(chat.messages().is_empty());
        while chat.is_busy() {
            chat.tick().unwrap();
        }
        assert_eq!(chat.phase(), SessionPhase::Ready);
        chat.send("again").unwrap();
        chat.tick().unwrap();
        assert_eq!(chat.messages().len(), 2);
    }
}
