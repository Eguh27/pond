mod adapter;
mod chat;
mod config;
mod config_store;
mod coordinator;
mod goose_acp;
mod mock_adapter;
mod route;
mod session;
mod session_event;
mod state;
mod transcript;
mod transcript_store;

pub use adapter::{
    AdapterError, AdapterEvent, AdapterEventKind, AdapterHandle, AdapterInfo, AgentAdapter,
    MAX_EVENT_BATCH, ensure_mock_engine_selected,
};
pub use chat::ChatController;
pub use config::{CURRENT_SCHEMA_VERSION, ConfigError, ConfigSource, EngineMode, PondConfig};
pub use config_store::{ConfigLoadOutcome, ConfigSaveOutcome, load_config, save_config};
pub use coordinator::{
    CoordinatorError, MAX_DRAIN_STEPS, SessionCoordinator, StepReport, StepStatus,
};
pub use goose_acp::{GooseAcpAdapter, GooseAcpConfig};
pub use mock_adapter::{MAX_MOCK_QUEUE_EVENTS, MockAdapter, MockScenario, MockTurnScript};
pub use route::Route;
pub use session::{ReduceOutcome, Session};
pub use session_event::{
    MAX_ASSISTANT_TEXT_BYTES, MAX_CHUNK_BYTES, MAX_ERROR_MESSAGE_BYTES, MAX_PERMISSION_ID_LEN,
    MAX_PROMPT_BYTES, MAX_RUNTIME_THOUGHT_BYTES, MAX_SESSION_ID_LEN, MAX_TOOL_ACTIVITIES,
    MAX_TOOL_NAME_LEN, MAX_TOOL_SUMMARY_BYTES, PermissionDecision, PermissionPrompt, SessionError,
    SessionEvent, SessionEventKind, SessionFailure, SessionId, SessionPhase, ToolActivityRecord,
    ToolActivityStatus,
};
pub use state::{AgentStatus, AppState, ExecutionContext, ExecutionMode};
pub use transcript::{
    MAX_RECORD_BYTES, MAX_TRANSCRIPT_BYTES, TRANSCRIPT_SCHEMA_VERSION, TranscriptEntryKind,
    TranscriptError, TranscriptRecord, next_expected_sequence,
};
pub use transcript_store::{
    CorruptTailWarning, TranscriptLoadOutcome, append_record, load_transcript,
};
