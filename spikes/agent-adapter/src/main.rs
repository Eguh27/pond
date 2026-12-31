use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use pond_agent_adapter_spike::acp::run_acp_session;
use pond_agent_adapter_spike::core::{EngineEvent, PermissionDecision, RunOptions, SubprocessSpec};
use pond_agent_adapter_spike::fake_agent::run_fake_acp_server;
use pond_agent_adapter_spike::goose::GooseConfig;

fn usage() -> &'static str {
    "Usage:\n\
     \x20 pond-agent-adapter-spike goose [--cwd <dir>] [--binary <path>] [--probe-only | --prompt <text>]\n\
     \x20 pond-agent-adapter-spike acp --cmd <program> [--arg <arg>...] [--cwd <dir>] [--probe-only | --prompt <text>]\n\
     \x20 pond-agent-adapter-spike fake-acp-server\n"
}

fn event_sink() -> Arc<dyn Fn(EngineEvent) + Send + Sync> {
    Arc::new(|event| match event {
        EngineEvent::TextChunk(text) => print!("{text}"),
        EngineEvent::ThoughtChunk(thought) => eprintln!("[thought] {thought}"),
        EngineEvent::ToolActivity { id, title, status } => {
            eprintln!("[tool] {id} ({title}) -> {status:?}");
        }
        EngineEvent::PermissionRequested { id, title } => {
            eprintln!("[permission-event] {id}: {title}");
        }
        EngineEvent::Completed { stop_reason } => {
            println!("\n[completed] stop_reason={stop_reason}");
        }
        EngineEvent::Failed(msg) => eprintln!("[failed] {msg}"),
    })
}

struct ParsedArgs {
    cwd: PathBuf,
    prompt: Option<String>,
    probe_only: bool,
    binary: Option<PathBuf>,
    cmd: Option<String>,
    cmd_args: Vec<String>,
}

fn parse_run_flags(args: &[String]) -> Result<ParsedArgs, String> {
    let mut cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut prompt = None;
    let mut probe_only = false;
    let mut binary = None;
    let mut cmd = None;
    let mut cmd_args = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cwd" => {
                i += 1;
                cwd = PathBuf::from(args.get(i).ok_or("--cwd requires a value")?);
            }
            "--prompt" => {
                i += 1;
                prompt = Some(args.get(i).ok_or("--prompt requires a value")?.clone());
            }
            "--probe-only" => probe_only = true,
            "--binary" => {
                i += 1;
                binary = Some(PathBuf::from(
                    args.get(i).ok_or("--binary requires a value")?,
                ));
            }
            "--cmd" => {
                i += 1;
                cmd = Some(args.get(i).ok_or("--cmd requires a value")?.clone());
            }
            "--arg" => {
                i += 1;
                cmd_args.push(args.get(i).ok_or("--arg requires a value")?.clone());
            }
            other => return Err(format!("unknown flag: {other}")),
        }
        i += 1;
    }

    Ok(ParsedArgs {
        cwd,
        prompt,
        probe_only,
        binary,
        cmd,
        cmd_args,
    })
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(mode) = args.first().map(String::as_str) else {
        eprint!("{}", usage());
        return ExitCode::from(2);
    };

    if mode == "fake-acp-server" {
        return match run_fake_acp_server().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("[fake-acp-server] error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    let parsed = match parse_run_flags(&args[1..]) {
        Ok(parsed) => parsed,
        Err(msg) => {
            eprintln!("error: {msg}\n{}", usage());
            return ExitCode::from(2);
        }
    };

    let spec = match mode {
        "goose" => {
            let mut cfg = GooseConfig::default();
            if let Some(path) = parsed.binary {
                cfg = cfg.with_binary(path);
            }
            cfg.to_subprocess_spec()
        }
        "acp" => {
            let Some(program) = parsed.cmd else {
                eprintln!("error: --cmd is required for acp mode\n{}", usage());
                return ExitCode::from(2);
            };
            SubprocessSpec {
                program: PathBuf::from(program),
                args: parsed.cmd_args,
                env: Vec::new(),
            }
        }
        _ => {
            eprint!("{}", usage());
            return ExitCode::from(2);
        }
    };

    let options = RunOptions {
        cwd: parsed.cwd,
        prompt: parsed.prompt,
        cancel_after_first_chunk: false,
        on_event: event_sink(),
        on_permission: Arc::new(|req| {
            eprintln!("[permission] auto-denying '{}' ({})", req.title, req.id);
            PermissionDecision::Deny
        }),
    };

    match run_acp_session(&spec, options, !parsed.probe_only).await {
        Ok(report) => {
            println!("engine.name={}", report.engine.name);
            if let Some(title) = report.engine.title {
                println!("engine.title={title}");
            }
            if let Some(version) = report.engine.version {
                println!("engine.version={version}");
            }
            println!("engine.protocol_version={}", report.engine.protocol_version);
            println!(
                "engine.supports_load_session={}",
                report.engine.supports_load_session
            );
            if let Some(sid) = report.session_id {
                println!("session.id={}", sid.0);
            }
            if let Some(err) = report.session_error {
                println!("session.error={err}");
            }
            if let Some(outcome) = report.turn_outcome {
                println!("turn.stop_reason={}", outcome.stop_reason);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("[adapter-error] {err}");
            ExitCode::FAILURE
        }
    }
}
