use std::path::PathBuf;

use crate::adapter::AgentAdapter;
use crate::coordinator::{CoordinatorError, SessionCoordinator, StepReport, StepStatus};
use crate::session::Session;
use crate::session_event::{SessionId, SessionPhase};
use crate::transcript::TranscriptRecord;

/// One conversation: the coordinator plus the finalized messages the UI renders.
pub struct ChatController<A: AgentAdapter> {
    coordinator: SessionCoordinator<A>,
    messages: Vec<TranscriptRecord>,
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
        })
    }

    pub fn send(&mut self, prompt: &str) -> Result<(), CoordinatorError> {
        let record = self.coordinator.submit_prompt(prompt)?;
        self.messages.push(record);
        Ok(())
    }

    /// Applies at most one adapter event, so the UI can repaint between chunks.
    pub fn tick(&mut self) -> Result<StepReport, CoordinatorError> {
        let report = self.coordinator.step(1)?;
        if let StepStatus::StoppedOnError { error } = &report.status {
            return Err(error.clone());
        }
        self.messages.extend_from_slice(&report.eligible_records);
        Ok(report)
    }

    pub fn messages(&self) -> &[TranscriptRecord] {
        &self.messages
    }

    pub fn streaming_text(&self) -> &str {
        self.coordinator.session().streaming_text()
    }

    pub fn phase(&self) -> SessionPhase {
        self.coordinator.session().phase()
    }

    /// True while the adapter still owes events and the UI should keep ticking.
    pub fn is_busy(&self) -> bool {
        self.coordinator.is_active()
            && matches!(
                self.phase(),
                SessionPhase::Starting | SessionPhase::Streaming | SessionPhase::Cancelling
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_adapter::{MockAdapter, MockScenario};

    fn ready_chat(chunks: &[&str]) -> ChatController<MockAdapter> {
        let chunks = chunks.iter().map(|c| c.to_string()).collect();
        let adapter = MockAdapter::new(MockScenario::happy_path(chunks));
        let id = SessionId::new("chat-test").unwrap();
        let mut chat = ChatController::start(id, adapter, None).unwrap();
        while chat.is_busy() {
            chat.tick().unwrap();
        }
        chat
    }

    #[test]
    fn reply_streams_then_becomes_a_message() {
        let mut chat = ready_chat(&["Halo ", "Eguh"]);
        chat.send("hai").unwrap();
        chat.tick().unwrap();
        assert_eq!(chat.streaming_text(), "Halo ");
        while chat.is_busy() {
            chat.tick().unwrap();
        }
        assert_eq!(chat.messages().len(), 2);
        assert_eq!(chat.phase(), SessionPhase::Ready);
    }

    #[test]
    fn blank_prompt_adds_no_message() {
        let mut chat = ready_chat(&["ok"]);
        assert!(chat.send("   ").is_err());
        assert!(chat.messages().is_empty());
    }
}
