use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    CancelNotification, ContentBlock, InitializeRequest, NewSessionRequest, PermissionOptionKind,
    PromptRequest, RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate, StopReason, ToolCallStatus,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Client};
use tokio::sync::{mpsc, oneshot};

use crate::adapter::{AdapterError, AdapterEvent, AdapterEventKind};
use crate::session_event::{
    MAX_ASSISTANT_TEXT_BYTES, MAX_CHUNK_BYTES, MAX_PERMISSION_ID_LEN, MAX_RUNTIME_THOUGHT_BYTES,
    MAX_TOOL_ACTIVITIES, MAX_TOOL_SUMMARY_BYTES, PermissionDecision, PermissionPrompt, SessionId,
    ToolActivityRecord, ToolActivityStatus,
};

use super::limits::{
    bounded_tool_name, build_permission_summary, build_tool_activity_summary, classify_acp_error,
    extract_input_detail, split_utf8_chunks, truncate_utf8,
};

const CANCEL_WAIT_TIMEOUT: Duration = Duration::from_secs(3);

pub(super) enum WorkerCommand {
    SubmitPrompt {
        text: String,
    },
    ResolvePermission {
        request_id: String,
        decision: PermissionDecision,
    },
    Cancel,
    Shutdown,
}

pub(super) enum WorkerOutput {
    Event(AdapterEvent),
    FatalError(AdapterError),
}

pub(super) struct WorkerSharedState {
    pub(super) cancelling: AtomicBool,
    turn_active: AtomicBool,
}

impl WorkerSharedState {
    fn new() -> Self {
        Self {
            cancelling: AtomicBool::new(false),
            turn_active: AtomicBool::new(false),
        }
    }
}

pub(super) struct WorkerHandle {
    pub(super) cmd_tx: mpsc::UnboundedSender<WorkerCommand>,
    pub(super) event_rx: std::sync::mpsc::Receiver<WorkerOutput>,
    pub(super) shared: Arc<WorkerSharedState>,
    join_handle: Option<JoinHandle<()>>,
}

impl WorkerHandle {
    pub(super) fn stop(&mut self) {
        let _ = self.cmd_tx.send(WorkerCommand::Shutdown);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Default)]
struct CachedToolMeta {
    name: Option<String>,
    title: Option<String>,
    detail: Option<String>,
    locations: Vec<PathBuf>,
}

impl CachedToolMeta {
    fn merge(
        &mut self,
        name: Option<String>,
        title: Option<String>,
        detail: Option<String>,
        locations: Option<Vec<PathBuf>>,
    ) {
        if let Some(n) = name.filter(|s| !s.trim().is_empty()) {
            self.name = Some(n);
        }
        if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
            self.title = Some(t);
        }
        if let Some(d) = detail.filter(|s| !s.trim().is_empty()) {
            self.detail = Some(d);
        }
        if let Some(locs) = locations
            && !locs.is_empty()
        {
            self.locations = locs;
        }
    }
}

#[derive(Default)]
struct TurnTracker {
    streamed_text_bytes: usize,
    streamed_thought_bytes: usize,
    tool_events_emitted: usize,
    tool_meta: HashMap<String, CachedToolMeta>,
    perm_seq: u64,
}

impl TurnTracker {
    fn reset(&mut self) {
        self.streamed_text_bytes = 0;
        self.streamed_thought_bytes = 0;
        self.tool_events_emitted = 0;
        self.tool_meta.clear();
    }

    fn next_fallback_permission_id(&mut self) -> String {
        self.perm_seq = self.perm_seq.saturating_add(1);
        format!("perm-{}", self.perm_seq)
    }
}

enum PermissionResolution {
    Decide(PermissionDecision),
    Cancel,
}

struct QueuedPermission {
    prompt: PermissionPrompt,
    tx: oneshot::Sender<PermissionResolution>,
}

#[derive(Default)]
struct TurnGate {
    active_permission: Option<QueuedPermission>,
    permission_queue: VecDeque<QueuedPermission>,
    buffered_notifications: VecDeque<SessionUpdate>,
}

type SharedTurnGate = Arc<Mutex<TurnGate>>;

pub(super) struct SpawnWorkerParams {
    pub(super) program: PathBuf,
    pub(super) args: Vec<String>,
    pub(super) session_id: SessionId,
    pub(super) generation: u64,
    pub(super) cwd: PathBuf,
}

pub(super) fn spawn_worker(params: SpawnWorkerParams) -> Result<WorkerHandle, AdapterError> {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let shared = Arc::new(WorkerSharedState::new());
    let shared_for_thread = shared.clone();

    let join_handle = thread::Builder::new()
        .name("pond-goose-acp".to_string())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(_) => {
                    let _ = event_tx.send(WorkerOutput::FatalError(AdapterError::ProtocolError {
                        detail: "failed to initialize async runtime for goose acp worker",
                    }));
                    return;
                }
            };
            runtime.block_on(run_worker(params, shared_for_thread, cmd_rx, event_tx));
        })
        .map_err(|_| AdapterError::ProtocolError {
            detail: "failed to spawn goose acp worker thread",
        })?;

    Ok(WorkerHandle {
        cmd_tx,
        event_rx,
        shared,
        join_handle: Some(join_handle),
    })
}

async fn run_worker(
    params: SpawnWorkerParams,
    shared: Arc<WorkerSharedState>,
    mut cmd_rx: mpsc::UnboundedReceiver<WorkerCommand>,
    event_tx: std::sync::mpsc::Sender<WorkerOutput>,
) {
    let config = AcpAgentConfig::new(params.program)
        .args(params.args)
        .env("GOOSE_DISABLE_KEYRING", "1")
        .env("GOOSE_MODE", "approve");
    let agent = AcpAgent::new(config);

    let session_id = params.session_id;
    let generation = params.generation;
    let cwd = params.cwd;
    let tracker = Arc::new(Mutex::new(TurnTracker::default()));
    let turn_gate: SharedTurnGate = Arc::new(Mutex::new(TurnGate::default()));
    let fatal_emitted = Arc::new(AtomicBool::new(false));

    let emit_event = {
        let tx = event_tx.clone();
        let sid = session_id.clone();
        Arc::new(move |kind: AdapterEventKind| {
            let _ = tx.send(WorkerOutput::Event(AdapterEvent {
                session_id: sid.clone(),
                generation,
                kind,
            }));
        })
    };

    let emit_fatal = {
        let tx = event_tx.clone();
        let flag = fatal_emitted.clone();
        Arc::new(move |err: AdapterError| {
            if !flag.swap(true, Ordering::SeqCst) {
                let _ = tx.send(WorkerOutput::FatalError(err));
            }
        })
    };

    let notif_shared = shared.clone();
    let notif_tracker = tracker.clone();
    let notif_gate = turn_gate.clone();
    let notif_emit = emit_event.clone();

    let perm_shared = shared.clone();
    let perm_tracker = tracker.clone();
    let perm_gate = turn_gate.clone();
    let perm_emit = emit_event.clone();

    let loop_shared = shared.clone();
    let loop_tracker = tracker.clone();
    let loop_gate = turn_gate.clone();
    let loop_emit = emit_event.clone();
    let loop_fatal = emit_fatal.clone();

    let result = Client
        .v1()
        .name("pond-desktop")
        .on_receive_notification(
            async move |notification: SessionNotification, _cx| {
                handle_notification(
                    notification.update,
                    &notif_shared,
                    &notif_tracker,
                    &notif_gate,
                    notif_emit.as_ref(),
                );
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, cx| {
                if !perm_shared.turn_active.load(Ordering::SeqCst)
                    || perm_shared.cancelling.load(Ordering::SeqCst)
                {
                    return responder.respond(RequestPermissionResponse::new(
                        RequestPermissionOutcome::Cancelled,
                    ));
                }

                let (prompt, req_id) = match build_permission_prompt(&request, &perm_tracker) {
                    Ok(pair) => pair,
                    Err(oversized) => {
                        let message = format!(
                            "Permintaan izin untuk tool `{}` ditolak otomatis karena ringkasan ({} byte) melebihi batas {} byte.",
                            oversized.tool_name, oversized.actual_bytes, MAX_TOOL_SUMMARY_BYTES
                        );
                        perm_emit(AdapterEventKind::RecoverableError { message });
                        return responder.respond(map_permission_response(
                            &request,
                            PermissionResolution::Decide(PermissionDecision::Deny),
                        ));
                    }
                };
                let (tx, rx) = oneshot::channel();
                {
                    let mut gate = perm_gate.lock().unwrap_or_else(|e| e.into_inner());
                    let item = QueuedPermission {
                        prompt: prompt.clone(),
                        tx,
                    };
                    if gate.active_permission.is_none() {
                        gate.active_permission = Some(item);
                        perm_emit(AdapterEventKind::PermissionRequested(prompt));
                    } else {
                        gate.permission_queue.push_back(item);
                    }
                }

                let gate_cleanup = perm_gate.clone();
                let req_id_cleanup = req_id;
                // Wait outside on_receive_request so the ACP message loop stays responsive.
                cx.spawn(async move {
                    let resolution = rx.await.unwrap_or(PermissionResolution::Cancel);
                    {
                        let mut gate = gate_cleanup.lock().unwrap_or_else(|e| e.into_inner());
                        if gate
                            .active_permission
                            .as_ref()
                            .is_some_and(|p| p.prompt.request_id == req_id_cleanup)
                        {
                            gate.active_permission = None;
                        } else {
                            gate.permission_queue
                                .retain(|p| p.prompt.request_id != req_id_cleanup);
                        }
                    }
                    let response = map_permission_response(&request, resolution);
                    responder.respond(response)
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(agent, async |cx| {
            if let Err(err) = cx
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await
            {
                loop_fatal(classify_acp_error(&err.to_string()));
                return Ok(());
            }

            let session_resp = match cx
                .send_request(NewSessionRequest::new(cwd))
                .block_task()
                .await
            {
                Ok(resp) => resp,
                Err(err) => {
                    loop_fatal(classify_acp_error(&err.to_string()));
                    return Ok(());
                }
            };

            let acp_session_id = session_resp.session_id;
            loop_emit(AdapterEventKind::Initialized);

            while let Some(cmd) = cmd_rx.recv().await {
                match cmd {
                    WorkerCommand::Shutdown => {
                        cancel_all_pending(&loop_gate);
                        return Ok(());
                    }
                    WorkerCommand::Cancel => {
                        cancel_all_pending(&loop_gate);
                        loop_shared.cancelling.store(false, Ordering::SeqCst);
                        loop_emit(AdapterEventKind::Cancelled);
                    }
                    WorkerCommand::ResolvePermission {
                        request_id,
                        decision,
                    } => {
                        resolve_pending(
                            &loop_gate,
                            &loop_tracker,
                            &request_id,
                            decision,
                            loop_emit.as_ref(),
                        );
                    }
                    WorkerCommand::SubmitPrompt { text } => {
                        {
                            let mut guard = loop_tracker.lock().unwrap_or_else(|e| e.into_inner());
                            guard.reset();
                        }
                        cancel_all_pending(&loop_gate);
                        loop_shared.cancelling.store(false, Ordering::SeqCst);
                        loop_shared.turn_active.store(true, Ordering::SeqCst);

                        let req = PromptRequest::new(acp_session_id.clone(), vec![text.into()]);
                        let mut prompt_fut = Box::pin(cx.send_request(req).block_task());
                        let mut shutdown_requested = false;

                        loop {
                            tokio::select! {
                                res = &mut prompt_fut => {
                                    loop_shared.turn_active.store(false, Ordering::SeqCst);
                                    let was_cancelling = loop_shared.cancelling.swap(false, Ordering::SeqCst);
                                    match res {
                                        Ok(resp) => {
                                            if was_cancelling || matches!(resp.stop_reason, StopReason::Cancelled) {
                                                cancel_all_pending(&loop_gate);
                                                loop_emit(AdapterEventKind::Cancelled);
                                            } else {
                                                flush_buffered_notifications(&loop_gate, &loop_tracker, loop_emit.as_ref());
                                                cancel_all_pending(&loop_gate);
                                                loop_emit(AdapterEventKind::Completed);
                                            }
                                        }
                                        Err(err) => {
                                            cancel_all_pending(&loop_gate);
                                            loop_fatal(classify_acp_error(&err.to_string()));
                                            return Ok(());
                                        }
                                    }
                                    break;
                                }
                                maybe_cmd = cmd_rx.recv() => {
                                    match maybe_cmd {
                                        Some(WorkerCommand::ResolvePermission { request_id, decision }) => {
                                            resolve_pending(&loop_gate, &loop_tracker, &request_id, decision, loop_emit.as_ref());
                                        }
                                        Some(WorkerCommand::Cancel) => {
                                            loop_shared.cancelling.store(true, Ordering::SeqCst);
                                            cancel_all_pending(&loop_gate);
                                            let _ = cx.send_notification(CancelNotification::new(acp_session_id.clone()));

                                            let timed_out = match tokio::time::timeout(CANCEL_WAIT_TIMEOUT, &mut prompt_fut).await {
                                                Ok(Ok(_)) => false,
                                                Ok(Err(err)) => {
                                                    loop_shared.turn_active.store(false, Ordering::SeqCst);
                                                    loop_shared.cancelling.store(false, Ordering::SeqCst);
                                                    loop_fatal(classify_acp_error(&err.to_string()));
                                                    return Ok(());
                                                }
                                                Err(_) => true,
                                            };

                                            loop_shared.turn_active.store(false, Ordering::SeqCst);
                                            loop_shared.cancelling.store(false, Ordering::SeqCst);
                                            loop_emit(AdapterEventKind::Cancelled);
                                            if timed_out {
                                                return Ok(());
                                            }
                                            break;
                                        }
                                        Some(WorkerCommand::Shutdown) | None => {
                                            cancel_all_pending(&loop_gate);
                                            let _ = cx.send_notification(CancelNotification::new(acp_session_id.clone()));
                                            shutdown_requested = true;
                                            break;
                                        }
                                        Some(WorkerCommand::SubmitPrompt { .. }) => {
                                            // Coordinator prevents overlapping turns; ignore safely.
                                        }
                                    }
                                }
                            }
                        }

                        if shutdown_requested {
                            return Ok(());
                        }
                    }
                }
            }

            cancel_all_pending(&loop_gate);
            Ok(())
        })
        .await;

    cancel_all_pending(&turn_gate);
    shared.turn_active.store(false, Ordering::SeqCst);
    if let Err(err) = result {
        emit_fatal(classify_acp_error(&err.to_string()));
    }
}

fn handle_notification(
    update: SessionUpdate,
    shared: &WorkerSharedState,
    tracker: &Mutex<TurnTracker>,
    gate: &SharedTurnGate,
    emit: &dyn Fn(AdapterEventKind),
) {
    if !shared.turn_active.load(Ordering::SeqCst) || shared.cancelling.load(Ordering::SeqCst) {
        return;
    }

    let mut gate_guard = gate.lock().unwrap_or_else(|e| e.into_inner());
    if gate_guard.active_permission.is_some() {
        cache_tool_metadata(&update, tracker);
        gate_guard.buffered_notifications.push_back(update);
        return;
    }

    apply_notification(update, tracker, emit);
}

fn cache_tool_metadata(update: &SessionUpdate, tracker: &Mutex<TurnTracker>) {
    match update {
        SessionUpdate::ToolCall(call) => {
            let id = call.tool_call_id.0.to_string();
            let detail = extract_input_detail(call.raw_input.as_ref());
            let locs: Vec<PathBuf> = call.locations.iter().map(|loc| loc.path.clone()).collect();
            let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.tool_meta.entry(id).or_default();
            entry.merge(
                call.name.clone(),
                Some(call.title.clone()),
                detail,
                Some(locs),
            );
        }
        SessionUpdate::ToolCallUpdate(update) => {
            let id = update.tool_call_id.0.to_string();
            let detail = extract_input_detail(update.fields.raw_input.as_ref());
            let locs: Option<Vec<PathBuf>> = update
                .fields
                .locations
                .as_ref()
                .map(|items| items.iter().map(|loc| loc.path.clone()).collect());
            let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.tool_meta.entry(id).or_default();
            entry.merge(
                update.fields.name.clone(),
                update.fields.title.clone(),
                detail,
                locs,
            );
        }
        _ => {}
    }
}

fn apply_notification(
    update: SessionUpdate,
    tracker: &Mutex<TurnTracker>,
    emit: &dyn Fn(AdapterEventKind),
) {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content {
                let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
                for piece in split_utf8_chunks(&text.text, MAX_CHUNK_BYTES) {
                    if guard.streamed_text_bytes.saturating_add(piece.len())
                        > MAX_ASSISTANT_TEXT_BYTES
                    {
                        break;
                    }
                    guard.streamed_text_bytes += piece.len();
                    emit(AdapterEventKind::TextChunk { delta: piece });
                }
            }
        }
        SessionUpdate::AgentThoughtChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content {
                let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
                for piece in split_utf8_chunks(&text.text, MAX_CHUNK_BYTES) {
                    if guard.streamed_thought_bytes.saturating_add(piece.len())
                        > MAX_RUNTIME_THOUGHT_BYTES
                    {
                        break;
                    }
                    guard.streamed_thought_bytes += piece.len();
                    emit(AdapterEventKind::ThoughtChunk { delta: piece });
                }
            }
        }
        SessionUpdate::ToolCall(call) => {
            let id = call.tool_call_id.0.to_string();
            let detail = extract_input_detail(call.raw_input.as_ref());
            let locs: Vec<PathBuf> = call.locations.into_iter().map(|loc| loc.path).collect();
            let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.tool_meta.entry(id).or_default();
            entry.merge(call.name, Some(call.title), detail, Some(locs));
            let snapshot = terminal_tool_status(call.status)
                .map(|status| (status, entry_snapshot_fields(entry)));
            if let Some((status, fields)) = snapshot {
                emit_tool_activity(&mut guard, status, fields, emit);
            }
        }
        SessionUpdate::ToolCallUpdate(update) => {
            let id = update.tool_call_id.0.to_string();
            let detail = extract_input_detail(update.fields.raw_input.as_ref());
            let locs: Option<Vec<PathBuf>> = update
                .fields
                .locations
                .map(|items| items.into_iter().map(|loc| loc.path).collect());
            let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.tool_meta.entry(id).or_default();
            entry.merge(update.fields.name, update.fields.title, detail, locs);
            let snapshot = update
                .fields
                .status
                .and_then(terminal_tool_status)
                .map(|status| (status, entry_snapshot_fields(entry)));
            if let Some((status, fields)) = snapshot {
                emit_tool_activity(&mut guard, status, fields, emit);
            }
        }
        _ => {}
    }
}

fn entry_snapshot_fields(
    entry: &CachedToolMeta,
) -> (Option<String>, Option<String>, Option<String>, Vec<PathBuf>) {
    (
        entry.name.clone(),
        entry.title.clone(),
        entry.detail.clone(),
        entry.locations.clone(),
    )
}

fn emit_tool_activity(
    guard: &mut TurnTracker,
    status: ToolActivityStatus,
    fields: (Option<String>, Option<String>, Option<String>, Vec<PathBuf>),
    emit: &dyn Fn(AdapterEventKind),
) {
    if guard.tool_events_emitted >= MAX_TOOL_ACTIVITIES {
        return;
    }
    let (name, title, detail, locs) = fields;
    let tool_name = bounded_tool_name(name.as_deref(), title.as_deref());
    let summary = Some(build_tool_activity_summary(
        title.as_deref(),
        detail.as_deref(),
        &locs,
        &tool_name,
    ));
    guard.tool_events_emitted += 1;
    emit(AdapterEventKind::ToolActivity(ToolActivityRecord {
        tool_name,
        status,
        summary,
    }));
}

fn terminal_tool_status(status: ToolCallStatus) -> Option<ToolActivityStatus> {
    match status {
        ToolCallStatus::Completed => Some(ToolActivityStatus::Finished),
        ToolCallStatus::Failed => Some(ToolActivityStatus::Failed),
        _ => None,
    }
}

struct OversizedPermission {
    tool_name: String,
    actual_bytes: usize,
}

fn build_permission_prompt(
    request: &RequestPermissionRequest,
    tracker: &Mutex<TurnTracker>,
) -> Result<(PermissionPrompt, String), OversizedPermission> {
    let raw_id = request.tool_call.tool_call_id.0.to_string();
    let detail = extract_input_detail(request.tool_call.fields.raw_input.as_ref());
    let locs: Option<Vec<PathBuf>> = request
        .tool_call
        .fields
        .locations
        .clone()
        .map(|items| items.into_iter().map(|loc| loc.path).collect());

    let mut guard = tracker.lock().unwrap_or_else(|e| e.into_inner());
    let req_id = if raw_id.trim().is_empty() {
        guard.next_fallback_permission_id()
    } else {
        truncate_utf8(&raw_id, MAX_PERMISSION_ID_LEN)
    };
    let entry = guard.tool_meta.entry(req_id.clone()).or_default();
    entry.merge(
        request.tool_call.fields.name.clone(),
        request.tool_call.fields.title.clone(),
        detail,
        locs,
    );

    let tool_name = bounded_tool_name(entry.name.as_deref(), entry.title.as_deref());
    let summary = build_permission_summary(
        entry.title.as_deref(),
        entry.detail.as_deref(),
        &entry.locations,
        &tool_name,
    )
    .map_err(|actual_bytes| OversizedPermission {
        tool_name: tool_name.clone(),
        actual_bytes,
    })?;

    let prompt = PermissionPrompt {
        request_id: req_id.clone(),
        tool_name,
        summary,
    };
    Ok((prompt, req_id))
}

fn map_permission_response(
    request: &RequestPermissionRequest,
    resolution: PermissionResolution,
) -> RequestPermissionResponse {
    match resolution {
        PermissionResolution::Cancel => {
            RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled)
        }
        PermissionResolution::Decide(PermissionDecision::Approve) => {
            // Security invariant: Approve selects ONLY AllowOnce, never AllowAlways.
            let allow_once_id = request
                .options
                .iter()
                .find(|opt| opt.kind == PermissionOptionKind::AllowOnce)
                .map(|opt| opt.option_id.clone());

            match allow_once_id {
                Some(id) => RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                    SelectedPermissionOutcome::new(id),
                )),
                None => RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled),
            }
        }
        PermissionResolution::Decide(PermissionDecision::Deny) => {
            let reject_id = [
                PermissionOptionKind::RejectOnce,
                PermissionOptionKind::RejectAlways,
            ]
            .iter()
            .find_map(|kind| {
                request
                    .options
                    .iter()
                    .find(|opt| opt.kind == *kind)
                    .map(|opt| opt.option_id.clone())
            });

            match reject_id {
                Some(id) => RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                    SelectedPermissionOutcome::new(id),
                )),
                None => RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled),
            }
        }
    }
}

fn flush_buffered_notifications(
    gate: &SharedTurnGate,
    tracker: &Mutex<TurnTracker>,
    emit: &dyn Fn(AdapterEventKind),
) {
    let mut gate_guard = gate.lock().unwrap_or_else(|e| e.into_inner());
    for update in gate_guard.buffered_notifications.drain(..) {
        apply_notification(update, tracker, emit);
    }
}

fn resolve_pending(
    gate: &SharedTurnGate,
    tracker: &Mutex<TurnTracker>,
    request_id: &str,
    decision: PermissionDecision,
    emit: &dyn Fn(AdapterEventKind),
) {
    let mut gate_guard = gate.lock().unwrap_or_else(|e| e.into_inner());
    let matched = gate_guard
        .active_permission
        .as_ref()
        .is_some_and(|p| p.prompt.request_id == request_id);
    if !matched {
        return;
    }

    if let Some(active) = gate_guard.active_permission.take() {
        let _ = active.tx.send(PermissionResolution::Decide(decision));
    }
    for update in gate_guard.buffered_notifications.drain(..) {
        apply_notification(update, tracker, emit);
    }
    if let Some(next) = gate_guard.permission_queue.pop_front() {
        let prompt = next.prompt.clone();
        gate_guard.active_permission = Some(next);
        emit(AdapterEventKind::PermissionRequested(prompt));
    }
}

fn cancel_all_pending(gate: &SharedTurnGate) {
    let mut to_cancel = Vec::new();
    {
        let mut gate_guard = gate.lock().unwrap_or_else(|e| e.into_inner());
        gate_guard.buffered_notifications.clear();
        if let Some(active) = gate_guard.active_permission.take() {
            to_cancel.push(active.tx);
        }
        for queued in gate_guard.permission_queue.drain(..) {
            to_cancel.push(queued.tx);
        }
    }
    for tx in to_cancel {
        let _ = tx.send(PermissionResolution::Cancel);
    }
}
