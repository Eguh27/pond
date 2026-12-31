//! Docker CLI subprocess implementation of `SandboxBackend`.
//!
//! Uses only `std::process::Command` so Pond avoids heavy HTTP/TLS/async Docker
//! SDK crates during early validation.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::core::{
    ExecRequest, ExecResult, NetworkPolicy, RuntimeStatus, SandboxBackend, SandboxError, SandboxId,
    SandboxSpec,
};

pub const MANAGED_LABEL: &str = "pond.managed=true";
pub const SANDBOX_ID_LABEL_KEY: &str = "pond.sandbox_id";

/// Docker CLI configuration (no secrets).
#[derive(Debug, Clone)]
pub struct DockerCliBackend {
    pub binary: PathBuf,
    pub docker_host: Option<String>,
}

impl Default for DockerCliBackend {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("docker"),
            docker_host: None,
        }
    }
}

impl DockerCliBackend {
    pub fn with_binary(mut self, binary: PathBuf) -> Self {
        self.binary = binary;
        self
    }

    pub fn with_docker_host(mut self, host: String) -> Self {
        self.docker_host = Some(host);
        self
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        if let Some(host) = &self.docker_host {
            cmd.env("DOCKER_HOST", host);
        }
        cmd
    }

    fn run_output(&self, args: &[&str]) -> Result<Output, SandboxError> {
        self.command().args(args).output().map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                SandboxError::RuntimeUnavailable(format!(
                    "binary '{}' not found: {err}",
                    self.binary.display()
                ))
            } else {
                SandboxError::ExecutionFailed(format!(
                    "failed to spawn '{}': {err}",
                    self.binary.display()
                ))
            }
        })
    }

    /// Pure argument builder (unit-tested without touching Docker).
    pub fn build_create_args(&self, sandbox_label_id: &str, spec: &SandboxSpec) -> Vec<String> {
        let mut args = vec![
            "run".to_string(),
            "-d".to_string(),
            "--label".to_string(),
            MANAGED_LABEL.to_string(),
            "--label".to_string(),
            format!("{SANDBOX_ID_LABEL_KEY}={sandbox_label_id}"),
            "--cap-drop".to_string(),
            "ALL".to_string(),
            "--security-opt".to_string(),
            "no-new-privileges:true".to_string(),
        ];

        if spec.read_only_rootfs {
            args.push("--read-only".to_string());
            args.push("--tmpfs".to_string());
            args.push("/tmp:rw,noexec,nosuid,size=64m".to_string());
        }

        if matches!(spec.network, NetworkPolicy::Disabled) {
            args.push("--network".to_string());
            args.push("none".to_string());
        }

        if let Some(user) = &spec.user {
            args.push("--user".to_string());
            args.push(user.clone());
        }

        if let Some(cpus) = &spec.limits.cpus {
            args.push("--cpus".to_string());
            args.push(cpus.clone());
        }

        if let Some(memory_mb) = spec.limits.memory_mb {
            let mem = format!("{memory_mb}m");
            args.push("--memory".to_string());
            args.push(mem.clone());
            // Match memory-swap to memory so containers cannot silently spill to swap.
            args.push("--memory-swap".to_string());
            args.push(mem);
        }

        if let Some(pids_limit) = spec.limits.pids_limit {
            args.push("--pids-limit".to_string());
            args.push(pids_limit.to_string());
        }

        let mount_mode = if spec.workspace.read_only { "ro" } else { "rw" };
        args.push("-v".to_string());
        args.push(format!(
            "{}:{}:{mount_mode}",
            spec.workspace.host_path.display(),
            spec.workspace.mount_point
        ));
        args.push("-w".to_string());
        args.push(spec.workspace.mount_point.clone());

        args.push(spec.image.clone());
        args.push("sleep".to_string());
        args.push("infinity".to_string());
        args
    }

    pub fn image_exists(&self, image: &str) -> bool {
        self.run_output(&["image", "inspect", image])
            .map(|out| out.status.success())
            .unwrap_or(false)
    }
}

fn generate_label_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("pond-{}-{nanos}", std::process::id())
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).trim().to_string()
}

impl SandboxBackend for DockerCliBackend {
    fn probe(&self) -> Result<RuntimeStatus, SandboxError> {
        let ver = self.run_output(&["--version"])?;
        if !ver.status.success() {
            return Err(SandboxError::RuntimeUnavailable(stderr_text(&ver)));
        }
        let version = String::from_utf8_lossy(&ver.stdout).trim().to_string();

        let info = self.run_output(&[
            "info",
            "--format",
            "ServerVersion={{.ServerVersion}}|CgroupVersion={{.CgroupVersion}}|SecurityOptions={{.SecurityOptions}}",
        ])?;
        if !info.status.success() {
            return Err(SandboxError::DaemonUnreachable(stderr_text(&info)));
        }

        let detail = String::from_utf8_lossy(&info.stdout).trim().to_string();
        let rootless = detail.to_lowercase().contains("rootless");
        let cgroup_version = detail
            .split('|')
            .find_map(|part| part.strip_prefix("CgroupVersion="))
            .map(ToOwned::to_owned);

        Ok(RuntimeStatus {
            available: true,
            version: Some(version),
            rootless: Some(rootless),
            cgroup_version,
            detail,
        })
    }

    fn create(&self, spec: &SandboxSpec) -> Result<SandboxId, SandboxError> {
        spec.validate()?;
        let label_id = generate_label_id();
        let args = self.build_create_args(&label_id, spec);

        let output = self
            .command()
            .args(&args)
            .output()
            .map_err(|err| SandboxError::ProvisionFailed(err.to_string()))?;

        if !output.status.success() {
            return Err(SandboxError::ProvisionFailed(stderr_text(&output)));
        }

        let cid = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if cid.is_empty() {
            return Err(SandboxError::ProvisionFailed(
                "docker run succeeded but returned empty container ID".to_string(),
            ));
        }
        Ok(SandboxId(cid))
    }

    fn exec(&self, id: &SandboxId, request: &ExecRequest) -> Result<ExecResult, SandboxError> {
        if request.command.is_empty() {
            return Err(SandboxError::InvalidConfig(
                "exec command cannot be empty".to_string(),
            ));
        }

        let start = Instant::now();
        let mut child = self
            .command()
            .arg("exec")
            .arg(&id.0)
            .args(&request.command)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| SandboxError::ExecutionFailed(err.to_string()))?;

        let mut stdout_pipe = child
            .stdout
            .take()
            .ok_or_else(|| SandboxError::ExecutionFailed("missing stdout pipe".to_string()))?;
        let mut stderr_pipe = child
            .stderr
            .take()
            .ok_or_else(|| SandboxError::ExecutionFailed("missing stderr pipe".to_string()))?;

        let stdout_handle = thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout_pipe.read_to_end(&mut buf);
            buf
        });
        let stderr_handle = thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr_pipe.read_to_end(&mut buf);
            buf
        });

        let status = loop {
            match child.try_wait() {
                Ok(Some(done)) => break done,
                Ok(None) => {
                    if let Some(limit) = request.timeout
                        && start.elapsed() >= limit
                    {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = self.stop(id);
                        return Err(SandboxError::TimedOut { duration: limit });
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(SandboxError::ExecutionFailed(err.to_string()));
                }
            }
        };

        let stdout_bytes = stdout_handle.join().unwrap_or_default();
        let stderr_bytes = stderr_handle.join().unwrap_or_default();
        let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
        let stderr = String::from_utf8_lossy(&stderr_bytes).to_string();
        let exit_code = status.code().unwrap_or(-1);

        // Docker CLI 29.x exits 1 (not always 125) when the target container is stopped or missing.
        let lower_err = stderr.to_lowercase();
        if exit_code != 0
            && lower_err.contains("error response from daemon:")
            && (lower_err.contains("is not running") || lower_err.contains("no such container"))
        {
            return Err(SandboxError::ExecutionFailed(stderr.trim().to_string()));
        }

        Ok(ExecResult {
            exit_code,
            stdout,
            stderr,
            duration: start.elapsed(),
        })
    }

    fn stop(&self, id: &SandboxId) -> Result<(), SandboxError> {
        let out = self.run_output(&["stop", "-t", "2", &id.0])?;
        if !out.status.success() {
            return Err(SandboxError::CleanupFailed(stderr_text(&out)));
        }
        Ok(())
    }

    fn remove(&self, id: &SandboxId) -> Result<(), SandboxError> {
        let out = self.run_output(&["rm", "-f", &id.0])?;
        if !out.status.success() {
            return Err(SandboxError::CleanupFailed(stderr_text(&out)));
        }
        Ok(())
    }

    fn list_managed(&self) -> Result<Vec<SandboxId>, SandboxError> {
        let filter = format!("label={MANAGED_LABEL}");
        let out = self.run_output(&["ps", "-a", "--filter", &filter, "--format", "{{.ID}}"])?;
        if !out.status.success() {
            return Err(SandboxError::ExecutionFailed(stderr_text(&out)));
        }
        let ids = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| SandboxId(line.to_string()))
            .collect();
        Ok(ids)
    }
}
