# Pond — Configuration and State Boundaries

**Status:** Phase 04 Slice 2 — Accepted in `pond-core` on Linux (desktop configuration wiring deferred)

Defines Pond's minimal, versioned, non-secret TOML configuration schema and its boundary against runtime application state (`ADR-002`, `ADR-003`, `ADR-004`, `ADR-007`).

## 1. Schema (`CURRENT_SCHEMA_VERSION = 1`)

```toml
schema_version = 1
engine = "goose"
workspace_dir = "/path/to/workspace" # optional; omitted when unset
```

| Field | Required | Allowed Values | Default |
| --- | --- | --- | --- |
| `schema_version` | Yes | Unsigned integer equal to `1` | `1` |
| `engine` | Yes | `"goose"` or `"mock"` | `"goose"` |
| `workspace_dir` | No | Absolute UTF-8 path without control characters or whitespace-only text | `None` (omitted) |

- **Schema versioning:** Missing, non-integer, negative, or unsupported versions (including future versions) fail explicitly rather than falling back or rewriting the file. No migration framework exists in Slice 2.
- **Local-machine workspace paths:** `workspace_dir` is a local-machine path interpreted according to the current target platform. POSIX absolute paths are not portable to Windows, and Windows absolute paths are not accepted as Linux-local paths. Pond does not normalize or rewrite paths across platforms, and never probes or creates `workspace_dir` during validation. When `None`, callers may fall back to runtime `cwd` without mutating `PondConfig`.

## 2. Explicit Engine Selection

- Closed enum `EngineMode`: `Goose` (`"goose"`, default) and `Mock` (`"mock"`, opt-in offline synthetic mode).
- Invalid engine strings fail with `ConfigError::InvalidEngineMode` without echoing the rejected value.
- Pond never silently falls back from `Goose` to `Mock`. Missing or unconfigured Goose remains an explicit error once adapters are added in Slice 5.
- Slice 2 does not define the `AgentEngine` trait, spawn Goose, or probe external tools.

## 3. Non-Secret Policy

Pond configuration is **non-secret by construction**:

- No fields exist for API keys, access/refresh tokens, passwords, authorization headers, provider credentials, Goose credentials, or MCP credentials.
- Strict parsing rejects any unknown top-level or nested field with `ConfigError::UnknownField { field }` (reporting only the key path, never the value).
- Parse syntax errors report line/column and parser message only — raw TOML source lines are never echoed in `Display` or `Debug`.
- Pond delegates credential management to external engines and tools (e.g., environment variables or the engine's own keyring). Pond does not implement a keyring or secret store in Slice 2.
- **Non-secret schema vs. secret scanner:** Pond enforces a non-secret schema and rejects unsupported fields, but is **not** a general-purpose secret scanner. Arbitrary values entered into otherwise valid fields (such as `workspace_dir`) are not guaranteed to be free of sensitive information.

## 4. Ownership & Persistence Boundary

| Layer | Type | Persisted? | Contents |
| --- | --- | --- | --- |
| Persistent config | `PondConfig` | Yes (TOML) | `schema_version`, `engine`, optional `workspace_dir` |
| Config origin | `ConfigSource` | No | `InMemoryDefault`, `DefaultMissing(path)`, or `File(path)` |
| Runtime app state | `AppState` | No | Active `Route`, runtime workspace dir/label, `AgentStatus::Disconnected`, `ExecutionMode::HostEnvironment`, local draft, transient send notice |
| Context snapshot | `ExecutionContext` | No | Point-in-time non-secret view (`selected_engine`, `agent_status`, `execution_mode`, `workspace_dir`, `config_source`, `is_sandboxed() == false`) |

Runtime execution always remains **Host Environment — No Sandbox** (`ADR-004`). No environment-variable secrets are captured in `ExecutionContext`.

## 5. Explicit-Path Loading & Saving

- `pond-core` operates only on caller-supplied `&Path` values (`load_config`, `save_config`). Platform-specific path discovery (`XDG_CONFIG_HOME`, Windows `%APPDATA%`, macOS Application Support) is intentionally deferred to the desktop/composition layer.
- **Loading (`load_config`):**
  - `NotFound` → `ConfigLoadOutcome::DefaultMissing` (creates no directories or files).
  - Read/UTF-8 error, malformed TOML, unsupported schema, unknown field, invalid engine, or invalid workspace path → explicit `Err(ConfigError)` (never silently falls back to defaults).
- **Saving (`save_config`):**
  - Validates and serializes before touching the filesystem; invalid configs fail without modifying any existing file.
  - Returns `ConfigSaveOutcome::Unchanged` when the existing regular file bytes already match the rendered output.
  - Creates parent directories only during an explicit save.
  - Writes to a uniquely created sibling temp file (`create_new` with bounded collision retry), calls `sync_all`, removes only the newly created temp file on failure, and calls `fs::rename`.
  - **Guarantee distinctions & platform caveats:**
    1. *File-content synchronization:* `sync_all()` flushes the temporary file contents before rename.
    2. *Atomic visibility of replacement:* On Linux/POSIX, same-directory `rename(2)` atomically replaces the destination directory entry. Windows `std::fs::rename` replacement semantics are platform-dependent and **untested** (`BLOCKED`); macOS behavior is **unverified / deferred**.
    3. *Parent-directory synchronization & crash durability:* Parent-directory `fsync` is **not** performed, so full crash durability of the rename directory entry across sudden power loss is **not** claimed.

## 6. Deferred Items

- Platform config directory discovery (`XDG`, Windows `%APPDATA%`, macOS Application Support).
- Desktop UI wiring (loading on startup, engine selector, settings editor, execution-context bar — Slice 6).
- Session lifecycle & transcript persistence (Slice 3).
- `AgentEngine`, `MockEngineAdapter`, and `GooseAcpAdapter` (Slices 4–5).
