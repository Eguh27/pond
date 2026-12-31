# Pond — Architecture Overview

**Status:** Phase 02 — Preliminary Architecture & Decision Records

Minimal boundary architecture derived from [project-brief.md](project-brief.md), [engineering-rules.md](engineering-rules.md), and [technical-validation.md](technical-validation.md). Components are defined by responsibility and interface, not premature implementation details.

## 1. Minimal Architectural Boundaries

```mermaid
flowchart TD
    UI["Presentation Layer (GPUI Views)"]
    UIState["UI State (Navigation, View State)"]
    Core["Application Core (Sessions, Tasks, Permissions)"]
    EngineTrait["Agent Engine Adapter Contract"]
    Goose["GooseAcpAdapter (goose acp stdio)"]
    Mock["MockEngineAdapter (Offline / Tests)"]
    SandboxTrait["Sandbox Adapter Contract"]
    Docker["DockerSandboxAdapter (Optional)"]
    NoSandbox["UnavailableSandbox Fallback"]
    Config["Configuration (TOML/JSON, No Secrets)"]
    Data["Persistent Data (Local JSON/JSONL Files)"]
    Skills["Runtime Skill Loader (Deferred)"]
    DevSkills["Dev-Only Obsidian Skills (Not Runtime)"]

    UI <--> UIState
    UIState <--> Core
    Core <--> EngineTrait
    EngineTrait --- Goose
    EngineTrait --- Mock
    Core <--> SandboxTrait
    SandboxTrait --- Docker
    SandboxTrait --- NoSandbox
    Core --> Config
    Core <--> Data
    Core -.-> Skills
```

| Component | Responsibility | Why It Exists |
| --- | --- | --- |
| **Presentation layer** | Native GPUI views, layout, theme tokens, keyboard focus, AccessKit roles. | Satisfies standalone native desktop requirement with minimal visual noise. |
| **UI state** | Active route/panel, draft input, scroll state, transient errors, pending approval prompts. | Separates high-frequency rendering state from domain orchestration. |
| **Application core** | Sessions, task lifecycle, permission gating, event routing, availability checks. | Keeps domain logic testable independently of GPUI and replaceable across engines. |
| **Agent engine adapter** | Normalized contract translating engine protocols into Pond events. | Prevents Goose (or any future engine) from leaking into Core or UI; enables `MockEngineAdapter`. |
| **Sandbox adapter** | Detects runtime, creates/cleans isolated workspaces, reports unavailability clearly. | Isolates optional Docker lifecycle behind a swappable boundary with safe fallback. |
| **Configuration** | Reads/writes explicit non-secret user preferences (selected engine, workspace path, theme). | Keeps defaults transparent and avoids storing API keys in plain config files. |
| **Persistent data** | Stores session transcripts, task metadata, and minimal history as local structured files. | Enables basic restart continuity without introducing a database server. |
| **Runtime skill loading** *(deferred)* | Future read-only loader referencing user-configured external skill directories. | Preserves Obsidian (or user folders) as source of truth without duplicating skills. |
| **Development-only skills** | External Obsidian `Skills/` catalog mapped in [skill-map.md](skill-map.md). | Guides contributors and coding agents only — **never** linked, bundled, or required at runtime. |

## 2. Engine-Independent Adapter Boundary

Pond Core interacts with any agent engine through one small **proposed** conceptual contract (no Goose types cross this boundary; mappings below are grounded in documented ACP behavior and remain pending experimental verification in Spike C):

- **Commands (Core → Adapter):**
  - `probe_availability()` → reports available/missing/misconfigured + version string if found.
  - `start_session(workspace_dir, mcp_servers)` → returns opaque `SessionId`.
  - `send_prompt(session_id, content)` → begins non-blocking turn execution.
  - `cancel(session_id)` → requests prompt interruption and guarantees bounded cleanup.
  - `respond_permission(request_id, decision)` → returns explicit human approval or denial.
- **Events (Adapter → Core):**
  - `StatusChanged` (disconnected, starting, ready, busy, unavailable)
  - `TextChunk`, `ThoughtChunk`
  - `ToolActivity` (started, updated, finished, failed)
  - `PermissionRequested` (id, summary, inputs)
  - `Completed`, `Failed` (classified error without leaking raw stderr dumps as UI crashes)

For `GooseAcpAdapter`, these map directly to documented ACP methods (`initialize`, `session/new`, `session/load`, `session/prompt`, `session/cancel`), `session/update` notifications, and `requestPermission`. `MockEngineAdapter` emits deterministic synthetic events for offline tests and demos.

## 3. Structural Evaluations & Explicit Rejections

| Design Question | Choice | Rejected Alternative | Rationale |
| --- | --- | --- | --- |
| Process model | **Single Pond process** (UI thread + async/worker tasks; subprocesses only for external engine/Docker). | Multi-process Pond daemon/client split. | Avoids premature IPC versioning, crash synchronization, and packaging complexity before background scheduling exists. |
| Desktop ↔ Core communication | **In-process typed channels** (bounded async/mpsc). | Local socket / HTTP / gRPC IPC. | Simpler, zero network exposure, lower latency; subprocess `stdio` stays encapsulated inside `GooseAcpAdapter`. |
| Local persistence | **Simple local files** (TOML/JSON config, JSON/JSONL session records). | SQLite / embedded DB / external DB. | Human-inspectable, zero schema migration tooling needed for minimal prototype scale. Revisit when queries/indexing demand it. |
| Embedded scripting | **None for prototype** (deferred pending Spike B). | Lua-driven UI declaration layer. | Keeps UI static, type-safe, accessible, and fast to debug. |
| Background service | **Rejected for initial architecture.** | OS daemon / tray agent service. | Only justified once scheduling or headless Telegram listeners enter active implementation. |
| Separate web server | **Rejected.** | Local HTTP UI server + WebView/browser. | Conflicts directly with Pond's native-first standalone window requirement. |

## 4. Architecture Decision Records

### ADR-01 — Rust and GPUI as Candidate Desktop Stack
- **Status:** Proposed (pending Spike A)
- **Context:** Pond requires a standalone native desktop window across Linux and Windows (macOS later) with efficient rendering and keyboard accessibility.
- **Options:** (a) Rust + GPUI; (b) WebView/Electron shell; (c) Other native Rust UI toolkits (evaluated only if Spike A fails).
- **Evidence:** GPUI is standalone Apache-2.0 with Windows DirectX, Linux Vulkan (Wayland/X11), and AccessKit adapters, but remains pre-1.0 with no MSRV guarantee.
- **Decision:** Validate Rust + GPUI first via Spike A. Do not commit permanently before Linux and Windows builds and input responsiveness succeed.
- **Consequences:** Single native binary potential and strong memory safety; exposure to pre-1.0 API churn and system graphics dependencies (Vulkan on Linux).
- **Reversal conditions:** Unresolved Linux/Windows build failures, unacceptable rendering/accessibility defects, or severe API instability blocking minimal UI progress.

### ADR-02 — Lua Scripting Scope
- **Status:** Proposed — Option 3 **Rejected**; Option 2 **Deferred** (pending Spike B)
- **Context:** Lua is a candidate for configuration or UI scripting, introducing runtime complexity and security considerations.
- **Options:** (1) Rust-only + declarative config; (2) Lua for narrow config/behavior hooks; (3) Lua-driven UI declaration layer.
- **Evidence:** `mlua` provides mature bindings, memory limits, `_ENV` restriction, and interrupt hooks, but cannot guarantee host safety if unsafe callbacks are exposed and adds typing/debugging overhead to UI trees.
- **Decision:** Reject Lua-driven UI declarations for the initial prototype / MVP (not prohibited forever). Keep the minimal prototype Rust-only with declarative config. Validate Option 2 only via isolated Spike B after core UI and engine spikes succeed.
- **Consequences:** Faster, safer prototype with fewer dependencies; dynamic user scripting waits until a concrete use case requires it.
- **Reversal conditions:** Clear user workflow requiring programmable runtime hooks that declarative TOML/JSON cannot express.

### ADR-03 — Goose Integration via `goose acp` Subprocess
- **Status:** Proposed (pending Spike C)
- **Context:** Pond must integrate an initial agent engine without turning into a Goose wrapper.
- **Options:** (a) `goose acp` JSON-RPC over `stdio`; (b) `goose run --output-format stream-json`; (c) Linking internal Goose Rust crates directly.
- **Evidence:** Official docs document `goose acp` with streaming updates, session lifecycle, cancellation, and `requestPermission`; `goose run` lacks interactive approvals; direct crate linking tightly couples Pond to Goose internals and build graph.
- **Decision:** Wrap `goose acp` as an external subprocess behind Pond's `AgentEngine` contract, paired with `MockEngineAdapter` for offline execution.
- **Consequences:** Clean engine replaceability and zero compile-time coupling to Goose; requires robust child-process supervision, EOF/crash handling, and external binary discovery.
- **Reversal conditions:** `goose acp` proves unstable across target OSes or lacks required session/cancellation behavior in Spike C.

### ADR-04 — Docker as Optional Sandbox Adapter
- **Status:** Proposed (pending Spike D)
- **Context:** Isolated agent execution is desirable, yet evaluator and user machines may lack Docker or run Windows without Rootless support.
- **Options:** (a) Mandatory Docker requirement; (b) Optional `DockerSandboxAdapter` with explicit unavailable fallback; (c) Bundling a container runtime/VM.
- **Evidence:** Docker provides practical resource/network limits (`--cpus`, `--memory`, `--pids-limit`, `--network none`) and Linux Rootless mode, but shares the host kernel, carries WSL 2/licensing constraints on Windows, and cannot be bundled cleanly.
- **Decision:** Place Docker behind `SandboxAdapter` as an optional capability with `UnavailableSandbox` fallback. Never assume Docker is installed or treat it as a complete security boundary.
- **Consequences:** Reliable offline/demo startup everywhere; reduced isolation when Docker is absent (must be surfaced honestly in UI and require stricter host approval).
- **Reversal conditions:** Future requirement for stronger VM-level isolation or cross-platform rootless sandbox alternative.

### ADR-05 — MCP Role and Avoidance of Duplicate Client
- **Status:** Proposed
- **Context:** Pond plans MCP support for external tools, while Goose already implements MCP client functionality.
- **Options:** (a) Build a Pond-owned MCP client immediately; (b) Treat Pond as the Host policy/consent layer and pass approved `mcpServers` to Goose over ACP.
- **Evidence:** MCP spec (`2026-07-28`) separates Host (consent/policy) from Client (1:1 server connection); Goose ACP `session/new` accepts `mcpServers` directly.
- **Decision:** Defer building a custom MCP client inside Pond. Use Pond for server config transparency and explicit consent prompts.
- **Consequences:** Avoids duplicate JSON-RPC/transport code and conflicting tool states; ties initial MCP transport execution to the active engine adapter.
- **Reversal conditions:** Adoption of an engine lacking MCP client support, or a validated need for Pond-side tool inspection/proxy enforcement independent of engines.

### ADR-06 — Single-Process Core, In-Process Channels, and File Persistence
- **Status:** Proposed
- **Context:** MVP does not yet include background scheduling or Telegram listeners.
- **Options:** (a) Single Pond process + in-process channels + local files; (b) Separate background daemon + IPC + SQLite from day one.
- **Evidence:** No validated requirement yet justifies multi-process IPC, daemon lifecycle management, or relational database dependencies.
- **Decision:** Start with one Pond process (UI + Core on async/worker tasks, external subprocesses only for engine/Docker) and plain TOML/JSON/JSONL files.
- **Consequences:** Minimal operational complexity and straightforward debugging; Core stays modular so a daemon/IPC or database layer can wrap it later when scheduling or Telegram requires running with the UI closed.
- **Reversal conditions:** Beginning implementation of task scheduling, Telegram headless listening, or session volumes where file scanning becomes measurably slow.
