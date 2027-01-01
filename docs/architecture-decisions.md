# Pond — Architecture Decision Records

**Status:** Phase 03 — Architecture Consolidation (Revised)

Consolidates Pond's architectural decisions after Spikes A/A.1, B, C, and D and incorporates the explicit Phase 03 MVP scope revision: **Pond MVP runs in the user's existing execution environment with no sandbox, container manager, or Docker dependency.**

This document supersedes the preliminary inline `ADR-01`–`ADR-06` entries from Phase 02 [architecture-overview.md](architecture-overview.md) and aligns the revised MVP scope reflected in [project-brief.md](project-brief.md). Phase 00–02 history and Spike D technical research remain preserved intact.

---

## 1. Completed Spike Verification Summary

All spike branches remain isolated and unmerged. Classifications use `GO`, `CONDITIONAL GO`, `DEFER`, `BLOCKED`, or `NO-GO`.

| Spike | Branch & Commit(s) | Overall Verdict | Verified Evidence | Open Gaps / MVP Disposition |
| --- | --- | --- | --- | --- |
| **Spike A / A.1** — GPUI Native Window | `spike/gpui-native-window`<br/>`7a30075` → `4a869872c7dc951131cbaf05a8efb809f54f3718` | **CONDITIONAL GO**<br/>*(Linux: `GO`; Windows: `BLOCKED`; live a11y: `BLOCKED`)* | `gpui 0.3.0` + `gpui_platform 0.3.0` requires `rustc >= 1.100.0` (`rust_version = None`; `str::trim_prefix` fails on `1.99.1`); `442` active Linux crates (`645` locked); `4m 16s` release build; `598 MiB` debug / `38 MiB` unstripped release binary; `5.6 GiB` `target/`; Wayland warm `94 ms` (`AUTO`), `99 ms` / `83 ms` (`MANUAL`, `~79.0 MiB` RSS); X11 `114 ms` (`AUTO`); `4/4` pure-Rust state unit tests. | **Proceed with conditions.** Windows 11 MSVC/DirectX 11 build & runtime `BLOCKED` (no host/VM); live AT-SPI2/Orca `BLOCKED` (host a11y disabled, `orca` absent); empty Wayland `app_id` fixable in one line. |
| **Spike B** — Lua Boundary | `spike/lua-boundary`<br/>`72db13fa28639fb2b2177b0e3003cd872302b981` | **DEFER**<br/>*(Pure Rust: `GO`; Lua config: `DEFER`; Lua UI/extensions: `NO-GO` for MVP)* | `mlua 0.12.3` (Lua 5.4 `vendored` + `serde`); `35` active crates (`38` locked); `14.43 s` release build; `1.7 MiB` release binary; `~60 µs` avg fresh-VM reload (`72–75 µs` single warm reload, `+0.7–0.8 MiB` RSS across 100 reloads); `10/10` tests. Empirical catch: `StdLib` flags still exposed `dofile` until explicitly set to `Value::Nil`. | **Deferred from MVP.** GPUI live integration (`!Send` VM, watcher/reconciler) and Windows MSVC C build remain `UNTESTED`. |
| **Spike C** — Agent Adapter (ACP / Goose) | `spike/agent-adapter`<br/>`491353304657ba6fc6de9ae0686742e49652a2b5` | **CONDITIONAL GO**<br/>*(ACP v1 + live Goose `initialize`: `GO`; live Goose LLM streaming: `BLOCKED`)* | `agent-client-protocol 5.10.0` + `tokio 1.55.1` (`87` active crates / `144` locked); `19.05 s` clean `cargo check`; `7/7` synthetic ACP v1 `stdio` tests in `0.09 s` (thoughts, tool calls, text chunks, `AllowOnce`/`Deny`, `session/cancel`, abrupt exit tail); live `goose 1.64.0` (internal SDK `2.2.0`) passed ACP v1 `initialize` and exited cleanly with zero orphans. | **Proceed with conditions.** Live `session/new` returned `Configuration value not found: GOOSE_PROVIDER` (no provider/API key configured on host). Caught dispatch-loop re-entrancy deadlock fixed via `cx.spawn`. Windows `stdio` `UNTESTED`. |
| **Spike D** — Sandbox Lifecycle (Docker) | `spike/sandbox-lifecycle`<br/>`43d0501e96980b82139e81d7ec930b53bf94c34a` | **CONDITIONAL GO**<br/>*(Technical validation only)* | Zero external Rust crates; `0.49 s` debug build; `5.8 MiB` debug binary; `9/9` unit + live `Docker 29.10.2` tests (`3.07 s`) covering non-root `1000:1000`, RO rootfs, `--network none`, `--cap-drop ALL`, `no-new-privileges`, cgroup v2 flags, workspace persistence, timeout, external kill (Docker 29.x exit code `1`), and RAII cleanup. | **Excluded from MVP** by explicit user decision. Preserved as historical technical research. Rootful daemon trust and shared host kernel remain caveats; Linux Rootless & Windows WSL 2 `UNTESTED`. |

*Note on repository baseline:* `AGENTS.md` is not present in the repository on `main`; governance comes from [engineering-rules.md](engineering-rules.md) and [skill-map.md](skill-map.md).

---

## 2. Architecture Decision Records

### ADR-001 — Native UI and GPUI Adoption

- **Status:** Confirmed Direction — Conditional (Windows 11 & live accessibility open)
- **Context:** Pond requires a standalone native desktop window without a browser shell or local web server, targeting Linux and Windows first (macOS deferred).
- **Options Considered:**
  1. Rust + GPUI (`gpui` + `gpui_platform`).
  2. WebView / Electron shell.
  3. Alternative native Rust UI toolkit (revisit only if GPUI fails a gate).
- **Evidence:**
  - *Verified (`BUILD`/`AUTO`/`MANUAL`):* Spike A/A.1 confirmed native Wayland and X11 launch on Linux (`gpui 0.3.0`, `83–99 ms` manual first render, `~79.0 MiB` RSS, resize and counter updates working, `4/4` UI-independent state tests).
  - *Constraints:* Requires `rustc >= 1.100.0` despite crates.io listing `rust_version = None`; `442` active Linux crates (`5.6 GiB` `target/`, `4m 16s` release build); `WindowOptions.app_id` defaults to `None` (empty Wayland `app_id`).
  - *Open (`BLOCKED`):* Windows 11 MSVC/DirectX 11 build & runtime, live AT-SPI2/Orca/Narrator screen-reader inspection, and full manual checks of individual keyboard shortcuts and error banners.
- **Decision:** Adopt Rust (`>= 1.100.0`, pinned locally via `rust-toolchain.toml`) and `gpui` / `gpui_platform` for Pond's native desktop shell. Pin exact crate versions in `Cargo.lock`, isolate GPUI types inside the presentation layer, and set `WindowOptions.app_id` explicitly.
- **Consequences:** Native standalone window with no browser runtime and clean separation from Core; exposed to pre-1.0 GPUI API churn, heavy initial build footprint, and Linux Vulkan/Wayland/X11 system library requirements.
- **Reversal / Re-evaluation Conditions:** Unresolvable Windows 11 MSVC/DirectX 11 build or runtime defects, severe screen-reader/accessibility failure blocking keyboard-first usage, or breaking pre-1.0 churn that blocks MVP delivery.

### ADR-002 — Engine-Independent ACP Agent Adapter

- **Status:** Confirmed Direction — Conditional (live LLM streaming & Windows `stdio` open)
- **Context:** Goose is the initial candidate execution engine, but Pond must remain engine-independent so another compatible agent can replace Goose without rewriting Pond Core or the UI.
- **Options Considered:**
  1. Thin Pond-owned `AgentEngine` trait backed by an ACP v1 `stdio` adapter (`GooseAcpAdapter`) plus deterministic `MockEngineAdapter`.
  2. Calling `goose run --output-format stream-json` one-shot CLI.
  3. Linking internal Goose Rust crates directly.
- **Evidence:**
  - *Verified (`AUTO`):* Spike C proved ACP v1 wire compatibility between `agent-client-protocol 5.10.0` and live `goose 1.64.0` (internal SDK `2.2.0`) on `initialize` and clean shutdown (`87` active crates / `144` locked, zero lingering `goose` processes). Synthetic ACP v1 tests (`7/7` in `0.09 s`) verified streaming thoughts/tools/text, `AllowOnce`/`Deny` permission handling, `session/cancel`, and abrupt process exit capture.
  - *Key findings:* `initialize` succeeds without an LLM provider while `session/new` fails with `Configuration value not found: GOOSE_PROVIDER`; `GOOSE_DISABLE_KEYRING=1` prevents unattended keyring hangs (`DOC`); dispatching async/permission work inline inside `on_receive_request` deadlocks the dispatcher unless spawned via `cx.spawn`.
  - *Open (`BLOCKED`/`UNTESTED`):* Live Goose LLM token streaming/tools/cancel (no provider key configured on host) and Windows `stdio` pipe/termination lifecycle.
- **Decision:** Keep all ACP SDK types and Goose-specific flags behind Pond's thin `AgentEngine` contract (`core` has zero ACP or Goose imports). Separate health/version probing (`initialize`) from provider readiness (`session/new`). Ship `MockEngineAdapter` alongside `GooseAcpAdapter` for offline deterministic tests and demos. Do not link Goose crates directly.
- **Consequences:** Insulates UI and Core from rapid ACP SDK major-version churn (`v2.2.0` → `v5.10.0`) and keeps Goose replaceable; requires subprocess supervision, `stderr` tail capture, and clear provider-setup diagnostics.
- **Reversal / Re-evaluation Conditions:** `goose acp` proves unusable for live streaming/cancellation once tested with a configured provider or fails Windows `stdio` lifecycle checks.

### ADR-003 — Application State Ownership and Orchestration

- **Status:** Accepted (MVP Baseline)
- **Context:** Pond MVP focuses on interactive single-user native orchestration without task scheduling or headless Telegram listeners.
- **Options Considered:**
  1. Single Pond process with GPUI-independent Rust Core, in-process typed async channels, and simple local files (TOML/JSON/JSONL).
  2. Multi-process background daemon + local IPC + embedded SQLite database from day one.
- **Evidence:**
  - *Verified (`BUILD`/`AUTO`):* Spike A kept pure-Rust state unit-testable in isolation from GPUI (`4/4` tests). Spike C confirmed subprocess `stdio` stays cleanly encapsulated inside the adapter, leaving Desktop ↔ Core communication in-process.
  - *Complexity check:* No MVP requirement justifies IPC versioning, daemon lifecycle supervision, SQL migrations, or a local web server.
- **Decision:** Use a single Pond process where Rust owns all application state, session lifecycle, permission gating, tool registry state, and integration boundaries inside a GPUI-independent Core. Communicate with GPUI via bounded in-process channels. Persist non-secret config and basic session transcripts in local structured files (TOML/JSON/JSONL).
- **Consequences:** Lowest operational complexity, fast headless Core testing, and clear debugging; Core remains structured so a future daemon/IPC layer or database can wrap it when scheduling or headless channels enter scope.
- **Reversal / Re-evaluation Conditions:** Background scheduling or headless messaging listeners require execution while the desktop window is closed, or local file storage shows measurable query/startup bottlenecks.

### ADR-004 — Execution Environment (Existing User Environment; Sandbox Excluded from MVP)

- **Status:** Accepted (Revises Phase 02 `ADR-04` and Phase 00 MVP candidate)
- **Context:** Phase 00–02 evaluated Docker as an optional MVP sandbox adapter. In Phase 03, the user explicitly decided that Pond MVP will **not** implement a sandbox, container manager, or isolated execution environment.
- **Options Considered:**
  1. Run in the user's existing host execution environment for MVP; exclude Docker/sandboxing from MVP while preserving Spike D research.
  2. Ship an optional `DockerSandboxAdapter` inside MVP.
  3. Bundle a container runtime or VM inside Pond.
- **Evidence:**
  - *Historical research preserved (`AUTO`):* Spike D (`spike/sandbox-lifecycle`, `43d0501`) demonstrated a zero-dependency Docker CLI backend on `Docker 29.10.2` (`9/9` tests), and also documented rootful daemon trust implications, shared-kernel limitations, evaluator setup friction, and untested Linux Rootless / Windows WSL 2 behavior.
  - *Explicit product decision:* Excluding sandboxing keeps MVP lightweight, native, engine-independent, and focused on orchestration without imposing container infrastructure.
- **Decision:** Exclude Docker, container lifecycle management, and sandbox adapters from Pond MVP. Pond executes using the user's existing environment. Preserve `spike/sandbox-lifecycle` (`43d0501`) untouched as historical technical research — do not delete or invalidate its findings.
- **Consequences:** Eliminates container daemon dependencies, mount/UID edge cases, and sandbox UI/lifecycle code from MVP. **Critical limitation: omitting a sandbox reduces complexity but provides NO OS-level isolation from the host environment.** Pond must display this honestly in the execution context and rely on explicit human permission prompts rather than claiming isolation.
- **Reversal / Re-evaluation Conditions:** Post-MVP requirements for unattended autonomous runs, untrusted third-party tool execution, or explicit user demand for isolated environments (starting from preserved Spike D findings plus Rootless/WSL 2 validation).

### ADR-005 — External Tool Integration and Tool-Calling Responsibility Boundaries

- **Status:** Accepted (MVP Boundary)
- **Context:** External CLI tools, agent built-in tools, and MCP servers may exist in the user's environment. Without a sandbox, duplicating tool-calling loops or shipping a generic shell executor increases both code complexity and host risk.
- **Options Considered:**
  1. Pond detects, registers, configures, and surfaces metadata for supported tools, while delegating tool-calling and MCP client execution to the active agent engine.
  2. Build a duplicate Pond-owned MCP client and/or generic shell executor in MVP.
- **Evidence:**
  - *Primary docs (`DOC`):* MCP spec (`2026-07-28`) separates Host (consent/policy) from Client (1:1 server transport) and flags tools as arbitrary code execution. Goose ACP `session/new` already accepts `mcpServers` directly.
  - *Spike C (`AUTO`):* ACP v1 already surfaces `ToolActivity` and `PermissionRequested` callbacks across the adapter boundary.
- **Decision:** Follow the responsibility split defined in [tool-integration.md](tool-integration.md). Pond owns read-only discovery, capability metadata, user configuration visibility, and approval presentation. The active agent engine owns tool and MCP client execution for MVP. **Do not** build a duplicate MCP client, **do not** ship a generic or unrestricted shell executor as a default capability, **do not** silently install missing external tools, and **do not** silently fall back between execution mechanisms.
- **Consequences:** Zero duplicate JSON-RPC/MCP code, explicit dependency ownership (users install/manage external tools), and smaller host attack surface; initial MCP transport support depends on the active engine adapter.
- **Reversal / Re-evaluation Conditions:** Adoption of a target engine lacking MCP client support, or a verified need for Pond-owned tool inspection independent of the engine.

### ADR-006 — Lua Scripting and UI Integration Deferred

- **Status:** Deferred (Post-MVP Candidate; Lua UI Widgets Rejected for MVP)
- **Context:** Lua was proposed in Phase 00 for UI scripting or configuration. Spike B evaluated Pure Rust (Approach A), Lua configuration (Approach B), and Lua UI/extensions (Approach C).
- **Options Considered:**
  1. Pure Rust + declarative non-secret config for MVP; defer Lua config to post-MVP.
  2. Embed `mlua` for dynamic configuration in MVP.
  3. Build a Lua-driven GPUI widget/declaration layer.
- **Evidence:**
  - *Verified (`AUTO`/`BUILD`):* Spike B (`72db13f`) showed `mlua 0.12.3` (Lua 5.4 `vendored` + `serde`) is fast and compact (`35` active crates, `1.7 MiB` release binary, `~60 µs` avg fresh-VM reload, `10/10` tests). However, `StdLib` restriction still left `dofile` reachable until explicitly nilled, and Lua introduces C-compiler build friction (`cc`) plus schema/error UX burden.
  - *Unproven (`UNTESTED`):* Live GPUI bindings, reactive widget reconciliation, `!Send` VM coordination with GPUI background tasks, and Windows MSVC C compilation remain unproven.
- **Decision:** Defer Lua scripting from MVP (Spike B Option 2: Pure Rust for MVP, evaluate constrained Lua configuration post-MVP only if concrete demand arises). Do **not** assume or implement Lua as a GPUI renderer or widget layer for MVP.
- **Consequences:** Keeps MVP pure Rust with zero scripting attack surface, zero C-toolchain requirement for Lua, and straightforward compiler-checked UI; dynamic scripting waits until validated user needs justify it.
- **Reversal / Re-evaluation Conditions:** A concrete user workflow requiring programmable runtime hooks or dynamic config that declarative TOML/JSON cannot express, accompanied by GPUI integration and Windows MSVC build spikes.

### ADR-007 — Configuration and Permission Boundaries

- **Status:** Accepted (MVP Baseline)
- **Context:** Running an AI agent orchestrator directly in the user's host environment makes transparent configuration, secret hygiene, and explicit human approval central requirements.
- **Options Considered:**
  1. Declarative non-secret local config (TOML/JSON) + OS keyring/env vars for secrets + explicit `Approve`/`Deny` prompts showing execution context.
  2. Single plaintext config file with API keys and optional autonomous auto-approval.
- **Evidence:**
  - *Primary docs (`DOC`):* Goose ignores API keys placed inside `config.yaml`, reads credentials from env vars or OS keyring (or `secrets.yaml` fallback), and warns that *"Permission callbacks are not a sandbox."* MCP spec (`2026-07-28`) requires explicit consent showing tool inputs before execution.
  - *Spike C (`AUTO`):* `PermissionRequested` and `AllowOnce`/`Deny` callbacks work cleanly across the ACP v1 boundary.
- **Decision:** Keep Pond configuration strictly non-secret (engine mode, explicit paths, workspace `cwd`, enabled integrations, UI preferences). Read credentials only via environment variables or OS keyring — never store plaintext secrets in Pond config or logs. Gate sensitive/mutating tool actions on explicit human `Approve`/`Deny` prompts displaying tool name, origin, raw inputs, and active execution context. **Never** describe application-level permission prompts as OS-level isolation or sandboxing.
- **Consequences:** Predictable, inspectable configuration with no accidental credential commits and honest user consent boundaries; requires disciplined UI presentation of execution context and permissions.
- **Reversal / Re-evaluation Conditions:** Platform-specific keyring gaps requiring an explicit, documented, opt-in credential helper without weakening default non-secret config rules.

### ADR-008 — Linear-Inspired Two-Panel Navigation and Contextual Overlays

- **Status:** Accepted (UI Architecture Direction — Documentation Specification; Not Yet Implemented Beyond Slice 1.2 Baseline)
- **Context:** As Pond gains execution-context details, tool activity, permission prompts, and configuration metadata, adding a permanent third column would crowd minimum desktop viewports and fragment focus.
- **Options Considered:**
  1. Two-panel layout (left collapsible-group sidebar + adaptive main content panel) with contextual overlays, dialogs, and optional dismissible inspectors.
  2. Permanent three-panel IDE-style layout (sidebar + main + fixed right inspector).
- **Decision:** Adopt a Linear-inspired two-panel interface ([ui-architecture.md](ui-architecture.md)): a bounded left sidebar with independently collapsible navigation groups and an adaptive main content panel. Do **not** introduce a permanent third panel. Present blocking permission prompts, secondary details, and optional inspectors as contextual overlays, dialogs, or transient dismissible drawers with keyboard dismissal (`Escape` where safe) and focus restoration. Keep group collapse flags in `pond-desktop` UI state, not `pond-core`.
- **Consequences:** Preserves horizontal space, readability at minimum window size, and Pond's calm minimalist character; requires an overlay/dialog host slot and disciplined focus management in `pond-desktop` (Slice 6+).
- **Reversal / Re-evaluation Conditions:** Concrete, validated user workflows requiring simultaneous side-by-side persistent inspection that overlays or optional drawers cannot serve cleanly.

### ADR-009 — Reusable Component and Widget Architecture

- **Status:** Accepted (UI Architecture Direction — Documentation Specification)
- **Context:** Without explicit boundaries, desktop views accumulate duplicated styling, inconsistent focus/error handling, and widgets tightly coupled to their first page.
- **Options Considered:**
  1. Five-layer unidirectional UI architecture (Tokens/Assets → Shared Primitives → Domain-Contract Widgets → Shared Layouts/Shell → Thin Page Composition Roots) using practical reuse thresholds.
  2. Ad-hoc per-view rendering with copy-pasted components.
  3. Generic plugin/widget registry framework.
- **Decision:** Organize `crates/pond-desktop/` around practical, contract-driven reuse ([ui-architecture.md](ui-architecture.md)): centralized tokens (`theme.rs`) and inline icons (`icons.rs`), shared domain-agnostic primitives (`components.rs` / `components/`), page-decoupled reusable widgets driven by `pond-core` snapshots and callbacks (`widgets/` when extracted), shared two-panel layouts/shell (`shell.rs`), and thin view composition roots (`views/`). Avoid duplicated equivalent UI behavior while avoiding speculative abstractions lacking real reuse or a clear domain contract.
- **Consequences:** Consistent visual quality, keyboard/accessibility behavior, and state coverage across pages without overengineering; keeps `pond-core` GPUI-free and leaves `ADR-001`–`ADR-007` unchanged.
- **Reversal / Re-evaluation Conditions:** None expected for MVP; refine layer boundaries incrementally only when real implementation complexity warrants splitting modules.

---

## 3. Summary: Confirmed vs. Assumed vs. Deferred vs. Unresolved

| Category | Items |
| --- | --- |
| **Confirmed MVP Decisions** | Single-process Rust Core independent of GPUI (`ADR-003`); host-environment execution with no sandbox/Docker in MVP (`ADR-004`); external tool detection/delegation with no duplicate MCP client, no default unrestricted shell runner, no silent install, no silent fallback (`ADR-005`); non-secret config + explicit human consent + honest host-execution framing (`ADR-007`); Linear-inspired two-panel navigation with independently collapsible sidebar groups, no permanent third panel, and contextual overlays/inspectors (`ADR-008`); practical reusable component and page-decoupled widget architecture (`ADR-009`). |
| **Conditional / Open Gates** | GPUI `0.3.0` + `rustc >= 1.100.0` (`ADR-001`: Linux `GO`, Windows 11 & live a11y `BLOCKED`); `AgentEngine` + `GooseAcpAdapter` (`ADR-002`: ACP v1 `initialize` `GO`, live Goose LLM streaming `BLOCKED`, Windows `stdio` `UNTESTED`). |
| **Deferred Capabilities** | Lua scripting/config (`ADR-006`, Spike B); Docker/sandbox execution (preserved in Spike D); custom Pond-owned MCP client (`ADR-005`); runtime Obsidian skill loading; task scheduling & background daemon; Telegram channel; multi-agent orchestration; macOS verification; installer/code-signing distribution. |
| **Unresolved Risks** | Tracked with mitigations and validation methods in [risk-register.md](risk-register.md) (notably host-execution exposure `R-06`, Windows & a11y verification `R-02`, GPUI pre-1.0 churn `R-01`, live LLM ACP behavior `R-04`, and external-tool consent `R-11`). |
