use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use pond_lua_boundary_spike::lua_host::{
    LuaHostError, SandboxLimits, load_config_bytes, load_config_file, load_config_str,
    reload_into_state, run_extension_command,
};
use pond_lua_boundary_spike::state::{AppState, ExtensionAction, ViewKind};

const VALID_CONFIG: &str = r##"
return {
  title = "Pond Alpha",
  initial_view = "conversation",
  theme = {
    background = "#101014",
    surface = "#1c1c22",
    accent = "#7aa2f7",
  },
  layout = {
    sidebar_width = 260,
    show_status_bar = false,
  },
  commands = {
    { name = "focus_input", key = "ctrl-l" },
  },
}
"##;

fn temp_script(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "pond-spike-b-{label}-{}-{nanos}.lua",
        std::process::id()
    ))
}

#[test]
fn valid_lua_config_loads_and_validates() {
    let cfg = load_config_str(VALID_CONFIG, SandboxLimits::default()).expect("valid config");
    assert_eq!(cfg.title, "Pond Alpha");
    assert_eq!(cfg.initial_view, ViewKind::Conversation);
    assert_eq!(cfg.layout.sidebar_width, 260);
    assert!(!cfg.layout.show_status_bar);
    assert_eq!(cfg.commands.len(), 1);
}

#[test]
fn invalid_syntax_returns_clear_error() {
    let err = load_config_str("return { title = ", SandboxLimits::default()).unwrap_err();
    assert!(matches!(err, LuaHostError::SyntaxOrRuntime(_)), "{err:?}");
}

#[test]
fn invalid_data_types_and_unknown_fields_are_rejected() {
    let bad_type = r##"
    return {
      title = 12345,
      initial_view = "overview",
      theme = { background = "#18181b", surface = "#202024", accent = "#7aa2f7" },
      layout = { sidebar_width = 220, show_status_bar = true },
    }
    "##;
    let err = load_config_str(bad_type, SandboxLimits::default()).unwrap_err();
    assert!(matches!(err, LuaHostError::InvalidSchema(_)), "{err:?}");

    let unknown_field = r##"
    return {
      title = "Pond",
      initial_view = "overview",
      unexpected = true,
      theme = { background = "#18181b", surface = "#202024", accent = "#7aa2f7" },
      layout = { sidebar_width = 220, show_status_bar = true },
    }
    "##;
    let err = load_config_str(unknown_field, SandboxLimits::default()).unwrap_err();
    assert!(matches!(err, LuaHostError::InvalidSchema(_)), "{err:?}");
}

#[test]
fn rust_validation_rejects_bad_color_and_sidebar_width() {
    let bad_color = VALID_CONFIG.replace("#7aa2f7", "not-a-color");
    let err = load_config_str(&bad_color, SandboxLimits::default()).unwrap_err();
    assert!(matches!(err, LuaHostError::Validation(_)), "{err:?}");

    let bad_width = VALID_CONFIG.replace("260", "900");
    let err = load_config_str(&bad_width, SandboxLimits::default()).unwrap_err();
    assert!(matches!(err, LuaHostError::Validation(_)), "{err:?}");
}

#[test]
fn runtime_error_preserves_message() {
    let err = load_config_str("error('boom-from-lua')", SandboxLimits::default()).unwrap_err();
    match err {
        LuaHostError::SyntaxOrRuntime(msg) => assert!(msg.contains("boom-from-lua"), "{msg}"),
        other => panic!("expected SyntaxOrRuntime, got {other:?}"),
    }
}

#[test]
fn missing_script_returns_missing_error() {
    let missing = PathBuf::from("/nonexistent/pond-missing-config.lua");
    let err = load_config_file(&missing, SandboxLimits::default()).unwrap_err();
    assert!(matches!(err, LuaHostError::MissingScript(_)), "{err:?}");
}

#[test]
fn reload_preserves_rust_state_and_recovers_from_errors() {
    let path = temp_script("reload");
    let mut state = AppState {
        active_view: ViewKind::Settings,
        counter: 42,
        workspace_label: "alpha".to_string(),
        ..Default::default()
    };

    // 1. Valid load
    fs::write(&path, VALID_CONFIG).unwrap();
    assert!(reload_into_state(
        &path,
        &mut state,
        SandboxLimits::default()
    ));
    assert_eq!(state.config.title, "Pond Alpha");
    assert_eq!(state.reload_count, 1);
    assert_eq!(state.counter, 42);
    assert_eq!(state.active_view, ViewKind::Settings);
    assert!(state.last_error.is_none());

    // 2. Broken syntax -> preserves last-known-good config & state
    fs::write(&path, "return { broken = ").unwrap();
    assert!(!reload_into_state(
        &path,
        &mut state,
        SandboxLimits::default()
    ));
    assert_eq!(state.config.title, "Pond Alpha");
    assert_eq!(state.reload_count, 1);
    assert_eq!(state.counter, 42);
    assert!(state.last_error.is_some());

    // 3. Invalid schema -> still preserves last-known-good config & state
    fs::write(&path, "return { title = false }").unwrap();
    assert!(!reload_into_state(
        &path,
        &mut state,
        SandboxLimits::default()
    ));
    assert_eq!(state.config.title, "Pond Alpha");
    assert_eq!(state.counter, 42);

    // 4. Recovered valid update -> clears error & keeps state
    let updated = VALID_CONFIG.replace("Pond Alpha", "Pond Beta");
    fs::write(&path, updated).unwrap();
    assert!(reload_into_state(
        &path,
        &mut state,
        SandboxLimits::default()
    ));
    assert_eq!(state.config.title, "Pond Beta");
    assert_eq!(state.reload_count, 2);
    assert_eq!(state.counter, 42);
    assert_eq!(state.active_view, ViewKind::Settings);
    assert!(state.last_error.is_none());

    let _ = fs::remove_file(&path);
}

#[test]
fn repeated_reloads_preserve_state_consistently() {
    let path = temp_script("repeat");
    let mut state = AppState {
        counter: 7,
        active_view: ViewKind::Conversation,
        ..Default::default()
    };

    for i in 0..100 {
        let script = VALID_CONFIG.replace("Pond Alpha", &format!("Pond {i}"));
        fs::write(&path, script).unwrap();
        assert!(reload_into_state(
            &path,
            &mut state,
            SandboxLimits::default()
        ));
    }

    assert_eq!(state.reload_count, 100);
    assert_eq!(state.config.title, "Pond 99");
    assert_eq!(state.counter, 7);
    assert_eq!(state.active_view, ViewKind::Conversation);
    let _ = fs::remove_file(&path);
}

#[test]
fn sandbox_blocks_os_io_require_bytecode_loops_and_memory() {
    let limits = SandboxLimits {
        memory_limit_bytes: 2 * 1024 * 1024,
        instruction_step: 10_000,
        instruction_budget: 100_000,
    };

    for global_name in ["os", "io", "require", "dofile", "loadfile", "load"] {
        let script = format!(
            "if {global_name} ~= nil then error('exposed: {global_name}') end\n{VALID_CONFIG}"
        );
        load_config_str(&script, limits).expect("unsafe global must be nil");
    }

    let fake_bytecode = b"\x1bLua\x54\x00\x00\x00";
    let err = load_config_bytes(fake_bytecode, "evil.luac", limits).unwrap_err();
    assert!(matches!(err, LuaHostError::SyntaxOrRuntime(_)), "{err:?}");

    let err = load_config_str("while true do end", limits).unwrap_err();
    assert!(matches!(err, LuaHostError::InstructionBudget(_)), "{err:?}");

    let mem_hog = "local t = {} for i = 1, 200000 do t[i] = string.rep('x', 1024) end";
    let err = load_config_str(mem_hog, limits).unwrap_err();
    assert!(matches!(err, LuaHostError::MemoryLimit(_)), "{err:?}");
}

#[test]
fn limited_extension_api_reads_state_and_returns_validated_action() {
    let mut state = AppState {
        counter: 10,
        active_view: ViewKind::Overview,
        workspace_label: "demo".to_string(),
        ..Default::default()
    };

    let ext = r#"
    function on_command(name)
      if name == "inc_and_note" then
        return { kind = "adjust_counter", delta = 5 }
      elseif name == "status" then
        return { kind = "notify", message = pond.workspace() .. ":" .. tostring(pond.counter()) }
      elseif name == "go_settings" then
        return { kind = "set_view", view = "settings" }
      end
      return { kind = "noop" }
    end
    "#;

    let a1 = run_extension_command(ext, "inc_and_note", &state, SandboxLimits::default()).unwrap();
    assert_eq!(a1, ExtensionAction::AdjustCounter { delta: 5 });
    state.apply_action(a1);
    assert_eq!(state.counter, 15);

    let a2 = run_extension_command(ext, "status", &state, SandboxLimits::default()).unwrap();
    state.apply_action(a2);
    assert_eq!(state.notifications, vec!["demo:15"]);

    let a3 = run_extension_command(ext, "go_settings", &state, SandboxLimits::default()).unwrap();
    state.apply_action(a3);
    assert_eq!(state.active_view, ViewKind::Settings);
}
