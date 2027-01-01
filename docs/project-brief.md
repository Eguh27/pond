# Pond — Project Brief

**Status:** Phase 03 — Revised Project Brief (Updated from Phase 00 Preliminary Scope)

This document defines the scope, product philosophy, architectural direction, platform targets, engineering principles, and open risks for Pond. Phase 03 consolidated architecture decisions in [architecture-decisions.md](architecture-decisions.md) supersede Phase 00's preliminary sandbox/Docker MVP candidate while preserving historical context. Technology candidates marked `CONDITIONAL GO`, `DEFER`, `BLOCKED`, or `UNTESTED` are not yet confirmed production capabilities.

## 1. Project Identity

- **Project Name:** Pond
- **Short Description:** A standalone native desktop AI agent workspace for orchestrating agents, external tools, skills, and tasks through a unified interface in the user's existing execution environment.
- **Product Vision:** Deliver a standalone native desktop application (opening its own window, without requiring a browser) with a minimalist, modern, intentional interface, explicit human-controlled permissions, visible execution, and replaceable underlying execution engines. Pond is **not** intended to be a graphical wrapper around Goose; Goose is an initial candidate execution engine behind an adapter boundary.
- **Problem Statement:** AI agent workflows are commonly fragmented across CLI tools, browser tabs, scattered notes and skill files, and ad-hoc automation scripts. This fragmentation makes execution hard to observe, hard to control safely, and tightly coupled to a single agent engine.
- **Intended Users:** Developers, technical operators, and power users who run local or hybrid AI agent workflows and want native desktop ergonomics, explicit permission boundaries, transparent execution context, and portable, reusable capabilities.

## 2. Product Philosophy

- **One unified workspace:** Manage agent conversations, tasks, tools, and configuration from a single desktop interface (with scheduling, runtime skills, and messaging channels deferred beyond the initial MVP).
- **Modular agent orchestration:** Keep orchestration boundaries clear so capabilities can be validated and evolved incrementally without monolithic coupling.
- **Engine independence:** Isolate agent runtimes behind an adapter contract so engines remain replaceable.
- **Native-first experience:** Prioritize a standalone native window, responsive interaction, and resource efficiency over browser-based shells.
- **Reusable capabilities:** Reuse existing sources of truth (such as the user's Obsidian vault skill collections) instead of duplicating them into Pond-specific copies, and design shared UI primitives and widgets for practical reuse across views without premature abstraction ([ui-architecture.md](ui-architecture.md), `ADR-009`).
- **Focused two-panel workspace:** Use a Linear-inspired two-panel interface (left sidebar with independently collapsible navigation groups + adaptive main content panel; no permanent third panel), surfacing additional detail via contextual overlays, dialogs, or optional dismissible inspectors (`ADR-008`).
- **Human-controlled permissions:** Require explicit boundaries and user approval for sensitive actions, tool access, and external integrations. **Application-level permissions are user-consent controls and do not constitute OS-level isolation.**
- **Transparent execution:** Surface execution progress, tool usage, state transitions, and failures clearly rather than hiding agent behavior.
- **Minimal operational complexity:** Prefer simple, explicit components and justified dependencies over heavyweight infrastructure.

## 3. Functional Scope — MVP (Candidate Scope)

The items below reflect the **revised Phase 03 MVP direction** intended for progressive, verifiable milestones — not a claim that implementation is complete.

- Standalone native desktop application shell (Rust + GPUI — `CONDITIONAL GO`, Windows 11 & live accessibility open).
- Engine-independent agent integration (ACP adapter initially targeting Goose + offline `MockEngineAdapter` — `CONDITIONAL GO`, live LLM streaming & Windows `stdio` open).
- Basic chat/conversation and task workspace with visible execution context.
- Execution progress visibility (status, steps, tool activity, outputs, typed errors).
- **Existing user execution environment** — **no sandbox, container manager, or Docker in MVP** (`ADR-004`; Spike D preserved as historical research).
- **External tools independently installed and managed by the user:** Pond detects, registers, configures, and delegates tool/MCP execution to the active engine without duplicating an MCP client, without a default generic/unrestricted shell executor, and without silent installs or silent fallbacks ([tool-integration.md](tool-integration.md), `ADR-005`).
- Explicit human permission prompts and visible execution context (**application-level permissions do not constitute OS-level isolation**, `ADR-007`).
- Basic persistent session state and non-secret local configuration (no mandatory background daemon or web server for MVP, `ADR-003`).

*Phase 00 note:* Runtime Obsidian skill loading, task scheduling, and Telegram channel integration remain deferred beyond the initial MVP vertical slice.

## 4. Out of Scope (Deferred or Excluded from MVP)

The following capabilities are explicitly excluded from or deferred beyond the initial release:

- Sandbox, container manager, or Docker execution environments (**excluded from MVP** per `ADR-004`; Spike D preserved as historical research).
- Embedded Lua scripting and Lua-driven UI layers (**deferred** per `ADR-006`, Spike B).
- Mandatory background daemon / OS service or local web server for MVP (`ADR-003`).
- Custom Pond-owned MCP client and default generic/unrestricted shell executor (`ADR-005`).
- Runtime skill loading from Obsidian vaults, task scheduling, and Telegram channel integration.
- Full visual workflow builder.
- Plugin marketplace.
- Advanced multi-agent coordination.
- Remote web dashboard.
- Complex autonomous self-modification.
- Additional messaging channels beyond any future initial integration.

## 5. Architecture Direction

**Status:** Phase 03 Consolidated — see [architecture-overview.md](architecture-overview.md) and [architecture-decisions.md](architecture-decisions.md) for full details and open conditions.

Pond separates presentation, core orchestration, and external integrations so core behavior stays independent of any single UI toolkit, engine, or tool provider.

- **Pond Desktop:** Standalone native two-panel application shell (`ADR-001`, `ADR-008`, `ADR-009`, [ui-architecture.md](ui-architecture.md)) responsible for windowing, collapsible sidebar navigation groups, adaptive main content panel, contextual overlays/dialogs/optional inspectors (no permanent third panel), reusable page-decoupled widgets, execution-context display, permission prompts, and rendering execution state. Contains no core orchestration logic.
- **Pond Core:** Single-process, GPUI-independent domain layer handling sessions, permission gating, lifecycle coordination, tool registry state, and execution events. Designed to be tested independently of the desktop UI.
- **Agent Engine Adapters:** Replaceable boundary translating between Pond Core and concrete agent engines (`GooseAcpAdapter` candidate and offline `MockEngineAdapter`).
- **External Tool Registry:** Read-only discovery, capability metadata, and user-configured integration/MCP visibility without duplicating tool execution ([tool-integration.md](tool-integration.md)).
- **User Host Environment (No Sandbox Isolation):** Execution runs directly in the user's existing environment; **no sandbox runtime or Docker manager is included in MVP** (Spike D is preserved separately as historical research).
- **Skills and Knowledge:** Obsidian vault audited in Phase 01 as dev-only contributor guidance ([skill-map.md](skill-map.md)). Runtime skill loading is deferred.
- **Messaging Channel Adapters:** Deferred beyond MVP (Telegram remains a future candidate).
- **Persistent State:** Non-secret local TOML/JSON configuration and JSON/JSONL session records (`ADR-003`).

```mermaid
flowchart TD
    Desktop["Pond Desktop (Native Shell & Execution Context)"]
    Core["Pond Core (Orchestration, Sessions, Permissions)"]
    Tools["External Tool Registry (Discovery & Metadata)"]
    Engine["Agent Engine Adapters (ACP / Goose, MockEngine)"]
    Host["User Host Environment (No Sandbox Isolation)"]
    State["Persistent State (Local Non-Secret Files)"]

    Desktop <--> Core
    Core <--> Tools
    Core <--> Engine
    Tools -.->|"Read-only probe"| Host
    Engine <-->|"Delegated tools & MCP"| Host
    Core <--> State
```

### Technology Direction (Post-Spikes A–D)

No `CONDITIONAL GO`, `DEFER`, `BLOCKED`, or `UNTESTED` item below is treated as a confirmed production capability.

| Concern | Candidate / Choice | Phase 03 Status |
| --- | --- | --- |
| UI framework | Rust + GPUI (`gpui 0.3.0`) | **Conditional Go (`ADR-001` — Linux verified; Windows 11 & live a11y `BLOCKED`)** |
| Scripting / UI layer | Lua (`mlua 0.12.3`) | **Deferred (`ADR-006` — Spike B; Lua UI rejected for MVP)** |
| Initial agent engine | Goose via ACP (`goose acp`) | **Conditional Go (`ADR-002` — live `initialize` & synthetic ACP verified; live LLM streaming `BLOCKED`, Windows `stdio` `UNTESTED`)** |
| Sandbox runtime | Docker | **Excluded from MVP (`ADR-004` — Spike D preserved as historical research)** |
| External tool integration & MCP | Host policy/metadata in Pond; engine-owned MCP client | **Accepted MVP Boundary (`ADR-005`; user-installed tools)** |
| Persistent state backend | Local non-secret TOML/JSON/JSONL files | **Accepted MVP Baseline (`ADR-003`)** |
| Process model | Single Pond process, in-process channels; no mandatory daemon or web server | **Accepted MVP Baseline (`ADR-003`)** |
| Skill and knowledge source | Existing Obsidian vault (`appdev`, `webdev`) | **Audited in Phase 01 ([skill-map.md](skill-map.md); dev-only; runtime loading deferred)** |
| Initial messaging channel | Telegram | **Deferred (post-MVP)** |
| Feature development isolation | Git branches / worktrees | **Active ([engineering-rules.md](engineering-rules.md))** |

## 6. Platform Targets

No platform support is claimed until builds and runtime behavior are tested on each target.

- **Windows:** Initial practical validation target (unverified).
- **Linux:** Initial practical validation target (unverified).
- **macOS:** Compatibility target requiring separate verification (unverified).

## 7. Engineering Principles

- **Separation of concerns:** Keep UI, core domain logic, adapters, runtime isolation, and persistence distinct.
- **Code reuse:** Reuse existing libraries, tools, skills, and patterns before writing new code.
- **Minimal justified dependencies:** Add frameworks, runtimes, databases, or crates/packages only with a documented technical reason.
- **No unnecessary duplication:** Maintain a single source of truth for code, configuration, and skills.
- **No speculative abstraction:** Introduce abstractions to support real boundaries (e.g., engine adapters), not hypothetical future needs.
- **No dead code:** Do not retain unused files, stubs, or obsolete paths.
- **No placeholder functionality presented as complete:** Clearly distinguish planned or stubbed capabilities from working features.
- **Explicit configuration:** Avoid hidden magic, implicit side effects, or undocumented defaults.
- **Progressive validation:** Prove risky assumptions with small, verifiable milestones before expanding scope.
- **Security-conscious permissions:** Enforce explicit boundaries around host filesystem access, external tools, MCP integrations, and future messaging channels; application-level permission prompts are user-consent controls and do not constitute OS-level isolation.
- **Maintainability over cleverness:** Favor straightforward, readable designs over clever indirection.
- **Measurable performance rather than assumed performance:** Base performance claims on actual measurements once runnable code exists.

## 8. Constraints, Risks, Assumptions, and Open Questions

### Historical Baseline (Phase 00)

- Prior to Phase 00, the workspace was empty with no Git repository. Git (`main`), Phase 01 skill audit, Phase 02 validation, and isolated Spikes A–D have since been completed; see [technical-spikes.md](technical-spikes.md) and [architecture-decisions.md](architecture-decisions.md).

### Key Active Risks & Open Gates

Active risks, mitigations, and validation methods are maintained in [risk-register.md](risk-register.md) (notably host-environment execution without OS-level isolation `R-06`, Windows 11 & live accessibility gaps `R-02`, GPUI pre-1.0 churn & undeclared `rustc 1.100.0` MSRV `R-01`, live Goose LLM streaming `R-04`, and external-tool consent `R-11`).

### Architectural Assumptions

- Initial MVP targets a single-user, local-first desktop workflow in the user's existing execution environment (no mandatory daemon, web server, or sandbox).
- External tools and agent engines are independently installed and managed by the user; Pond provides explicit offline `MockEngineAdapter` mode when live engines are unavailable.
- A native desktop UI can communicate cleanly with Pond Core without blocking interaction during long-running agent runs.

### Remaining Open Questions

- How will GPUI and `goose acp` `stdio` behave on a native Windows 11 MSVC/DirectX 11 host?
- How do live screen readers (AT-SPI2/Orca on Linux, Narrator on Windows) interact with GPUI's AccessKit output?
- How does live `goose acp` streaming, tool approval, and cancellation behave once an LLM provider is configured?
- What post-MVP conditions would justify revisiting Lua configuration (Spike B) or isolated sandboxes (Spike D)?
- What authentication, allowlisting, and approval flow will govern Telegram commands and background scheduling when deferred features enter scope?

## 9. Success Criteria

Observable milestone criteria for future phases (no unmeasured benchmark numbers):

- The native desktop application launches in its own standalone window.
- Pond Desktop communicates reliably with Pond Core across a defined boundary.
- Agent execution progress, outputs, tool activity, and typed failures are visible in the workspace.
- Agent engine implementations remain replaceable behind the adapter boundary.
- Execution context (`cwd`, active engine, host-environment notice) and explicit human permission prompts are visible without claiming OS-level isolation.
- Spawned engine subprocesses terminate cleanly with zero orphan processes.
- Pond Core functionality can be tested independently of the desktop UI.
- Builds and basic execution are verified on target platforms (Windows and Linux first; macOS separately).
