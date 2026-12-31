use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pond_sandbox_lifecycle_spike::core::{
    ExecRequest, ManagedSandbox, NetworkPolicy, ResourceLimits, SandboxBackend, SandboxError,
    SandboxSpec, WorkspaceConfig,
};
use pond_sandbox_lifecycle_spike::docker::DockerCliBackend;

fn test_image() -> String {
    std::env::var("POND_SPIKE_IMAGE").unwrap_or_else(|_| "python:3.12-slim".to_string())
}

fn temp_workspace(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "pond-spike-d-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp workspace");
    dir
}

fn sample_spec(host_path: PathBuf, image: String) -> SandboxSpec {
    SandboxSpec {
        image,
        workspace: WorkspaceConfig {
            host_path,
            mount_point: "/workspace".to_string(),
            read_only: false,
        },
        limits: ResourceLimits {
            cpus: Some("1.0".to_string()),
            memory_mb: Some(256),
            pids_limit: Some(64),
        },
        network: NetworkPolicy::Disabled,
        read_only_rootfs: true,
        user: Some("1000:1000".to_string()),
    }
}

fn live_backend_if_ready() -> Option<(DockerCliBackend, String)> {
    let backend = DockerCliBackend::default();
    let image = test_image();
    if backend.probe().is_ok() && backend.image_exists(&image) {
        Some((backend, image))
    } else {
        eprintln!("[skip] live Docker daemon or image '{image}' unavailable");
        None
    }
}

#[test]
fn workspace_validation_rejects_unsafe_mounts() {
    let bad_relative = WorkspaceConfig {
        host_path: PathBuf::from("relative/path"),
        mount_point: "/workspace".to_string(),
        read_only: false,
    };
    assert!(matches!(
        bad_relative.validate(),
        Err(SandboxError::InvalidConfig(_))
    ));

    let bad_root = WorkspaceConfig {
        host_path: PathBuf::from("/"),
        mount_point: "/workspace".to_string(),
        read_only: false,
    };
    assert!(matches!(
        bad_root.validate(),
        Err(SandboxError::InvalidConfig(_))
    ));

    let bad_sock = WorkspaceConfig {
        host_path: PathBuf::from("/var/run/docker.sock"),
        mount_point: "/docker.sock".to_string(),
        read_only: false,
    };
    assert!(matches!(
        bad_sock.validate(),
        Err(SandboxError::InvalidConfig(_))
    ));
}

#[test]
fn docker_create_args_include_hardening_and_never_privileged() {
    let backend = DockerCliBackend::default();
    let spec = sample_spec(PathBuf::from("/tmp/example-ws"), "python:3.12-slim".into());
    let args = backend.build_create_args("test-id", &spec);

    assert!(!args.contains(&"--privileged".to_string()));
    assert!(args.windows(2).any(|w| w == ["--cap-drop", "ALL"]));
    assert!(
        args.windows(2)
            .any(|w| w == ["--security-opt", "no-new-privileges:true"])
    );
    assert!(args.contains(&"--read-only".to_string()));
    assert!(args.windows(2).any(|w| w == ["--network", "none"]));
    assert!(args.windows(2).any(|w| w == ["--cpus", "1.0"]));
    assert!(args.windows(2).any(|w| w == ["--memory", "256m"]));
    assert!(args.windows(2).any(|w| w == ["--memory-swap", "256m"]));
    assert!(args.windows(2).any(|w| w == ["--pids-limit", "64"]));
    assert!(args.windows(2).any(|w| w == ["--user", "1000:1000"]));
    assert!(
        args.windows(2)
            .any(|w| w == ["--label", "pond.managed=true"])
    );
}

#[test]
fn missing_docker_binary_returns_runtime_unavailable() {
    let backend =
        DockerCliBackend::default().with_binary(PathBuf::from("/nonexistent/pond-missing-docker"));
    assert!(matches!(
        backend.probe(),
        Err(SandboxError::RuntimeUnavailable(_))
    ));
}

#[test]
fn unreachable_docker_daemon_returns_daemon_unreachable() {
    let backend = DockerCliBackend::default();
    if matches!(backend.probe(), Err(SandboxError::RuntimeUnavailable(_))) {
        eprintln!("[skip] docker binary missing");
        return;
    }
    let bad = DockerCliBackend::default()
        .with_docker_host("unix:///nonexistent/pond-spike-docker.sock".to_string());
    assert!(matches!(
        bad.probe(),
        Err(SandboxError::DaemonUnreachable(_))
    ));
}

#[test]
fn live_lifecycle_persistence_and_cleanup() {
    let Some((backend, image)) = live_backend_if_ready() else {
        return;
    };
    let ws = temp_workspace("lifecycle");
    let spec = sample_spec(ws.clone(), image);
    let sandbox = ManagedSandbox::create(&backend, &spec).expect("create sandbox");
    let cid = sandbox.id().clone();

    let res = sandbox
        .exec(&ExecRequest {
            command: vec![
                "sh".into(),
                "-c".into(),
                "echo hello-out; echo hello-err >&2; printf 'saved-data' > /workspace/out.txt"
                    .into(),
            ],
            timeout: Some(Duration::from_secs(10)),
        })
        .expect("exec command");

    assert_eq!(res.exit_code, 0);
    assert_eq!(res.stdout.trim(), "hello-out");
    assert_eq!(res.stderr.trim(), "hello-err");

    sandbox.stop().expect("stop sandbox");
    sandbox.destroy().expect("remove sandbox");

    let persisted = fs::read_to_string(ws.join("out.txt")).expect("read persisted file");
    assert_eq!(persisted, "saved-data");

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = fs::metadata(ws.join("out.txt")).expect("file metadata");
        assert_eq!(
            meta.uid(),
            1000,
            "file should be owned by non-root uid 1000"
        );
        assert_eq!(
            meta.gid(),
            1000,
            "file should be owned by non-root gid 1000"
        );
    }

    let managed = backend.list_managed().expect("list managed");
    assert!(
        !managed.iter().any(|m| cid.0.starts_with(&m.0)),
        "container should be removed"
    );
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn live_nonzero_exit_code_is_captured() {
    let Some((backend, image)) = live_backend_if_ready() else {
        return;
    };
    let ws = temp_workspace("nonzero");
    let spec = sample_spec(ws.clone(), image);
    let sandbox = ManagedSandbox::create(&backend, &spec).expect("create sandbox");

    let res = sandbox
        .exec(&ExecRequest {
            command: vec!["sh".into(), "-c".into(), "echo boom >&2; exit 7".into()],
            timeout: Some(Duration::from_secs(10)),
        })
        .expect("exec returns exit code");

    assert_eq!(res.exit_code, 7);
    assert_eq!(res.stderr.trim(), "boom");
    sandbox.destroy().expect("cleanup");
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn live_security_hardening_enforced() {
    let Some((backend, image)) = live_backend_if_ready() else {
        return;
    };
    let ws = temp_workspace("security");
    let spec = sample_spec(ws.clone(), image);
    let sandbox = ManagedSandbox::create(&backend, &spec).expect("create sandbox");

    let uid_res = sandbox
        .exec(&ExecRequest {
            command: vec!["id".into(), "-u".into()],
            timeout: Some(Duration::from_secs(5)),
        })
        .expect("check uid");
    assert_eq!(uid_res.stdout.trim(), "1000");

    let ro_res = sandbox
        .exec(&ExecRequest {
            command: vec!["sh".into(), "-c".into(), "touch /ro-blocked".into()],
            timeout: Some(Duration::from_secs(5)),
        })
        .expect("check read-only rootfs");
    assert_ne!(ro_res.exit_code, 0);
    assert!(
        ro_res.stderr.to_lowercase().contains("read-only"),
        "expected read-only error, got: {}",
        ro_res.stderr
    );

    let net_res = sandbox
        .exec(&ExecRequest {
            command: vec![
                "python3".into(),
                "-c".into(),
                "import socket; socket.create_connection(('1.1.1.1', 80), timeout=2)".into(),
            ],
            timeout: Some(Duration::from_secs(5)),
        })
        .expect("check network disabled");
    assert_ne!(net_res.exit_code, 0);

    sandbox.destroy().expect("cleanup");
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn live_exec_timeout_stops_command_and_cleans_up() {
    let Some((backend, image)) = live_backend_if_ready() else {
        return;
    };
    let ws = temp_workspace("timeout");
    let spec = sample_spec(ws.clone(), image);
    let sandbox = ManagedSandbox::create(&backend, &spec).expect("create sandbox");

    let err = sandbox
        .exec(&ExecRequest {
            command: vec!["sleep".into(), "30".into()],
            timeout: Some(Duration::from_millis(500)),
        })
        .unwrap_err();
    assert!(
        matches!(err, SandboxError::TimedOut { .. }),
        "expected TimedOut, got {err:?}"
    );

    sandbox.destroy().expect("cleanup");
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn live_unexpected_container_kill_is_reported() {
    let Some((backend, image)) = live_backend_if_ready() else {
        return;
    };
    let ws = temp_workspace("killed");
    let spec = sample_spec(ws.clone(), image);
    let sandbox = ManagedSandbox::create(&backend, &spec).expect("create sandbox");

    let kill_status = Command::new("docker")
        .args(["kill", &sandbox.id().0])
        .status()
        .expect("kill container externally");
    assert!(kill_status.success());

    let err = sandbox
        .exec(&ExecRequest {
            command: vec!["echo".into(), "after-kill".into()],
            timeout: Some(Duration::from_secs(5)),
        })
        .unwrap_err();
    assert!(
        matches!(err, SandboxError::ExecutionFailed(_)),
        "expected ExecutionFailed, got {err:?}"
    );

    sandbox.destroy().expect("cleanup dead container");
    let _ = fs::remove_dir_all(&ws);
}
