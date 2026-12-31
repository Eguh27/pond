//! Generic ACP v1 protocol adapter built on `agent-client-protocol` 5.10.0.
//!
//! Translates ACP v1 JSON-RPC messages and child-process failures into Pond's
//! engine-independent types in `crate::core`.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    CancelNotification, ContentBlock, InitializeRequest, NewSessionRequest, PermissionOptionKind,
    PromptRequest, RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate, ToolCallStatus,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Client};

use crate::core::{
    EngineError, EngineEvent, EngineInfo, PermissionDecision, PermissionPrompt, RunOptions,
    RunReport, SessionId, SubprocessSpec, ToolStatus, TurnOutcome,
};

fn binary_exists(program: &Path) -> bool {
    if program.is_absolute() || program.components().count() > 1 {
        return program.is_file();
    }

    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };

    std::env::split_paths(&path_var).any(|dir| dir.join(program).is_file())
}

fn map_tool_status(status: ToolCallStatus) -> ToolStatus {
    match status {
        ToolCallStatus::Pending => ToolStatus::Pending,
        ToolCallStatus::InProgress => ToolStatus::InProgress,
        ToolCallStatus::Completed => ToolStatus::Completed,
        ToolCallStatus::Failed => ToolStatus::Failed,
        _ => ToolStatus::InProgress,
    }
}

fn map_permission_response(
    request: &RequestPermissionRequest,
    decision: PermissionDecision,
) -> RequestPermissionResponse {
    match decision {
        PermissionDecision::AllowOnce => {
            let option_id = [
                PermissionOptionKind::AllowOnce,
                PermissionOptionKind::AllowAlways,
            ]
            .iter()
            .find_map(|kind| {
                request
                    .options
                    .iter()
                    .find(|opt| opt.kind == *kind)
                    .map(|opt| opt.option_id.clone())
            });

            match option_id {
                Some(id) => RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                    SelectedPermissionOutcome::new(id),
                )),
                None => RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled),
            }
        }
        PermissionDecision::Deny => {
            let reject_id = request
                .options
                .iter()
                .find(|opt| {
                    matches!(
                        opt.kind,
                        PermissionOptionKind::RejectOnce | PermissionOptionKind::RejectAlways
                    )
                })
                .map(|opt| opt.option_id.clone());

            match reject_id {
                Some(id) => RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                    SelectedPermissionOutcome::new(id),
                )),
                None => RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled),
            }
        }
    }
}

fn classify_error(err: agent_client_protocol::Error) -> EngineError {
    let msg = err.to_string();
    let lower = msg.to_lowercase();
    if lower.contains("exited")
        || lower.contains("eof")
        || lower.contains("broken pipe")
        || lower.contains("connection closed")
        || lower.contains("closed unexpectedly")
    {
        EngineError::ProcessExitedUnexpectedly(msg)
    } else {
        EngineError::Protocol(msg)
    }
}

fn emit_session_update(update: SessionUpdate, on_event: &dyn Fn(EngineEvent)) -> bool {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content {
                on_event(EngineEvent::TextChunk(text.text));
                return true;
            }
        }
        SessionUpdate::AgentThoughtChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content {
                on_event(EngineEvent::ThoughtChunk(text.text));
            }
        }
        SessionUpdate::ToolCall(call) => {
            on_event(EngineEvent::ToolActivity {
                id: call.tool_call_id.0.to_string(),
                title: call.title,
                status: map_tool_status(call.status),
            });
        }
        SessionUpdate::ToolCallUpdate(update) => {
            on_event(EngineEvent::ToolActivity {
                id: update.tool_call_id.0.to_string(),
                title: update.fields.title.unwrap_or_default(),
                status: update
                    .fields
                    .status
                    .map(map_tool_status)
                    .unwrap_or(ToolStatus::InProgress),
            });
        }
        _ => {}
    }
    false
}

/// Runs an ACP v1 session against any subprocess matching `SubprocessSpec`.
pub async fn run_acp_session(
    spec: &SubprocessSpec,
    options: RunOptions,
    create_session: bool,
) -> Result<RunReport, EngineError> {
    if !binary_exists(&spec.program) {
        return Err(EngineError::BinaryNotFound {
            binary: spec.program.display().to_string(),
        });
    }

    let config = AcpAgentConfig::new(spec.program.clone())
        .args(spec.args.clone())
        .envs(spec.env.clone());
    let agent = AcpAgent::new(config);

    let on_event = options.on_event.clone();
    let on_permission = options.on_permission.clone();
    let cancel_after_first = options.cancel_after_first_chunk;
    let cancel_triggered = Arc::new(AtomicBool::new(false));
    let cancel_flag = cancel_triggered.clone();
    let (cancel_tx, mut cancel_rx) = tokio::sync::mpsc::unbounded_channel::<()>();

    let mut report_out: Option<RunReport> = None;

    let result = Client
        .v1()
        .name("pond-agent-adapter-spike")
        .on_receive_notification(
            async move |notification: SessionNotification, _cx| {
                let got_text = emit_session_update(notification.update, on_event.as_ref());
                if got_text && cancel_after_first && !cancel_flag.swap(true, Ordering::SeqCst) {
                    let _ = cancel_tx.send(());
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, _cx| {
                let title = request
                    .tool_call
                    .fields
                    .title
                    .clone()
                    .unwrap_or_else(|| "tool invocation".to_string());
                let prompt = PermissionPrompt {
                    id: request.tool_call.tool_call_id.0.to_string(),
                    title,
                };
                let decision = on_permission(prompt);
                let response = map_permission_response(&request, decision);
                responder.respond(response)
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(agent, async |cx| {
            let init_res = cx
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await?;

            let engine = EngineInfo {
                name: init_res
                    .agent_info
                    .as_ref()
                    .map(|info| info.name.clone())
                    .unwrap_or_else(|| "unknown".to_string()),
                title: init_res
                    .agent_info
                    .as_ref()
                    .and_then(|info| info.title.clone()),
                version: init_res
                    .agent_info
                    .as_ref()
                    .map(|info| info.version.clone()),
                protocol_version: init_res.protocol_version.to_string(),
                supports_load_session: init_res.agent_capabilities.load_session,
            };

            if !create_session {
                report_out = Some(RunReport {
                    engine,
                    session_id: None,
                    session_error: None,
                    turn_outcome: None,
                });
                return Ok(());
            }

            let session_res = cx
                .send_request(NewSessionRequest::new(options.cwd.clone()))
                .block_task()
                .await;

            let session = match session_res {
                Ok(resp) => resp,
                Err(err) => {
                    report_out = Some(RunReport {
                        engine,
                        session_id: None,
                        session_error: Some(err.to_string()),
                        turn_outcome: None,
                    });
                    return Ok(());
                }
            };

            let raw_session_id = session.session_id.clone();
            let pond_session_id = SessionId(raw_session_id.0.to_string());

            let Some(prompt_text) = options.prompt.clone() else {
                report_out = Some(RunReport {
                    engine,
                    session_id: Some(pond_session_id),
                    session_error: None,
                    turn_outcome: None,
                });
                return Ok(());
            };

            let prompt_req = PromptRequest::new(raw_session_id.clone(), vec![prompt_text.into()]);
            let prompt_handle = cx.send_request(prompt_req);
            let mut prompt_fut = Box::pin(prompt_handle.block_task());

            let prompt_response = tokio::select! {
                res = &mut prompt_fut => res?,
                Some(_) = cancel_rx.recv() => {
                    cx.send_notification(CancelNotification::new(raw_session_id))?;
                    prompt_fut.await?
                }
            };

            let stop_reason = format!("{:?}", prompt_response.stop_reason);
            options.on_event.as_ref()(EngineEvent::Completed {
                stop_reason: stop_reason.clone(),
            });

            report_out = Some(RunReport {
                engine,
                session_id: Some(pond_session_id),
                session_error: None,
                turn_outcome: Some(TurnOutcome { stop_reason }),
            });
            Ok(())
        })
        .await;

    result.map_err(classify_error)?;

    report_out.ok_or_else(|| {
        EngineError::Protocol("ACP connection closed without returning a report".to_string())
    })
}
