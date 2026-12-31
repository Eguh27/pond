//! Constrained Lua 5.4 host built on `mlua` 0.12.3 (vendored).
//!
//! Creates an isolated, disposable Lua VM per load/reload with a restricted
//! standard library, text-only chunk loading, memory limit, and instruction
//! budget. Rust owns state and validates every value returned from Lua.

use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use mlua::chunk::ChunkMode;
use mlua::{
    Error as LuaError, Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, StdLib, Value, VmState,
};

use crate::state::{AppState, ExtensionAction, UiConfig};

pub const DEFAULT_MEMORY_LIMIT_BYTES: usize = 4 * 1024 * 1024;
pub const DEFAULT_INSTRUCTION_STEP: u32 = 10_000;
pub const DEFAULT_INSTRUCTION_BUDGET: u64 = 200_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaHostError {
    MissingScript(String),
    SyntaxOrRuntime(String),
    InvalidSchema(String),
    Validation(String),
    MemoryLimit(String),
    InstructionBudget(String),
}

impl fmt::Display for LuaHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LuaHostError::MissingScript(msg) => write!(f, "missing Lua script: {msg}"),
            LuaHostError::SyntaxOrRuntime(msg) => write!(f, "Lua error: {msg}"),
            LuaHostError::InvalidSchema(msg) => write!(f, "invalid Lua config schema: {msg}"),
            LuaHostError::Validation(msg) => write!(f, "config validation failed: {msg}"),
            LuaHostError::MemoryLimit(msg) => write!(f, "Lua memory limit exceeded: {msg}"),
            LuaHostError::InstructionBudget(msg) => {
                write!(f, "Lua instruction budget exceeded: {msg}")
            }
        }
    }
}

impl std::error::Error for LuaHostError {}

#[derive(Debug, Clone, Copy)]
pub struct SandboxLimits {
    pub memory_limit_bytes: usize,
    pub instruction_step: u32,
    pub instruction_budget: u64,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        Self {
            memory_limit_bytes: DEFAULT_MEMORY_LIMIT_BYTES,
            instruction_step: DEFAULT_INSTRUCTION_STEP,
            instruction_budget: DEFAULT_INSTRUCTION_BUDGET,
        }
    }
}

fn create_restricted_vm(limits: SandboxLimits) -> Result<Lua, LuaHostError> {
    // Allow pure data/string/math helpers only; omit IO, OS, PACKAGE, and DEBUG.
    let libs = StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8;
    let lua = Lua::new_with(libs, LuaOptions::default())
        .map_err(|err| LuaHostError::SyntaxOrRuntime(err.to_string()))?;

    // Explicitly strip base-library loader functions that remain present even
    // when IO/OS/PACKAGE are omitted (verified empirically on mlua 0.12.3).
    let globals = lua.globals();
    for name in ["dofile", "loadfile", "load"] {
        globals
            .set(name, Value::Nil)
            .map_err(|err| LuaHostError::SyntaxOrRuntime(err.to_string()))?;
    }

    lua.set_memory_limit(limits.memory_limit_bytes)
        .map_err(|err| LuaHostError::MemoryLimit(err.to_string()))?;

    let executed = Arc::new(AtomicU64::new(0));
    let step = u64::from(limits.instruction_step);
    let budget = limits.instruction_budget;
    let hook_triggers = HookTriggers::new().every_nth_instruction(limits.instruction_step);

    lua.set_hook(hook_triggers, move |_lua, _debug| {
        let total = executed.fetch_add(step, Ordering::Relaxed) + step;
        if total > budget {
            Err(LuaError::runtime(format!(
                "instruction budget exceeded ({budget})"
            )))
        } else {
            Ok(VmState::Continue)
        }
    })
    .map_err(|err| LuaHostError::SyntaxOrRuntime(err.to_string()))?;

    Ok(lua)
}

fn classify_lua_error(err: LuaError) -> LuaHostError {
    match err {
        LuaError::MemoryError(msg) => LuaHostError::MemoryLimit(msg),
        LuaError::DeserializeError(msg) => LuaHostError::InvalidSchema(msg),
        other => {
            let msg = other.to_string();
            if msg.contains("instruction budget exceeded") {
                LuaHostError::InstructionBudget(msg)
            } else {
                LuaHostError::SyntaxOrRuntime(msg)
            }
        }
    }
}

/// Evaluates a Lua configuration chunk in a fresh restricted VM and validates it.
pub fn load_config_str(script: &str, limits: SandboxLimits) -> Result<UiConfig, LuaHostError> {
    load_config_bytes(script.as_bytes(), "config.lua", limits)
}

/// Evaluates raw bytes as text-only Lua (rejects binary bytecode chunks).
pub fn load_config_bytes(
    bytes: &[u8],
    name: &str,
    limits: SandboxLimits,
) -> Result<UiConfig, LuaHostError> {
    let lua = create_restricted_vm(limits)?;
    let value: Value = lua
        .load(bytes)
        .set_name(name)
        .set_mode(ChunkMode::Text)
        .eval()
        .map_err(classify_lua_error)?;

    let config: UiConfig = lua.from_value(value).map_err(classify_lua_error)?;
    config.validate().map_err(LuaHostError::Validation)?;
    Ok(config)
}

/// Reads and evaluates a Lua configuration script from disk.
pub fn load_config_file(path: &Path, limits: SandboxLimits) -> Result<UiConfig, LuaHostError> {
    let contents = fs::read(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            LuaHostError::MissingScript(format!("{} not found", path.display()))
        } else {
            LuaHostError::MissingScript(format!("{}: {err}", path.display()))
        }
    })?;
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.lua");
    load_config_bytes(&contents, label, limits)
}

/// Reloads a Lua config file into `AppState`, preserving last-known-good config
/// and all Rust-owned runtime state on error.
pub fn reload_into_state(path: &Path, state: &mut AppState, limits: SandboxLimits) -> bool {
    match load_config_file(path, limits) {
        Ok(config) => {
            state.apply_config(config);
            true
        }
        Err(err) => {
            state.record_error(err.to_string());
            false
        }
    }
}

/// Invokes `on_command(name)` in a restricted Lua script with a read-only snapshot
/// of `AppState`. Returns a validated `ExtensionAction` for Rust to apply.
pub fn run_extension_command(
    script: &str,
    command: &str,
    state: &AppState,
    limits: SandboxLimits,
) -> Result<ExtensionAction, LuaHostError> {
    let lua = create_restricted_vm(limits)?;

    let counter = state.counter;
    let active_view = state.active_view.as_str().to_string();
    let workspace = state.workspace_label.clone();

    let pond_api = lua
        .create_table()
        .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?;
    pond_api
        .set(
            "counter",
            lua.create_function(move |_, ()| Ok(counter))
                .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?,
        )
        .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?;
    pond_api
        .set(
            "active_view",
            lua.create_function(move |_, ()| Ok(active_view.clone()))
                .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?,
        )
        .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?;
    pond_api
        .set(
            "workspace",
            lua.create_function(move |_, ()| Ok(workspace.clone()))
                .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?,
        )
        .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?;
    lua.globals()
        .set("pond", pond_api)
        .map_err(|e| LuaHostError::SyntaxOrRuntime(e.to_string()))?;

    let handler: Value = lua
        .load(script)
        .set_name("extension.lua")
        .set_mode(ChunkMode::Text)
        .eval()
        .map_err(classify_lua_error)?;

    let func = match handler {
        Value::Function(f) => f,
        _ => {
            let global_fn: Function = lua
                .globals()
                .get("on_command")
                .map_err(classify_lua_error)?;
            global_fn
        }
    };

    let result: Value = func.call(command).map_err(classify_lua_error)?;
    let action: ExtensionAction = lua.from_value(result).map_err(classify_lua_error)?;
    Ok(action)
}
