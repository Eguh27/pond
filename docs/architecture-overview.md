# Pond — Architecture Overview

**Status:** Phase 03 — Architecture Consolidation (Revised)

Consolidated boundary architecture derived from [project-brief.md](project-brief.md), [engineering-rules.md](engineering-rules.md), [technical-validation.md](technical-validation.md), and [architecture-decisions.md](architecture-decisions.md).

**Phase 03 Scope Revision (`ADR-004`):** Pond MVP runs in the user's **existing host execution environment** and does **not** implement a sandbox, container manager, or Docker dependency. This supersedes Phase 00's preliminary sandbox candidate (updated in [project-brief.md](project-brief.md)) and Phase 02's optional `DockerSandboxAdapter`. Spike D (`spike/sandbox-lifecycle`, `43d0501`) is preserved intact as historical research. **Omitting a sandbox reduces operational complexity, but provides NO OS-level isolation from the host environment.**

## 1. Consolidated MVP Architectural Boundaries

```mermaid
flowchart TD
    UI["Presentation Layer (GPUI Views & Execution Context)"]
    UIState["UI State (Navigation, Drafts, Pending Approvals)"]
    Core["Application Core (Sessions, Permissions, Orchestration)"]
    Tools["External Tool Registry (Discovery & Capability Metadata)"]
    EngineTrait["AgentEngine Contract (Zero ACP/Goose Types)"]
    Goose["GooseAcpAdapter (goose acp stdio, ACP v1)"]
    Mock["MockEngineAdapter (Explicit Offline / Tests)"]
    Config["Configuration (TOML/JSON, No Secrets)"]
    Data["Persistent Data (Local JSON/JSONL Files)"]
    Host["User Host Environment (No Sandbox Isolation)"]
    Skills["Runtime Skill Loader (Deferred)"]

    UI <--> UIState
    UIState <--> Core
    Core <--> Tools
    Core <--> EngineTrait
    EngineTrait --- Goose
    EngineTrait --- Mock
    Core --> Config
    Core <--> Data
    Tools -.->|"Read-only probe"| Host
    Goose <-->|"Delegated execution & MCP"| Host
    Core -.-> Skills
```

| Component | Responsibility | Why It Exists |
| --- | --- | --- |
| **Presentation layer** | Native GPUI two-panel shell (bounded sidebar with independently collapsible groups + adaptive main content panel; no permanent third panel), contextual overlays/dialogs/optional inspectors, reusable page-decoupled widgets, neutral design tokens, keyboard focus, AccessKit roles, and persistent **execution-context bar** ([ui-architecture.md](ui-architecture.md), `ADR-008`, `ADR-009`). | Standalone native desktop window (`ADR-001`) with visible host-execution state and reusable UI. |
| **UI state** | Active route, sidebar group collapse flags, draft input, scroll position, active overlay/inspector state, transient errors, pending approval dialog state. | Separates high-frequency/ephemeral UI state from domain orchestration. |
| **Application core** | Sessions, turn lifecycle, permission gating, event routing, availability classification. | Pure-Rust, GPUI-independent domain layer testable without opening a window (`ADR-003`). |
| **External tool registry** | Read-only discovery, capability metadata, user-configured integration/MCP list, missing-dependency diagnostics. | Tracks host and engine integrations cleanly without duplicating tool execution ([tool-integration.md](tool-integration.md), `ADR-005`). |
| **AgentEngine adapter** | Pond-owned contract normalizing engine protocols into Pond events and typed errors. | Isolates Core/UI from ACP SDK churn (`v2.2.0` vs. `v5.10.0`) and Goose specifics (`ADR-002`). |
| **Configuration** | Non-secret declarative local preferences (explicit engine mode, paths, workspace `cwd`, enabled integrations). | Explicit defaults with zero plaintext API keys or tokens (`ADR-007`). |
| **Persistent data** | Local structured JSON/JSONL session transcripts and metadata. | Restart continuity without a database server (`ADR-003`). |
| **Runtime skill loading** *(deferred)* | Future read-only loader referencing external user-configured skill directories. | Keeps Obsidian/user folders as source of truth without copying skills. |
| **Development-only skills** | External Obsidian catalog mapped in [skill-map.md](skill-map.md). | Guides contributors and coding agents only — **never** bundled or required at runtime. |

## 2. Engine-Independent Adapter Boundary

Pond Core interacts with any agent engine through one small contract verified in Spike C (`spike/agent-adapter`, `4913533`). Zero ACP SDK or Goose types cross above the adapter. *Slice 4 note:* The synchronous `AgentAdapter` trait, `MockAdapter`, and `SessionCoordinator` are implemented in `pond-core` ([agent-adapter.md](agent-adapter.md)); live `GooseAcpAdapter` subprocess/ACP integration remains deferred to Slice 5. Planned conceptual contract:

- **Commands (Core → Adapter):**
  - `probe_availability()` → checks binary presence and ACP `initialize` health/version separately from provider readiness.
  - `start_session(workspace_dir, approved_mcp_servers)` → returns opaque `SessionId`; classifies missing `GOOSE_PROVIDER` as `NotConfigured` rather than a crash.
  - `send_prompt(session_id, content)` → starts non-blocking turn execution.
  - `cancel(session_id)` → interrupts active turn with bounded cleanup.
  - `respond_permission(request_id, decision)` → sends explicit human `AllowOnce` or `Deny`.
- **Events (Adapter → Core):**
  - `StatusChanged` (`disconnected`, `starting`, `ready`, `busy`, `unavailable`, `not_configured`)
  - `TextChunk`, `ThoughtChunk`
  - `ToolActivity` (`started`, `updated`, `finished`, `failed`)
  - `PermissionRequested` (`id`, `tool_name`, `origin`, `inputs`, `execution_context`)
  - `Completed`, `Failed` (typed error with bounded sanitized `stderr` tail)

`GooseAcpAdapter` maps these to ACP v1 (`initialize`, `session/new`, `session/load`, `session/prompt`, `session/cancel`, `session/update`, `requestPermission`) over `stdio` with `GOOSE_DISABLE_KEYRING=1` when Pond manages credentials via environment variables or headless sessions. Handler callbacks that perform async I/O or wait on permissions must spawn onto the executor (`cx.spawn`) rather than blocking inside the JSON-RPC dispatcher loop. `MockEngineAdapter` implements the exact same trait for deterministic offline tests and explicit mock-mode demos.

## 3. Structural Evaluations & Explicit Rejections

| Design Question | MVP Decision | Rejected / Excluded Alternative | Rationale |
| --- | --- | --- | --- |
| Process model | **Single Pond process** (UI thread + background async tasks; child process only for external engine). | Multi-process daemon/client split. | Avoids premature IPC versioning and daemon lifecycle overhead (`ADR-003`). |
| Desktop ↔ Core communication | **In-process typed async channels.** | Local socket / HTTP / gRPC IPC. | Simpler, zero network exposure, lower latency (`ADR-003`). |
| Local persistence | **Local TOML/JSON/JSONL files.** | SQLite / external DB. | Human-inspectable with zero migration tooling for MVP scale (`ADR-003`). |
| Execution environment | **User's existing host environment** with visible context and human consent. | Docker / sandbox manager in MVP. | Excluded from MVP by user decision (`ADR-004`); Spike D preserved as historical research. **No OS-level isolation.** |
| Tool / MCP execution | **Delegate to active engine**; Pond handles discovery, metadata, and consent. | Duplicate Pond MCP client or default generic shell executor. | Avoids duplicated transport code and reduces host risk (`ADR-005`). |
| Missing tools / fallback | **Actionable missing-dependency error.** | Silent installation or silent fallback to Mock mode. | Preserves transparency and user control (`ADR-005`, `ADR-007`). |
| Embedded scripting | **None for MVP** (pure Rust + declarative config). | Lua UI declarations or MVP Lua runtime. | Deferred pending concrete post-MVP demand (`ADR-006`, Spike B). |
| Background service | **Rejected for MVP.** | OS daemon / tray agent service. | Revisit only when scheduling or headless channels enter scope. |
| Separate web server | **Rejected.** | Local HTTP server + WebView/browser. | Conflicts with standalone native desktop goal (`ADR-001`). |

## 4. Architecture Decision Records Index

All formal ADRs live in [architecture-decisions.md](architecture-decisions.md) as the single source of truth (replacing Phase 02's inline records):

| ADR | Topic | Status |
| --- | --- | --- |
| **ADR-001** | Native UI and GPUI adoption | Confirmed direction — Conditional (Windows 11 & live a11y open) |
| **ADR-002** | Engine-independent ACP agent adapter | Confirmed direction — Conditional (live LLM streaming & Windows `stdio` open) |
| **ADR-003** | Application state ownership and orchestration | Accepted (MVP baseline) |
| **ADR-004** | Execution environment — existing user environment, sandbox excluded from MVP | Accepted (revises Phase 00/02 sandbox candidate) |
| **ADR-005** | External tool integration and tool-calling responsibility boundaries | Accepted (MVP boundary) |
| **ADR-006** | Lua scripting and UI integration deferred | Deferred (post-MVP candidate; Lua UI widgets rejected for MVP) |
| **ADR-007** | Configuration and permission boundaries | Accepted (MVP baseline) |
| **ADR-008** | Linear-inspired two-panel navigation and contextual overlays | Accepted (UI architecture direction; no permanent third panel) |
| **ADR-009** | Reusable component and widget architecture | Accepted (UI architecture direction; practical reuse) |
