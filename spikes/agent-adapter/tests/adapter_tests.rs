use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pond_agent_adapter_spike::acp::run_acp_session;
use pond_agent_adapter_spike::core::{
    EngineError, EngineEvent, PermissionDecision, RunOptions, SubprocessSpec, ToolStatus,
};
use pond_agent_adapter_spike::goose::GooseConfig;

fn fake_agent_spec() -> SubprocessSpec {
    SubprocessSpec {
        program: PathBuf::from(env!("CARGO_BIN_EXE_pond-agent-adapter-spike")),
        args: vec!["fake-acp-server".to_string()],
        env: Vec::new(),
    }
}

fn collect_options(
    prompt: &str,
    cancel_after_first_chunk: bool,
    decision: PermissionDecision,
) -> (RunOptions, Arc<Mutex<Vec<EngineEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let options = RunOptions {
        cwd: std::env::temp_dir(),
        prompt: Some(prompt.to_string()),
        cancel_after_first_chunk,
        on_event: Arc::new(move |ev| {
            sink_events.lock().unwrap().push(ev);
        }),
        on_permission: Arc::new(move |_| decision),
    };
    (options, events)
}

#[test]
fn goose_config_builds_spec_without_secrets() {
    let cfg = GooseConfig {
        binary: Some(PathBuf::from("/opt/bin/goose")),
        builtins: vec!["developer".to_string()],
        disable_keyring: true,
    };
    let spec = cfg.to_subprocess_spec();
    assert_eq!(spec.program, PathBuf::from("/opt/bin/goose"));
    assert_eq!(spec.args, vec!["acp", "--with-builtin", "developer"]);
    assert_eq!(
        spec.env,
        vec![("GOOSE_DISABLE_KEYRING".to_string(), "1".to_string())]
    );
}

#[tokio::test]
async fn missing_binary_returns_typed_error() {
    let spec = GooseConfig::default()
        .with_binary(PathBuf::from("/nonexistent/pond-missing-goose"))
        .to_subprocess_spec();
    let (opts, _) = collect_options("hello", false, PermissionDecision::Deny);
    let err = run_acp_session(&spec, opts, true).await.unwrap_err();
    assert!(
        matches!(err, EngineError::BinaryNotFound { .. }),
        "expected BinaryNotFound, got {err:?}"
    );
}

#[tokio::test]
async fn acp_streams_text_thoughts_and_tool_updates() {
    let (opts, events) = collect_options("hello", false, PermissionDecision::Deny);
    let report = run_acp_session(&fake_agent_spec(), opts, true)
        .await
        .expect("fake ACP streaming turn should succeed");

    assert_eq!(report.engine.name, "pond-fake-acp-agent");
    assert_eq!(report.session_id.unwrap().0, "fake-session-1");
    assert_eq!(report.turn_outcome.unwrap().stop_reason, "EndTurn");

    let recorded = events.lock().unwrap();
    let text: String = recorded
        .iter()
        .filter_map(|e| match e {
            EngineEvent::TextChunk(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Hello from fake ACP!");
    assert!(recorded.contains(&EngineEvent::ThoughtChunk("thinking...".to_string())));
    assert!(recorded.contains(&EngineEvent::ToolActivity {
        id: "tool-1".to_string(),
        title: "Inspect workspace".to_string(),
        status: ToolStatus::InProgress,
    }));
    assert!(recorded.contains(&EngineEvent::ToolActivity {
        id: "tool-1".to_string(),
        title: String::new(),
        status: ToolStatus::Completed,
    }));
}

#[tokio::test]
async fn acp_permission_deny_propagates_to_agent() {
    let (opts, events) = collect_options("permission", false, PermissionDecision::Deny);
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        run_acp_session(&fake_agent_spec(), opts, true),
    )
    .await
    .expect("permission deny turn must not hang")
    .expect("permission deny turn should complete cleanly");

    let text: String = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            EngineEvent::TextChunk(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "permission-outcome:reject_once");
}

#[tokio::test]
async fn acp_permission_allow_once_propagates_to_agent() {
    let (opts, events) = collect_options("permission", false, PermissionDecision::AllowOnce);
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        run_acp_session(&fake_agent_spec(), opts, true),
    )
    .await
    .expect("permission allow turn must not hang")
    .expect("permission allow turn should complete cleanly");

    let text: String = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            EngineEvent::TextChunk(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "permission-outcome:allow_once");
}

#[tokio::test]
async fn acp_cancel_stops_slow_stream() {
    let (opts, events) = collect_options("slow", true, PermissionDecision::Deny);
    let report = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        run_acp_session(&fake_agent_spec(), opts, true),
    )
    .await
    .expect("cancel must finish promptly")
    .expect("cancelled turn should return report");

    assert_eq!(report.turn_outcome.unwrap().stop_reason, "Cancelled");
    let chunk_count = events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, EngineEvent::TextChunk(_)))
        .count();
    assert!(
        (1..20).contains(&chunk_count),
        "expected stream to stop early, got {chunk_count} chunks"
    );
}

#[tokio::test]
async fn acp_unexpected_subprocess_exit_returns_error() {
    let (opts, _) = collect_options("crash", false, PermissionDecision::Deny);
    let err = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        run_acp_session(&fake_agent_spec(), opts, true),
    )
    .await
    .expect("crash test must not hang")
    .unwrap_err();

    match err {
        EngineError::ProcessExitedUnexpectedly(msg) => {
            assert!(
                msg.contains("42") || msg.contains("fake-acp-agent") || !msg.is_empty(),
                "expected diagnostic detail, got: {msg}"
            );
        }
        other => panic!("expected ProcessExitedUnexpectedly, got: {other:?}"),
    }
}
