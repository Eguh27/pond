use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pond_sandbox_lifecycle_spike::core::{
    ExecRequest, ManagedSandbox, NetworkPolicy, ResourceLimits, SandboxBackend, SandboxSpec,
    WorkspaceConfig,
};
use pond_sandbox_lifecycle_spike::docker::DockerCliBackend;

fn usage() -> &'static str {
    "Usage:\n\
     \x20 pond-sandbox-lifecycle-spike probe [--binary <path>] [--docker-host <uri>]\n\
     \x20 pond-sandbox-lifecycle-spike smoke --image <image> [--user <uid:gid>]\n\
     \x20 pond-sandbox-lifecycle-spike list-orphans\n"
}

fn make_temp_workspace() -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pond-spike-d-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create temp workspace: {e}"))?;
    Ok(dir)
}

fn run_probe(args: &[String]) -> ExitCode {
    let mut backend = DockerCliBackend::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--binary" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --binary requires a value");
                    return ExitCode::from(2);
                };
                backend = backend.with_binary(PathBuf::from(val));
            }
            "--docker-host" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --docker-host requires a value");
                    return ExitCode::from(2);
                };
                backend = backend.with_docker_host(val.clone());
            }
            other => {
                eprintln!("error: unknown flag '{other}'\n{}", usage());
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    match backend.probe() {
        Ok(status) => {
            println!("available={}", status.available);
            if let Some(v) = status.version {
                println!("version={v}");
            }
            if let Some(r) = status.rootless {
                println!("rootless={r}");
            }
            if let Some(cg) = status.cgroup_version {
                println!("cgroup_version={cg}");
            }
            println!("detail={}", status.detail);
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("[probe-error] {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_smoke(args: &[String]) -> ExitCode {
    let mut image: Option<String> = None;
    let mut user: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--image" => {
                i += 1;
                image = args.get(i).cloned();
            }
            "--user" => {
                i += 1;
                user = args.get(i).cloned();
            }
            other => {
                eprintln!("error: unknown flag '{other}'\n{}", usage());
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let Some(image) = image else {
        eprintln!("error: --image is required\n{}", usage());
        return ExitCode::from(2);
    };

    let backend = DockerCliBackend::default();
    let workspace_dir = match make_temp_workspace() {
        Ok(dir) => dir,
        Err(msg) => {
            eprintln!("[smoke-error] {msg}");
            return ExitCode::FAILURE;
        }
    };

    let spec = SandboxSpec {
        image,
        workspace: WorkspaceConfig {
            host_path: workspace_dir.clone(),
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
        user,
    };

    let exit = (|| -> Result<(), String> {
        let sandbox = ManagedSandbox::create(&backend, &spec).map_err(|e| e.to_string())?;
        println!("created={}", sandbox.id().0);

        let res = sandbox
            .exec(&ExecRequest {
                command: vec![
                    "sh".to_string(),
                    "-c".to_string(),
                    "id -u; echo pond-stdout; echo pond-stderr >&2; printf 'persisted-ok' > /workspace/proof.txt".to_string(),
                ],
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|e| e.to_string())?;

        println!("exec.exit_code={}", res.exit_code);
        print!("exec.stdout={}", res.stdout);
        print!("exec.stderr={}", res.stderr);

        sandbox.stop().map_err(|e| e.to_string())?;
        sandbox.destroy().map_err(|e| e.to_string())?;

        let persisted = fs::read_to_string(workspace_dir.join("proof.txt"))
            .map_err(|e| format!("workspace persistence check failed: {e}"))?;
        println!("workspace.persisted={persisted}");

        let orphans = backend.list_managed().map_err(|e| e.to_string())?;
        println!("orphans={}", orphans.len());
        Ok(())
    })();

    let _ = fs::remove_dir_all(&workspace_dir);

    match exit {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("[smoke-error] {msg}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprint!("{}", usage());
        return ExitCode::from(2);
    };

    match cmd {
        "probe" => run_probe(&args[1..]),
        "smoke" => run_smoke(&args[1..]),
        "list-orphans" => {
            let backend = DockerCliBackend::default();
            match backend.list_managed() {
                Ok(ids) => {
                    for id in &ids {
                        println!("{}", id.0);
                    }
                    println!("count={}", ids.len());
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("[orphans-error] {err}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprint!("{}", usage());
            ExitCode::from(2)
        }
    }
}
