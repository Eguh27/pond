use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use pond_lua_boundary_spike::lua_host::{
    SandboxLimits, load_config_file, load_config_str, run_extension_command,
};
use pond_lua_boundary_spike::state::AppState;

const SAMPLE_CONFIG: &str = r##"
return {
  title = "Pond Workspace",
  initial_view = "overview",
  theme = {
    background = "#18181b",
    surface = "#202024",
    accent = "#7aa2f7",
  },
  layout = {
    sidebar_width = 240,
    show_status_bar = true,
  },
  commands = {
    { name = "open_settings", key = "ctrl-," },
    { name = "bump_counter", key = "ctrl-=" },
  },
}
"##;

const SAMPLE_EXTENSION: &str = r#"
function on_command(name)
  if name == "status" then
    return {
      kind = "notify",
      message = "ws=" .. pond.workspace() .. " view=" .. pond.active_view() .. " count=" .. tostring(pond.counter())
    }
  end
  return { kind = "noop" }
end
"#;

fn read_proc_memory() -> Option<String> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let mut parts = Vec::new();
    for line in status.lines() {
        if line.starts_with("VmRSS:") || line.starts_with("VmHWM:") {
            parts.push(line.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

fn run_benchmark() -> ExitCode {
    let limits = SandboxLimits::default();
    if let Some(mem) = read_proc_memory() {
        println!("mem.before={mem}");
    }

    let t0 = Instant::now();
    let cfg = match load_config_str(SAMPLE_CONFIG, limits) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("cold load error: {err}");
            return ExitCode::FAILURE;
        }
    };
    let cold_us = t0.elapsed().as_micros();

    let mut state = AppState::default();
    state.apply_config(cfg);

    let t1 = Instant::now();
    let cfg_warm = match load_config_str(SAMPLE_CONFIG, limits) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("warm load error: {err}");
            return ExitCode::FAILURE;
        }
    };
    let warm_us = t1.elapsed().as_micros();
    state.apply_config(cfg_warm);

    let iterations = 100u32;
    let t2 = Instant::now();
    for _ in 0..iterations {
        match load_config_str(SAMPLE_CONFIG, limits) {
            Ok(c) => state.apply_config(c),
            Err(err) => {
                eprintln!("reload loop error: {err}");
                return ExitCode::FAILURE;
            }
        }
    }
    let loop_total = t2.elapsed();

    let t3 = Instant::now();
    let action = match run_extension_command(SAMPLE_EXTENSION, "status", &state, limits) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("extension error: {err}");
            return ExitCode::FAILURE;
        }
    };
    let ext_us = t3.elapsed().as_micros();
    state.apply_action(action);

    println!("cold_load_us={cold_us}");
    println!("warm_reload_us={warm_us}");
    println!(
        "reloads_100_total_ms={:.3}",
        loop_total.as_secs_f64() * 1000.0
    );
    println!(
        "reloads_100_avg_us={:.1}",
        loop_total.as_micros() as f64 / f64::from(iterations)
    );
    println!("extension_call_us={ext_us}");
    println!("reload_count={}", state.reload_count);
    println!("notification={:?}", state.notifications.last());
    if let Some(mem) = read_proc_memory() {
        println!("mem.after={mem}");
    }

    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("benchmark") => run_benchmark(),
        Some("eval") => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: pond-lua-boundary-spike eval <path>");
                return ExitCode::from(2);
            };
            match load_config_file(Path::new(path), SandboxLimits::default()) {
                Ok(cfg) => {
                    println!("{cfg:?}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("[lua-error] {err}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!(
                "usage:\n  pond-lua-boundary-spike benchmark\n  pond-lua-boundary-spike eval <path>"
            );
            ExitCode::from(2)
        }
    }
}
