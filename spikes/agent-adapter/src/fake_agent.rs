//! Synthetic ACP v1 stdio agent strictly for deterministic subprocess tests.
//!
//! This module is NEVER a substitute for live Goose validation. It exercises
//! real ACP v1 JSON-RPC framing, streaming, permission requests, cancellation,
//! and abrupt process crashes over `stdin`/`stdout`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, ContentBlock, ContentChunk, Implementation, InitializeRequest,
    InitializeResponse, NewSessionRequest, NewSessionResponse, PermissionOption,
    PermissionOptionKind, PromptRequest, PromptResponse, RequestPermissionOutcome,
    RequestPermissionRequest, SessionId, SessionNotification, SessionUpdate, StopReason, ToolCall,
    ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol::{Agent, Stdio};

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

/// Runs the synthetic ACP v1 server over `stdin`/`stdout`.
pub async fn run_fake_acp_server() -> Result<(), Box<dyn std::error::Error>> {
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_for_notif = cancelled.clone();
    let cancel_for_prompt = cancelled.clone();

    Agent
        .v1()
        .name("pond-fake-acp-agent")
        .on_receive_request(
            async move |req: InitializeRequest, responder, _cx| {
                let _ = req.protocol_version;
                let version = ProtocolVersion::V1;
                responder.respond(
                    InitializeResponse::new(version)
                        .agent_capabilities(AgentCapabilities::new().load_session(false))
                        .agent_info(Implementation::new("pond-fake-acp-agent", "0.1.0")),
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_req: NewSessionRequest, responder, _cx| {
                responder.respond(NewSessionResponse::new(SessionId::new("fake-session-1")))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |_notif: agent_client_protocol::v1::schema::CancelNotification, _cx| {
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
                cx.spawn(async move {
                    if prompt.contains("crash") {
                        eprintln!("fake-acp-agent: simulated fatal crash (exit 42)");
                        std::process::exit(42);
                    }

                    if prompt.contains("slow") {
                        cancel_flag.store(false, Ordering::SeqCst);
                        cx_task.send_notification(SessionNotification::new(
                            sid.clone(),
                            SessionUpdate::AgentMessageChunk(ContentChunk::new("chunk-1 ".into())),
                        ))?;
                        for idx in 2..=20 {
                            tokio::time::sleep(Duration::from_millis(80)).await;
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

                    if prompt.contains("permission") {
                        let tool_update = ToolCallUpdate::new(
                            "call-perm-1",
                            ToolCallUpdateFields::new().title("Write test file"),
                        );
                        let options = vec![
                            PermissionOption::new(
                                "allow_once",
                                "Allow once",
                                PermissionOptionKind::AllowOnce,
                            ),
                            PermissionOption::new(
                                "reject_once",
                                "Deny",
                                PermissionOptionKind::RejectOnce,
                            ),
                        ];
                        let outcome = cx_task
                            .send_request(RequestPermissionRequest::new(
                                sid.clone(),
                                tool_update,
                                options,
                            ))
                            .block_task()
                            .await?;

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

                    cx_task.send_notification(SessionNotification::new(
                        sid.clone(),
                        SessionUpdate::AgentThoughtChunk(ContentChunk::new("thinking...".into())),
                    ))?;
                    cx_task.send_notification(SessionNotification::new(
                        sid.clone(),
                        SessionUpdate::ToolCall(
                            ToolCall::new("tool-1", "Inspect workspace")
                                .status(ToolCallStatus::InProgress),
                        ),
                    ))?;
                    cx_task.send_notification(SessionNotification::new(
                        sid.clone(),
                        SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                            "tool-1",
                            ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
                        )),
                    ))?;
                    cx_task.send_notification(SessionNotification::new(
                        sid.clone(),
                        SessionUpdate::AgentMessageChunk(ContentChunk::new("Hello ".into())),
                    ))?;
                    cx_task.send_notification(SessionNotification::new(
                        sid,
                        SessionUpdate::AgentMessageChunk(ContentChunk::new(
                            "from fake ACP!".into(),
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
