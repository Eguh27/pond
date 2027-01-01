# Pond — Phase 04 Implementation Plan (Boundaries Only)

**Status:** Phase 04 — In Progress (Slices 1, 1.2, 2, 3, and 4 merged on `main`; two-panel navigation and reusable widget architecture documented in [ui-architecture.md](ui-architecture.md) via `ADR-008`/`ADR-009`; Windows, macOS, AT-SPI2/Orca, and automated pointer-click verification remain open; Slices 5–7 not started)

Small, dependency-conscious implementation plan translating [architecture-decisions.md](architecture-decisions.md), [tool-integration.md](tool-integration.md), and [minimal-prototype-spec.md](minimal-prototype-spec.md) into a clean, TDD-backed vertical slice. **Do not copy spike code wholesale into production** without review, conformance to [engineering-rules.md](engineering-rules.md), and automated tests.

## 1. Repository Layout & Dependency Budget

To keep pure-Rust Core TDD fast and avoid recompiling GPUI's `442` active Linux crates during domain/adapter tests, use a minimal two-crate Cargo workspace (justified concretely by Spike A's `4m 16s` release / `6.3 s` incremental relink cost):

- Workspace root `rust-toolchain.toml` (`channel = "1.100.0"`, `rustfmt`, `clippy`) so repository-root `cargo` commands select `1.100.0` automatically.
- `crates/pond-core/` — GPUI-free domain library: app state, session lifecycle, config, local file persistence, `AgentEngine` contract, `MockEngineAdapter`, `GooseAcpAdapter`, external tool registry.
- `crates/pond-desktop/` — Thin GPUI two-panel shell (`ADR-008`, `ADR-009`, [ui-architecture.md](ui-architecture.md)): centralized design tokens, reusable primitives and page-decoupled widgets, collapsible sidebar navigation groups, adaptive views (`Overview`, `Conversation`, `Settings`), execution-context bar, and contextual overlay/dialog host (no permanent third panel).

**Expected direct dependencies (justify any addition before adding):**
- `pond-core`: `agent-client-protocol` (pinned compatible v5.x), `tokio` (minimal features: `rt-multi-thread`, `macros`, `sync`, `time`, `process` only as needed), `serde`, plus one config/data format crate (`serde_json` or `toml` — keep to the minimum required).
- `pond-desktop`: `pond-core`, `gpui = "0.3.0"`, `gpui_platform = "0.3.0"` (Linux `wayland,x11`), pinned in `Cargo.lock`.
- **Forbidden in Phase 04:** Docker/container crates, `mlua`, custom MCP client crates, SQLite/DB engines, HTTP/web server crates, daemon/tray frameworks, Telegram SDKs, scheduler crates, extra GPUI UI-kit crates.

## 2. Ordered Implementation Slices

Execute incrementally with TDD for `pond-core` and bounded verification at each slice:

### Slice 1 — Native GPUI Application Foundation (`pond-desktop`)
- Pin `rust-toolchain.toml` (`channel = "1.100.0"`, `rustfmt`, `clippy`).
- Open standalone native window (`Overview`, `Conversation`, `Settings` routes) with explicit `WindowOptions.app_id` (fixes Spike A empty Wayland `app_id`).
- Define a small 3-tier neutral native design token struct (primitive → semantic → component), WCAG AA contrast targets, logical `Tab`/`Shift+Tab` focus order, `Escape` dismissal, `Ctrl+Q` quit, and AccessKit roles/labels.
- **Done when:** Clean Linux build launches natively with route switching and non-empty Wayland `app_id`.
- **Acceptance note:** Slice 1 (`d3d1a5e`) and Slice 1.2 visual refinement ([design-system.md](design-system.md)) passed Linux Wayland keyboard/runtime acceptance and human visual review. Direct automated pointer clicks remain `UNVERIFIED`; AT-SPI2/Orca and Windows 11 remain `BLOCKED`; macOS remains `UNVERIFIED`/`DEFERRED`. Execution remains host-environment only with no sandbox isolation (`ADR-004`), and Pond stays agent-independent with Goose as the initial adapter only (`ADR-002`).

### Slice 2 — Application State & Non-Secret Config (`pond-core`)
- Pure-Rust state struct holding active route, workspace `cwd`, selected engine mode (`Mock` vs. `Goose` — explicit, never silent fallback), config path, and execution-context snapshot.
- Load/save non-secret local config (TOML/JSON) with explicit validation and safe defaults; reject or strip unknown secret fields rather than persisting API keys.
- **Done when:** Pure-Rust unit tests cover defaults, valid/invalid config parsing, and persistence without GPUI.
- **Acceptance note:** Accepted on Linux (`pond-core`) using TOML (`serde` + `toml`), explicit schema version `1`, `EngineMode::Goose` default (`Mock` opt-in, no silent fallback), optional pure-validated local-machine `workspace_dir`, strict rejection of unknown/nested fields without echoing secret values (not a general-purpose secret scanner), explicit caller-supplied config paths (platform path discovery deferred), bounded temp-file creation retry on save, and separated `PondConfig` / `AppState` / `ExecutionContext`. See [configuration.md](configuration.md). `pond-desktop` wiring remains deferred; Windows save-replacement semantics (`BLOCKED`), macOS (`UNVERIFIED`/`DEFERRED`), AT-SPI2/Orca (`BLOCKED`), and automated pointer-click verification (`UNVERIFIED`) remain open.

### Slice 3 — Session Lifecycle & Local Transcript Persistence (`pond-core`)
- Single active session state machine: `Idle`, `Starting`, `Ready`, `Streaming`, `AwaitingPermission`, `Cancelling`, `Error`.
- Bounded event reducer handling `TextChunk`, `ThoughtChunk`, `ToolActivity`, `PermissionRequested`, `Completed`, `Failed`.
- Append/read local JSON/JSONL session records in user data directory.
- **Done when:** Unit tests verify valid/invalid state transitions and restart transcript reload.
- **Acceptance note:** Merged into `main` (`731b93b`) using existing locked `serde_json 1.0.158` (`0` new locked packages), validated engine-independent `SessionId`, sibling-owned `Session` with pure atomic `apply()`, private-field validated `TranscriptRecord` API, strict duplicate-key-rejecting JSONL v1 parser, contiguous 1-based sequence contract (`1, 2, 3, ...`), finalized user/assistant messages only, explicit caller-supplied single-session transcript paths (platform data-dir discovery deferred), full existing-file validation before append, distinct `OpenFailed` / `AppendWriteFailed` / `SyncFailed` / `MissingTrailingNewline` / `CorruptExistingTranscript` errors, narrow trailing-corruption warning without auto-rewrite, and separate persistence error reporting. See [session-transcript.md](session-transcript.md). `pond-desktop` remains unchanged; Windows/macOS persistence, single-writer locking, parent-directory `fsync`, and live accessibility remain open.

### Slice 4 — Agent Adapter Interface & `MockEngineAdapter` (`pond-core`)
- Define Pond-owned `AgentEngine` trait, normalized commands/events, and typed errors (`NotFound`, `NotConfigured`, `PermissionDenied`, `Timeout`, `ProcessExited`, `ProtocolError`). Zero ACP or Goose imports in public signatures.
- Implement deterministic offline `MockEngineAdapter` producing streamed thoughts, tool activity, one permission prompt (`Approve`/`Deny`), and cancellable turns.
- **Done when:** End-to-end session tests pass offline using only `MockEngineAdapter`.
- **Implementation note:** Merged into `main` (`1f0db98`) with zero new dependencies as synchronous `AgentAdapter`, opaque `AdapterHandle`, generation-tagged `AdapterEvent`, typed `AdapterError` (including `QueueLimitExceeded`), explicit `ensure_mock_engine_selected` gate (no silent fallback from `Goose` to `Mock`), deterministic `MockAdapter` (`MAX_MOCK_QUEUE_EVENTS = 512`, covering 11 scenario patterns), and bounded `SessionCoordinator` (`MAX_EVENT_BATCH = 128`, `MAX_DRAIN_STEPS = 16`, `StepReport`/`StepStatus`, fault latch). See [agent-adapter.md](agent-adapter.md). Goose/ACP subprocess integration remains deferred to Slice 5; desktop wiring remains deferred to Slice 6.

### Slice 5 — ACP Subprocess Communication (`GooseAcpAdapter` in `pond-core`)
- Implement `AgentEngine` for `goose acp` over `stdio` behind `agent-client-protocol`.
- Separate binary/protocol health probing (`initialize`) from provider readiness (`session/new` — map missing `GOOSE_PROVIDER` to `NotConfigured`).
- Set `GOOSE_DISABLE_KEYRING=1` when managing credentials via env vars or headless sessions.
- Spawn async/permission work inside `cx.spawn` rather than inline in `on_receive_request` (prevents Spike C deadlock).
- Capture bounded sanitized `stderr` tail on crash; enforce bounded cancel wait and guaranteed child-process cleanup on drop/exit.
- **Done when:** Synthetic ACP v1 test suite (streaming, `AllowOnce`/`Deny`, `session/cancel`, missing binary, abrupt exit) passes in `cargo test` plus live `goose initialize` check when `goose` is installed.

### Slice 6 — Permission & Execution-Context Presentation (`pond-desktop`)
- Follow [ui-architecture.md](ui-architecture.md) (`ADR-008`, `ADR-009`) two-panel layout and suggested UI implementation sequence (no permanent third panel): independently collapsible sidebar groups, shared page layouts, and page-decoupled reusable widgets.
- Add reusable `ExecutionContextBar` displaying active engine/mode (clearly labeling **Mock Engine** vs. live **Goose**), exact `cwd`, active integration count, and explicit **"Host Environment — No Sandbox"** notice.
- Render blocking `Approve`/`Deny` prompt as a contextual overlay/dialog showing tool name, `origin`, raw inputs, and execution context (`Escape` dismissal only where safe; focus restoration). Never default to auto-approve.
- Render reusable honest `NotFound`, `NotConfigured`, `ProcessExited`, and `PermissionDenied` banners without crashing or silently switching to `Mock`.
- **Done when:** Manual interactive walkthrough verifies every state in [minimal-prototype-spec.md](minimal-prototype-spec.md) Section 4.

### Slice 7 — External Tool Integration Boundaries (`pond-core` + `pond-desktop`)
- Implement read-only tool registry probing configured paths / known user locations / `PATH` with short timeouts ([tool-integration.md](tool-integration.md)).
- Display capability metadata, status, and actionable manual setup guidance in *Overview* / *Settings* reusing shared status/metadata widgets (optional dismissible inspector overlay/drawer only where extended detail warrants it; no permanent third panel).
- Pass only explicitly enabled, user-approved `mcpServers` entries into ACP `session/new`.
- Verify zero default generic/unrestricted shell executor, zero silent installations, and zero silent execution fallbacks.
- **Done when:** Unit tests verify missing/available/misconfigured detection and approved-only MCP pass-through.

## 3. Verification Gates & Exit Criteria

Required before considering Phase 04 complete:
1. `cargo fmt --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test -p pond-core` (passes without GPUI, Goose, or network)
4. `cargo build --release -p pond-desktop` (record updated crate count, build time, binary size)
5. Manual Linux interactive smoke test covering navigation, resize, keyboard focus, `Mock` streaming/permission/cancel, error banners, non-empty Wayland `app_id`, and clean shutdown (no orphan processes).
6. Explicitly report remaining open gates (do not claim verified if unavailable):
   - Windows 11 MSVC/DirectX 11 build & native launch.
   - Live Goose LLM streaming turn with configured provider.
   - Live AT-SPI2/Orca and Windows Narrator screen-reader inspection.

## 4. Explicit Non-Goals for Phase 04

- Docker, sandboxes, or container lifecycle (`ADR-004`).
- Lua scripting or dynamic widgets (`ADR-006`).
- Custom Pond-owned MCP client (`ADR-005`).
- Generic/unrestricted shell executor (`ADR-005`).
- Telegram channel, scheduling, background daemon, multi-agent orchestration, runtime Obsidian skill loading, or installer/code-signing pipelines.
