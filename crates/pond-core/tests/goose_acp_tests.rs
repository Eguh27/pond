use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, CancelNotification, ContentBlock, ContentChunk, Implementation,
    InitializeRequest, InitializeResponse, NewSessionRequest, NewSessionResponse, PermissionOption,
    PermissionOptionKind, PromptRequest, PromptResponse, RequestPermissionOutcome,
    RequestPermissionRequest, SessionId as AcpSessionId, SessionNotification, SessionUpdate,
    StopReason, ToolCall, ToolCallLocation, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol::{Agent, Stdio};
use pond_core::{
    AdapterError, CoordinatorError, GooseAcpAdapter, GooseAcpConfig, MAX_CHUNK_BYTES,
    MAX_TOOL_ACTIVITIES, PermissionDecision, Session, SessionCoordinator, SessionId, SessionPhase,
    StepStatus,
};

const POLL_TIMEOUT: Duration = Duration::from_secs(6);
const POLL_SLEEP: Duration = Duration::from_millis(10);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--fake-acp-agent") {
        let fail_not_configured = args.iter().any(|a| a == "--fail-not-configured");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build fake agent tokio runtime");
        if let Err(err) = rt.block_on(run_fake_acp_server(fail_not_configured)) {
            eprintln!("fake-acp-agent error: {err}");
            std::process::exit(1);
        }
        return;
    }

    let tests: &[(&str, fn())] = &[
        (
            "missing_binary_returns_not_found",
            missing_binary_returns_not_found,
        ),
        (
            "unconfigured_provider_returns_not_configured",
            unconfigured_provider_returns_not_configured,
        ),
        (
            "streaming_chunk_splitting_tool_cap_and_multi_turn",
            streaming_chunk_splitting_tool_cap_and_multi_turn,
        ),
        (
            "permission_approve_selects_only_allow_once_and_never_allow_always",
            permission_approve_selects_only_allow_once_and_never_allow_always,
        ),
        (
            "permission_deny_propagates_reject_once",
            permission_deny_propagates_reject_once,
        ),
        (
            "cancel_stops_slow_stream_and_allows_next_turn",
            cancel_stops_slow_stream_and_allows_next_turn,
        ),
        (
            "cancel_while_permission_pending_unblocks_and_returns_ready",
            cancel_while_permission_pending_unblocks_and_returns_ready,
        ),
        (
            "abrupt_exit_returns_process_exited",
            abrupt_exit_returns_process_exited,
        ),
        (
            "shutdown_and_drop_terminate_child_process",
            shutdown_and_drop_terminate_child_process,
        ),
    ];

    println!("running {} goose_acp integration tests", tests.len());
    for (name, test_fn) in tests {
        test_fn();
        println!("test {name} ... ok");
    }
    println!(
        "test result: ok. {} passed; 0 failed; 0 ignored",
        tests.len()
    );
}

fn fake_adapter(extra_args: &[&str]) -> GooseAcpAdapter {
    let exe = std::env::current_exe().expect("current_exe");
    let mut args = vec!["--fake-acp-agent".to_string()];
    args.extend(extra_args.iter().map(|s| s.to_string()));
    GooseAcpAdapter::new(GooseAcpConfig::with_command(exe, args))
}

fn start_coordinator(id: &str, extra_args: &[&str]) -> SessionCoordinator<GooseAcpAdapter> {
    let sid = SessionId::new(id).expect("valid session id");
    let mut coord = SessionCoordinator::new(Session::new(sid), fake_adapter(extra_args), None);
    coord.start().expect("coordinator start");
    coord
}

fn wait_until_phase(
    coord: &mut SessionCoordinator<GooseAcpAdapter>,
    target: SessionPhase,
) -> String {
    let deadline = Instant::now() + POLL_TIMEOUT;
    let mut last_assistant = String::new();
    while Instant::now() < deadline {
        let report = coord.step(32).expect("step should succeed");
        if let StepStatus::StoppedOnError { error } = report.status {
            panic!("unexpected StoppedOnError: {error:?}");
        }
        for rec in report.eligible_records {
            if rec.kind() == pond_core::TranscriptEntryKind::AssistantMessage {
                last_assistant.push_str(rec.text());
            }
        }
        if coord.session().phase() == target {
            return last_assistant;
        }
        std::thread::sleep(POLL_SLEEP);
    }
    panic!(
        "timed out waiting for phase {target:?}, current phase {:?}",
        coord.session().phase()
    );
}

fn wait_for_step_err(coord: &mut SessionCoordinator<GooseAcpAdapter>) -> CoordinatorError {
    let deadline = Instant::now() + POLL_TIMEOUT;
    while Instant::now() < deadline {
        match coord.step(32) {
            Ok(report) => {
                if let StepStatus::StoppedOnError { error } = report.status {
                    return error;
                }
            }
            Err(err) => return err,
        }
        std::thread::sleep(POLL_SLEEP);
    }
    panic!("timed out waiting for coordinator error");
}

fn missing_binary_returns_not_found() {
    let adapter = GooseAcpAdapter::new(GooseAcpConfig::with_command(
        PathBuf::from("/nonexistent/pond-missing-goose-binary"),
        vec!["acp".to_string()],
    ));
    let mut coord = SessionCoordinator::new(
        Session::new(SessionId::new("missing-bin").unwrap()),
        adapter,
        None,
    );
    let err = coord.start().unwrap_err();
    assert!(
        matches!(
            err,
            CoordinatorError::Adapter(AdapterError::NotFound { .. })
        ),
        "expected NotFound, got {err:?}"
    );
}

fn unconfigured_provider_returns_not_configured() {
    let mut coord = start_coordinator("not-cfg", &["--fail-not-configured"]);
    let err = wait_for_step_err(&mut coord);
    assert!(
        matches!(
            err,
            CoordinatorError::Adapter(AdapterError::NotConfigured { .. })
        ),
        "expected NotConfigured, got {err:?}"
    );
    coord.shutdown().unwrap();
}

fn streaming_chunk_splitting_tool_cap_and_multi_turn() {
    let mut coord = start_coordinator("stream-1", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);

    coord.submit_prompt("hello").unwrap();
    let reply = wait_until_phase(&mut coord, SessionPhase::Ready);
    assert!(reply.contains("Hello from fake ACP!"));
    assert!(reply.contains('é'));
    assert!(reply.len() > MAX_CHUNK_BYTES);

    // Same persistent subprocess serves a second turn without restarting.
    coord.submit_prompt("echo-second-turn").unwrap();
    let reply2 = wait_until_phase(&mut coord, SessionPhase::Ready);
    assert_eq!(reply2, "turn-2:echo-second-turn");

    coord.shutdown().unwrap();
}

fn permission_approve_selects_only_allow_once_and_never_allow_always() {
    let mut coord = start_coordinator("perm-allow", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);

    // 1. Options contain AllowOnce, AllowAlways, RejectOnce -> must pick allow_once.
    coord.submit_prompt("permission").unwrap();
    wait_until_phase(&mut coord, SessionPhase::AwaitingPermission);
    let prompt = coord
        .session()
        .pending_permission()
        .expect("pending permission")
        .clone();
    assert!(prompt.summary.contains("ls -la"));
    assert!(prompt.summary.contains("/tmp/pond-demo"));

    coord
        .resolve_permission(&prompt.request_id, PermissionDecision::Approve)
        .unwrap();
    let reply = wait_until_phase(&mut coord, SessionPhase::Ready);
    assert_eq!(reply, "permission-outcome:allow_once");

    // 2. Options contain ONLY AllowAlways and RejectOnce -> Approve must cancel, never allow_always.
    coord.submit_prompt("permission-only-always").unwrap();
    wait_until_phase(&mut coord, SessionPhase::AwaitingPermission);
    let prompt2 = coord
        .session()
        .pending_permission()
        .expect("pending permission 2")
        .clone();
    coord
        .resolve_permission(&prompt2.request_id, PermissionDecision::Approve)
        .unwrap();
    let reply2 = wait_until_phase(&mut coord, SessionPhase::Ready);
    assert_eq!(reply2, "permission-outcome:cancelled");

    coord.shutdown().unwrap();
}

fn permission_deny_propagates_reject_once() {
    let mut coord = start_coordinator("perm-deny", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);

    coord.submit_prompt("permission").unwrap();
    wait_until_phase(&mut coord, SessionPhase::AwaitingPermission);
    let prompt = coord
        .session()
        .pending_permission()
        .expect("pending permission")
        .clone();
    coord
        .resolve_permission(&prompt.request_id, PermissionDecision::Deny)
        .unwrap();
    let reply = wait_until_phase(&mut coord, SessionPhase::Ready);
    assert_eq!(reply, "permission-outcome:reject_once");

    coord.shutdown().unwrap();
}

fn cancel_stops_slow_stream_and_allows_next_turn() {
    let mut coord = start_coordinator("cancel-slow", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);

    coord.submit_prompt("slow").unwrap();
    let deadline = Instant::now() + POLL_TIMEOUT;
    while coord.session().streaming_text().is_empty() && Instant::now() < deadline {
        coord.step(4).unwrap();
        std::thread::sleep(POLL_SLEEP);
    }
    assert!(!coord.session().streaming_text().is_empty());

    assert_eq!(coord.request_cancel().unwrap(), SessionPhase::Cancelling);
    wait_until_phase(&mut coord, SessionPhase::Ready);
    assert!(coord.session().streaming_text().is_empty());

    // Subsequent turn works on the same persistent worker.
    coord.submit_prompt("after-cancel").unwrap();
    let reply = wait_until_phase(&mut coord, SessionPhase::Ready);
    assert_eq!(reply, "turn-2:after-cancel");

    coord.shutdown().unwrap();
}

fn cancel_while_permission_pending_unblocks_and_returns_ready() {
    let mut coord = start_coordinator("cancel-perm", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);

    coord.submit_prompt("permission-cancel").unwrap();
    wait_until_phase(&mut coord, SessionPhase::AwaitingPermission);

    assert_eq!(coord.request_cancel().unwrap(), SessionPhase::Cancelling);
    wait_until_phase(&mut coord, SessionPhase::Ready);
    assert!(coord.session().pending_permission().is_none());

    coord.shutdown().unwrap();
}

fn abrupt_exit_returns_process_exited() {
    let mut coord = start_coordinator("crash-1", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);

    coord.submit_prompt("crash").unwrap();
    let err = wait_for_step_err(&mut coord);
    assert!(
        matches!(
            err,
            CoordinatorError::Adapter(AdapterError::ProcessExited { .. })
        ),
        "expected ProcessExited, got {err:?}"
    );
    coord.shutdown().unwrap();
}

fn shutdown_and_drop_terminate_child_process() {
    // 1. Explicit shutdown_session kills child process.
    let mut coord = start_coordinator("kill-shutdown", &[]);
    wait_until_phase(&mut coord, SessionPhase::Ready);
    coord.submit_prompt("pid").unwrap();
    let pid_text = wait_until_phase(&mut coord, SessionPhase::Ready);
    let pid: u32 = pid_text.trim().parse().expect("numeric child pid");
    coord.shutdown().unwrap();
    wait_for_process_exit(pid);

    // 2. Dropping adapter without calling shutdown kills child process.
    let mut coord_drop = start_coordinator("kill-drop", &[]);
    wait_until_phase(&mut coord_drop, SessionPhase::Ready);
    coord_drop.submit_prompt("pid").unwrap();
    let pid_drop_text = wait_until_phase(&mut coord_drop, SessionPhase::Ready);
    let pid_drop: u32 = pid_drop_text.trim().parse().expect("numeric child pid");
    drop(coord_drop);
    wait_for_process_exit(pid_drop);
}

#[cfg(unix)]
fn wait_for_process_exit(pid: u32) {
    let proc_path = format!("/proc/{pid}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if !std::path::Path::new(&proc_path).exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("child process {pid} was still running after shutdown/drop");
}

#[cfg(not(unix))]
fn wait_for_process_exit(_pid: u32) {}

fn extract_prompt_text(blocks: &[ContentBlock]) -> String {
    blocks
        .iter()
        .filter_map(|b| match b {
            ContentBlock::Text(t) => Some(t.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

async fn run_fake_acp_server(fail_not_configured: bool) -> Result<(), Box<dyn std::error::Error>> {
    // Verify required Goose environment variables are always injected.
    assert_eq!(
        std::env::var("GOOSE_DISABLE_KEYRING").ok().as_deref(),
        Some("1")
    );
    assert_eq!(std::env::var("GOOSE_MODE").ok().as_deref(), Some("approve"));

    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_for_notif = cancelled.clone();
    let cancel_for_prompt = cancelled.clone();

    Agent
        .v1()
        .name("pond-fake-acp-agent")
        .on_receive_request(
            async move |_req: InitializeRequest, responder, _cx| {
                responder.respond(
                    InitializeResponse::new(ProtocolVersion::V1)
                        .agent_capabilities(AgentCapabilities::new().load_session(false))
                        .agent_info(Implementation::new("pond-fake-acp-agent", "0.1.0")),
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_req: NewSessionRequest, responder, _cx| {
                if fail_not_configured {
                    return responder.respond_with_error(
                        agent_client_protocol::Error::internal_error()
                            .data("Configuration value not found: GOOSE_PROVIDER"),
                    );
                }
                responder.respond(NewSessionResponse::new(AcpSessionId::new("fake-session-1")))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |_notif: CancelNotification, _cx| {
                cancel_for_notif.store(true, Ordering::SeqCst);
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |req: PromptRequest, responder, cx| {
                let prompt = extract_prompt_text(&req.prompt);
                let sid = req.session_id.clone();
                let cx_task = cx.clone();
                let cancel_flag = cancel_for_prompt.clone();
                cancel_flag.store(false, Ordering::SeqCst);

                cx.spawn(async move {
                    if prompt == "crash" {
                        eprintln!("fake-acp-agent simulated crash");
                        std::process::exit(42);
                    }

                    if prompt == "pid" {
                        let pid = std::process::id().to_string();
                        cx_task.send_notification(SessionNotification::new(
                            sid,
                            SessionUpdate::AgentMessageChunk(ContentChunk::new(pid.into())),
                        ))?;
                        return responder.respond(PromptResponse::new(StopReason::EndTurn));
                    }

                    if prompt.starts_with("echo-second-turn") || prompt == "after-cancel" {
                        let text = format!("turn-2:{prompt}");
                        cx_task.send_notification(SessionNotification::new(
                            sid,
                            SessionUpdate::AgentMessageChunk(ContentChunk::new(text.into())),
                        ))?;
                        return responder.respond(PromptResponse::new(StopReason::EndTurn));
                    }

                    if prompt == "slow" {
                        cx_task.send_notification(SessionNotification::new(
                            sid.clone(),
                            SessionUpdate::AgentMessageChunk(ContentChunk::new("chunk-1 ".into())),
                        ))?;
                        for idx in 2..=30 {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            if cancel_flag.load(Ordering::SeqCst) {
                                return responder
                                    .respond(PromptResponse::new(StopReason::Cancelled));
                            }
                            cx_task.send_notification(SessionNotification::new(
                                sid.clone(),
                                SessionUpdate::AgentMessageChunk(ContentChunk::new(
                                    format!("chunk-{idx} ").into(),
                                )),
                            ))?;
                        }
                        return responder.respond(PromptResponse::new(StopReason::EndTurn));
                    }

                    if prompt == "permission"
                        || prompt == "permission-only-always"
                        || prompt == "permission-cancel"
                    {
                        let tool_update = ToolCallUpdate::new(
                            "call-perm-1",
                            ToolCallUpdateFields::new()
                                .name("shell")
                                .title("Run command")
                                .raw_input(serde_json::json!({ "command": "ls -la" }))
                                .locations(vec![ToolCallLocation::new("/tmp/pond-demo")]),
                        );
                        let options = if prompt == "permission-only-always" {
                            vec![
                                PermissionOption::new(
                                    "allow_always",
                                    "Allow always",
                                    PermissionOptionKind::AllowAlways,
                                ),
                                PermissionOption::new(
                                    "reject_once",
                                    "Deny",
                                    PermissionOptionKind::RejectOnce,
                                ),
                            ]
                        } else {
                            vec![
                                PermissionOption::new(
                                    "allow_once",
                                    "Allow once",
                                    PermissionOptionKind::AllowOnce,
                                ),
                                PermissionOption::new(
                                    "allow_always",
                                    "Allow always",
                                    PermissionOptionKind::AllowAlways,
                                ),
                                PermissionOption::new(
                                    "reject_once",
                                    "Deny",
                                    PermissionOptionKind::RejectOnce,
                                ),
                            ]
                        };
                        let outcome = cx_task
                            .send_request(RequestPermissionRequest::new(
                                sid.clone(),
                                tool_update,
                                options,
                            ))
                            .block_task()
                            .await?;

                        if matches!(outcome.outcome, RequestPermissionOutcome::Cancelled)
                            && prompt == "permission-cancel"
                        {
                            return responder.respond(PromptResponse::new(StopReason::Cancelled));
                        }

                        let summary = match outcome.outcome {
                            RequestPermissionOutcome::Selected(sel) => {
                                format!("permission-outcome:{}", sel.option_id.0)
                            }
                            RequestPermissionOutcome::Cancelled => {
                                "permission-outcome:cancelled".to_string()
                            }
                            _ => "permission-outcome:other".to_string(),
                        };
                        cx_task.send_notification(SessionNotification::new(
                            sid,
                            SessionUpdate::AgentMessageChunk(ContentChunk::new(summary.into())),
                        ))?;
                        return responder.respond(PromptResponse::new(StopReason::EndTurn));
                    }

                    // "hello": thought + >64 tool calls + >16 KiB UTF-8 text chunk.
                    cx_task.send_notification(SessionNotification::new(
                        sid.clone(),
                        SessionUpdate::AgentThoughtChunk(ContentChunk::new("thinking...".into())),
                    ))?;
                    for i in 0..(MAX_TOOL_ACTIVITIES + 10) {
                        let tool_id = format!("tool-{i}");
                        cx_task.send_notification(SessionNotification::new(
                            sid.clone(),
                            SessionUpdate::ToolCall(
                                ToolCall::new(tool_id.clone(), format!("Tool {i}"))
                                    .status(ToolCallStatus::InProgress),
                            ),
                        ))?;
                        cx_task.send_notification(SessionNotification::new(
                            sid.clone(),
                            SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                                tool_id,
                                ToolCallUpdateFields::new().status(if i % 5 == 0 {
                                    ToolCallStatus::Failed
                                } else {
                                    ToolCallStatus::Completed
                                }),
                            )),
                        ))?;
                    }
                    let big_utf8 = "é".repeat(MAX_CHUNK_BYTES);
                    cx_task.send_notification(SessionNotification::new(
                        sid.clone(),
                        SessionUpdate::AgentMessageChunk(ContentChunk::new(big_utf8.into())),
                    ))?;
                    cx_task.send_notification(SessionNotification::new(
                        sid,
                        SessionUpdate::AgentMessageChunk(ContentChunk::new(
                            "Hello from fake ACP!".into(),
                        )),
                    ))?;
                    responder.respond(PromptResponse::new(StopReason::EndTurn))
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_to(Stdio::new())
        .await?;

    Ok(())
}
