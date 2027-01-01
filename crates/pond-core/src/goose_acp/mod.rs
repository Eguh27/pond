mod limits;
mod worker;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::TryRecvError;

use crate::adapter::{
    AdapterError, AdapterEvent, AdapterEventKind, AdapterHandle, AdapterInfo, AgentAdapter,
    MAX_EVENT_BATCH,
};
use crate::config::EngineMode;
use crate::session_event::{PermissionDecision, SessionId};

use self::worker::{SpawnWorkerParams, WorkerCommand, WorkerHandle, WorkerOutput, spawn_worker};

/// Configuration for spawning a `goose acp` subprocess (contains zero secrets).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GooseAcpConfig {
    pub binary: Option<PathBuf>,
    pub args: Vec<String>,
}

impl Default for GooseAcpConfig {
    fn default() -> Self {
        Self {
            binary: None,
            args: vec!["acp".to_string()],
        }
    }
}

impl GooseAcpConfig {
    pub fn with_command(binary: PathBuf, args: Vec<String>) -> Self {
        Self {
            binary: Some(binary),
            args,
        }
    }

    pub fn resolve_binary(&self) -> PathBuf {
        if let Some(explicit) = &self.binary {
            return explicit.clone();
        }
        if let Some(home) = std::env::var_os("HOME") {
            let local_bin = PathBuf::from(home).join(".local/bin/goose");
            if local_bin.is_file() {
                return local_bin;
            }
        }
        PathBuf::from("goose")
    }
}

/// Synchronous `AgentAdapter` backed by a persistent `goose acp` subprocess worker.
///
/// ACP protocol types remain strictly private to this module.
pub struct GooseAcpAdapter {
    config: GooseAcpConfig,
    active_handle: Option<AdapterHandle>,
    next_generation: u64,
    worker: Option<WorkerHandle>,
    pending_fatal_error: Option<AdapterError>,
}

impl Default for GooseAcpAdapter {
    fn default() -> Self {
        Self::new(GooseAcpConfig::default())
    }
}

impl GooseAcpAdapter {
    pub fn new(config: GooseAcpConfig) -> Self {
        Self {
            config,
            active_handle: None,
            next_generation: 1,
            worker: None,
            pending_fatal_error: None,
        }
    }

    fn verify_handle(&self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        match &self.active_handle {
            Some(active) if active == handle => Ok(()),
            _ => Err(AdapterError::InvalidHandle),
        }
    }

    fn stop_active_worker(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            worker.stop();
        }
        self.active_handle = None;
        self.pending_fatal_error = None;
    }

    fn send_command(&mut self, cmd: WorkerCommand) -> Result<(), AdapterError> {
        let Some(worker) = self.worker.as_ref() else {
            return Err(AdapterError::InvalidHandle);
        };
        if worker.cmd_tx.send(cmd).is_err() {
            if let Some(err) = self.pending_fatal_error.take() {
                return Err(err);
            }
            return Err(self.drain_fatal_or_exited());
        }
        Ok(())
    }

    fn drain_fatal_or_exited(&mut self) -> AdapterError {
        if let Some(worker) = self.worker.as_ref() {
            while let Ok(item) = worker.event_rx.try_recv() {
                if let WorkerOutput::FatalError(err) = item {
                    return err;
                }
            }
        }
        AdapterError::ProcessExited {
            code: None,
            detail: "goose acp subprocess exited unexpectedly",
        }
    }
}

impl Drop for GooseAcpAdapter {
    fn drop(&mut self) {
        self.stop_active_worker();
    }
}

impl AgentAdapter for GooseAcpAdapter {
    fn engine_mode(&self) -> EngineMode {
        EngineMode::Goose
    }

    fn info(&self) -> AdapterInfo {
        AdapterInfo {
            display_name: "Goose (ACP)",
            is_simulated: false,
        }
    }

    fn start_session(
        &mut self,
        session_id: SessionId,
        workspace_dir: Option<PathBuf>,
    ) -> Result<AdapterHandle, AdapterError> {
        if self.active_handle.is_some() {
            return Err(AdapterError::InvalidState {
                detail: "goose acp adapter already has an active session",
            });
        }

        let program = self.config.resolve_binary();
        if !binary_exists(&program) {
            return Err(AdapterError::NotFound {
                detail: "goose executable not found",
            });
        }

        let cwd = workspace_dir
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        let generation = self.next_generation;
        self.next_generation = generation
            .checked_add(1)
            .ok_or(AdapterError::InvalidState {
                detail: "goose acp handle generation overflowed",
            })?;

        let worker = spawn_worker(SpawnWorkerParams {
            program,
            args: self.config.args.clone(),
            session_id: session_id.clone(),
            generation,
            cwd,
        })?;

        let handle = AdapterHandle::new(session_id, generation);
        self.active_handle = Some(handle.clone());
        self.worker = Some(worker);
        self.pending_fatal_error = None;
        Ok(handle)
    }

    fn submit_prompt(
        &mut self,
        handle: &AdapterHandle,
        prompt: String,
    ) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        self.send_command(WorkerCommand::SubmitPrompt { text: prompt })
    }

    fn resolve_permission(
        &mut self,
        handle: &AdapterHandle,
        request_id: String,
        decision: PermissionDecision,
    ) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        if let Some(worker) = self.worker.as_ref() {
            worker
                .shared
                .awaiting_permission
                .store(false, Ordering::SeqCst);
        }
        self.send_command(WorkerCommand::ResolvePermission {
            request_id,
            decision,
        })
    }

    fn request_cancel(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        if let Some(worker) = self.worker.as_ref() {
            worker.shared.cancelling.store(true, Ordering::SeqCst);
            worker
                .shared
                .awaiting_permission
                .store(false, Ordering::SeqCst);
            // Drop stale buffered turn events so Session::apply stays valid while Cancelling.
            while let Ok(item) = worker.event_rx.try_recv() {
                if let WorkerOutput::FatalError(err) = item {
                    self.pending_fatal_error = Some(err);
                    break;
                }
            }
        }
        self.send_command(WorkerCommand::Cancel)
    }

    fn poll_events(
        &mut self,
        handle: &AdapterHandle,
        max_events: usize,
    ) -> Result<Vec<AdapterEvent>, AdapterError> {
        self.verify_handle(handle)?;
        if max_events == 0 || max_events > MAX_EVENT_BATCH {
            return Err(AdapterError::EventBatchLimitExceeded {
                limit: MAX_EVENT_BATCH,
            });
        }

        if let Some(err) = self.pending_fatal_error.take() {
            return Err(err);
        }

        let Some(worker) = self.worker.as_ref() else {
            return Err(AdapterError::InvalidHandle);
        };

        let mut events = Vec::new();
        while events.len() < max_events {
            match worker.event_rx.try_recv() {
                Ok(WorkerOutput::Event(event)) => {
                    let is_cancelled = matches!(event.kind, AdapterEventKind::Cancelled);
                    if worker.shared.cancelling.load(Ordering::SeqCst) && !is_cancelled {
                        continue;
                    }
                    if is_cancelled {
                        worker.shared.cancelling.store(false, Ordering::SeqCst);
                    }
                    events.push(event);
                }
                Ok(WorkerOutput::FatalError(err)) => {
                    if events.is_empty() {
                        return Err(err);
                    }
                    self.pending_fatal_error = Some(err);
                    return Ok(events);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let err = AdapterError::ProcessExited {
                        code: None,
                        detail: "goose acp subprocess exited unexpectedly",
                    };
                    if events.is_empty() {
                        return Err(err);
                    }
                    self.pending_fatal_error = Some(err);
                    return Ok(events);
                }
            }
        }

        Ok(events)
    }

    fn shutdown_session(&mut self, handle: &AdapterHandle) -> Result<(), AdapterError> {
        self.verify_handle(handle)?;
        self.stop_active_worker();
        Ok(())
    }
}

fn binary_exists(program: &Path) -> bool {
    if program.is_absolute() || program.components().count() > 1 {
        return program.is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(program).is_file())
}
