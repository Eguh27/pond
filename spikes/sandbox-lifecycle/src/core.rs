//! Engine-independent sandbox lifecycle contracts owned by Pond.
//!
//! Zero Docker, Goose, ACP, or GPUI specifics belong in this module.

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Opaque identifier for a managed sandbox instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SandboxId(pub String);

/// Explicit workspace bind-mount configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceConfig {
    pub host_path: PathBuf,
    pub mount_point: String,
    pub read_only: bool,
}

impl WorkspaceConfig {
    pub fn validate(&self) -> Result<(), SandboxError> {
        if self.host_path.as_os_str().is_empty() {
            return Err(SandboxError::InvalidConfig(
                "workspace host_path cannot be empty".to_string(),
            ));
        }
        if !self.host_path.is_absolute() {
            return Err(SandboxError::InvalidConfig(
                "workspace host_path must be absolute".to_string(),
            ));
        }
        let is_root = self
            .host_path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Prefix(_)));
        if is_root {
            return Err(SandboxError::InvalidConfig(
                "refusing to mount filesystem root into sandbox".to_string(),
            ));
        }
        if is_forbidden_socket_path(&self.host_path) {
            return Err(SandboxError::InvalidConfig(
                "refusing to mount container runtime socket into sandbox".to_string(),
            ));
        }
        if self.mount_point.is_empty() || !self.mount_point.starts_with('/') {
            return Err(SandboxError::InvalidConfig(
                "workspace mount_point must be an absolute path".to_string(),
            ));
        }
        if self.mount_point == "/" {
            return Err(SandboxError::InvalidConfig(
                "workspace mount_point cannot be '/'".to_string(),
            ));
        }
        Ok(())
    }
}

fn is_forbidden_socket_path(path: &Path) -> bool {
    let text = path.to_string_lossy().to_lowercase();
    text.ends_with("docker.sock") || text.ends_with("podman.sock")
}

/// Optional CPU, memory, and process-count ceilings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResourceLimits {
    pub cpus: Option<String>,
    pub memory_mb: Option<u64>,
    pub pids_limit: Option<u32>,
}

/// Network access policy for the sandbox.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NetworkPolicy {
    #[default]
    Disabled,
    Enabled,
}

/// Backend-independent specification for provisioning a disposable sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSpec {
    pub image: String,
    pub workspace: WorkspaceConfig,
    pub limits: ResourceLimits,
    pub network: NetworkPolicy,
    pub read_only_rootfs: bool,
    pub user: Option<String>,
}

impl SandboxSpec {
    pub fn validate(&self) -> Result<(), SandboxError> {
        if self.image.trim().is_empty() {
            return Err(SandboxError::InvalidConfig(
                "sandbox image cannot be empty".to_string(),
            ));
        }
        self.workspace.validate()
    }
}

/// Command invocation inside an active sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecRequest {
    pub command: Vec<String>,
    pub timeout: Option<Duration>,
}

/// Outcome of a sandbox command execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
}

/// Availability and security posture reported by a sandbox backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeStatus {
    pub available: bool,
    pub version: Option<String>,
    pub rootless: Option<bool>,
    pub cgroup_version: Option<String>,
    pub detail: String,
}

/// Classified errors surfaced across the sandbox boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    RuntimeUnavailable(String),
    DaemonUnreachable(String),
    InvalidConfig(String),
    ProvisionFailed(String),
    ExecutionFailed(String),
    TimedOut { duration: Duration },
    CleanupFailed(String),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SandboxError::RuntimeUnavailable(msg) => {
                write!(f, "sandbox runtime unavailable: {msg}")
            }
            SandboxError::DaemonUnreachable(msg) => write!(f, "sandbox daemon unreachable: {msg}"),
            SandboxError::InvalidConfig(msg) => write!(f, "invalid sandbox config: {msg}"),
            SandboxError::ProvisionFailed(msg) => write!(f, "sandbox provisioning failed: {msg}"),
            SandboxError::ExecutionFailed(msg) => write!(f, "sandbox execution failed: {msg}"),
            SandboxError::TimedOut { duration } => {
                write!(f, "sandbox command timed out after {duration:?}")
            }
            SandboxError::CleanupFailed(msg) => write!(f, "sandbox cleanup failed: {msg}"),
        }
    }
}

impl std::error::Error for SandboxError {}

/// Replaceable sandbox backend contract.
pub trait SandboxBackend {
    fn probe(&self) -> Result<RuntimeStatus, SandboxError>;
    fn create(&self, spec: &SandboxSpec) -> Result<SandboxId, SandboxError>;
    fn exec(&self, id: &SandboxId, request: &ExecRequest) -> Result<ExecResult, SandboxError>;
    fn stop(&self, id: &SandboxId) -> Result<(), SandboxError>;
    fn remove(&self, id: &SandboxId) -> Result<(), SandboxError>;
    fn list_managed(&self) -> Result<Vec<SandboxId>, SandboxError>;
}

/// RAII guard guaranteeing best-effort removal even on early return or panic.
pub struct ManagedSandbox<'a, B: SandboxBackend> {
    backend: &'a B,
    id: SandboxId,
    removed: bool,
}

impl<'a, B: SandboxBackend> ManagedSandbox<'a, B> {
    pub fn create(backend: &'a B, spec: &SandboxSpec) -> Result<Self, SandboxError> {
        let id = backend.create(spec)?;
        Ok(Self {
            backend,
            id,
            removed: false,
        })
    }

    pub fn id(&self) -> &SandboxId {
        &self.id
    }

    pub fn exec(&self, request: &ExecRequest) -> Result<ExecResult, SandboxError> {
        self.backend.exec(&self.id, request)
    }

    pub fn stop(&self) -> Result<(), SandboxError> {
        self.backend.stop(&self.id)
    }

    pub fn destroy(mut self) -> Result<(), SandboxError> {
        self.removed = true;
        self.backend.remove(&self.id)
    }
}

impl<B: SandboxBackend> Drop for ManagedSandbox<'_, B> {
    fn drop(&mut self) {
        if !self.removed {
            let _ = self.backend.remove(&self.id);
        }
    }
}
