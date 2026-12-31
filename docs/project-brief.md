# Pond — Project Brief

**Status:** Phase 00 — Repository Foundation & Project Brief (**Preliminary**)

This document defines the initial scope, product philosophy, preliminary architecture, platform targets, engineering principles, and open risks for Pond. Architecture and technology choices listed here are preliminary and remain subject to validation before implementation.

## 1. Project Identity

- **Project Name:** Pond
- **Short Description:** A standalone native desktop AI agent workspace for orchestrating agents, tools, skills, tasks, automation, and isolated execution environments through a unified interface.
- **Product Vision:** Deliver a standalone native desktop application (opening its own window, without requiring a browser) with a minimalist, modern, intentional interface, explicit human-controlled permissions, visible execution, and replaceable underlying execution engines. Pond is **not** intended to be a graphical wrapper around Goose; Goose is an initial candidate execution engine behind an adapter boundary.
- **Problem Statement:** AI agent workflows are commonly fragmented across CLI tools, browser tabs, scattered notes and skill files, ad-hoc automation scripts, and manual container setups. This fragmentation makes execution hard to observe, hard to control safely, and tightly coupled to a single agent engine.
- **Intended Users:** Developers, technical operators, and power users who run local or hybrid AI agent workflows and want native desktop ergonomics, explicit permission boundaries, isolated execution environments, and portable, reusable capabilities.

## 2. Product Philosophy

- **One unified workspace:** Manage agent conversations, tasks, schedules, tools, skills, and execution environments from a single desktop interface.
- **Modular agent orchestration:** Keep orchestration boundaries clear so capabilities can be validated and evolved incrementally without monolithic coupling.
- **Engine independence:** Isolate agent runtimes behind an adapter contract so engines remain replaceable.
- **Native-first experience:** Prioritize a standalone native window, responsive interaction, and resource efficiency over browser-based shells.
- **Reusable capabilities:** Reuse existing sources of truth (such as the user's Obsidian vault skill collections) instead of duplicating them into Pond-specific copies.
- **Human-controlled permissions:** Require explicit boundaries and user approval for sensitive actions, tool access, and external integrations.
- **Transparent execution:** Surface execution progress, tool usage, state transitions, and failures clearly rather than hiding agent behavior.
- **Minimal operational complexity:** Prefer simple, explicit components and justified dependencies over heavyweight infrastructure.

## 3. Functional Scope — MVP (Candidate Scope)

The items below are **candidate MVP capabilities** intended for progressive, verifiable milestones — not a requirement to implement everything at once.

- Native desktop application shell opening a standalone window.
- Agent engine adapter defining a replaceable execution boundary.
- Basic chat and task workspace.
- Execution progress visibility (status, steps, tool calls, outputs, errors).
- Existing skill loading from established external sources without duplicating them.
- Basic MCP integration for external tools.
- Isolated execution environment with explicit lifecycle management.
- Basic task scheduling.
- Initial Telegram channel integration.
- Basic persistent session and task state.
- Essential configuration and setup.

## 4. Out of Scope (Deferred)

The following capabilities are explicitly deferred beyond the initial release:

- Full visual workflow builder.
- Plugin marketplace.
- Advanced multi-agent coordination.
- Remote web dashboard.
- Complex autonomous self-modification.
- Additional messaging channels beyond the initial Telegram integration.

## 5. Preliminary Architecture

**Status:** Preliminary / Proposed — Not Finalized.

Pond separates presentation, core orchestration, and external integrations so core behavior stays independent of any single UI toolkit, engine, runtime, or messaging provider.

- **Pond Desktop:** Standalone native application shell responsible for windowing, layout, user interaction, rendering execution state, and any optional scripting or configuration surface. Contains no core orchestration logic.
- **Pond Core:** Central domain layer handling sessions, tasks, scheduling, permission gating, lifecycle coordination, and execution events. Designed to be tested independently of the desktop UI.
- **Agent Engine Adapters:** Replaceable boundary translating between Pond Core and concrete agent engines. Goose is the initial candidate engine.
- **Sandbox Runtime:** Manages isolated execution environments (creation, execution, cleanup, resource/access boundaries). Docker is the initial candidate pending validation.
- **Skills and Knowledge:** Read/reference layer consuming existing skill and knowledge sources (such as the user's Obsidian vault `webdev` and `appdev` collections) without duplicating them into the repository.
- **MCP and External Tools:** Connects to external tools via MCP while routing tool invocations through explicit permission checks.
- **Messaging Channel Adapters:** Bridges external messaging platforms with Pond Core. Telegram is the initial candidate channel.
- **Persistent State:** Local storage for sessions, tasks, schedules, execution history, and essential configuration. The storage mechanism is not yet chosen.

```mermaid
flowchart TD
    Desktop["Pond Desktop (Native Shell)"]
    Core["Pond Core (Orchestration, Permissions, Scheduling)"]
    Engine["Agent Engine Adapters (e.g., Goose)"]
    Sandbox["Sandbox Runtime (e.g., Docker)"]
    Skills["Skills & Knowledge (Obsidian Vault)"]
    MCP["MCP & External Tools"]
    Channels["Messaging Channel Adapters (e.g., Telegram)"]
    State["Persistent State (Local Storage)"]

    Desktop <--> Core
    Core <--> Engine
    Core <--> Sandbox
    Core --> Skills
    Core <--> MCP
    Core <--> Channels
    Core <--> State
```

### Preliminary Technology Direction

No technology listed below is treated as unconditionally locked in prior to validation.

| Concern | Candidate | Status |
| --- | --- | --- |
| UI framework | GPUI | **Proposed / Requires Validation** |
| UI scripting / configuration layer | Lua | **Proposed / Requires Validation** |
| Initial agent engine | Goose | **Proposed / Requires Validation** |
| Sandbox runtime | Docker | **Proposed / Requires Validation** |
| Skill and knowledge source | Existing Obsidian vault (`webdev`, `appdev`) | **Proposed — Audit in Phase 01** |
| External tool integration | MCP | **Proposed / Requires Validation** |
| Initial messaging channel | Telegram | **Proposed / Requires Validation** |
| Feature development isolation | Git worktrees | **Proposed — Repository not yet Git-initialized** |
| Persistent state backend | TBD | **Open Decision** |
| Desktop-to-Core process model (in-process vs. local daemon/IPC) | TBD | **Open Decision** |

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
- **Security-conscious permissions:** Enforce explicit boundaries around filesystem, sandbox, MCP tools, and messaging channels.
- **Maintainability over cleverness:** Favor straightforward, readable designs over clever indirection.
- **Measurable performance rather than assumed performance:** Base performance claims on actual measurements once runnable code exists.

## 8. Constraints, Risks, Assumptions, and Open Questions

### Verified Facts (Phase 00)

- The workspace directory (`/mnt/shared/Project/agent/pond`) was empty prior to Phase 00.
- No Git repository is initialized in the workspace.
- The user's Obsidian vault is not located inside the workspace; existing `webdev` and `appdev` skills were not read, modified, or duplicated in Phase 00.

### Key Risks Requiring Validation

- **GPUI maturity and API stability:** Potential breaking API changes, ecosystem gaps, and uneven platform support across Windows and Linux.
- **Lua integration feasibility:** Embedding complexity, runtime safety, debugging ergonomics, and whether Lua adds real value over simpler configuration for MVP.
- **Native cross-platform differences:** Windowing, rendering, filesystem paths, notifications, tray/background behavior, and permissions differ across Windows, Linux, and macOS.
- **Packaging complexity:** Distributing a native binary alongside optional runtime dependencies (engine binaries, sandbox runtime requirements, config assets).
- **Sandbox lifecycle management:** Container startup/teardown reliability, orphaned resources, volume mounting, permissions, and handling environments where Docker is unavailable or unstarted.
- **Engine compatibility:** Upstream changes in Goose (CLI, RPC, or library interfaces), streaming progress events, cancellation semantics, and error reporting.
- **Background service behavior:** How task scheduling and Telegram listening behave when the desktop window is closed or the host sleeps.
- **Integration permission boundaries:** Preventing unintended host access through MCP tools, skills, sandbox mounts, or remote Telegram commands.
- **Potential overengineering:** Premature multi-process architecture, excessive scripting layers, or speculative plugin systems slowing down MVP validation.

### Architectural Assumptions

- Initial MVP targets a single-user, local-first desktop workflow.
- Existing Obsidian vault skill collections (`webdev`, `appdev`) can be referenced or parsed without duplicating them inside Pond.
- A native desktop UI can communicate cleanly with Pond Core without blocking interaction during long-running agent runs.
- Where isolated execution is required, users have a supported sandbox runtime installed and available (to be confirmed during validation).

### Open Questions (Intentionally Left Open)

- Should Pond Core run in-process with Pond Desktop or as a separate local background daemon/service over IPC (especially for scheduling and Telegram when the UI is closed)?
- Is GPUI ready for practical Windows and Linux development for Pond's MVP UI requirements?
- Is Lua necessary for MVP configuration/UI scripting, or should it be deferred behind plain declarative config?
- What integration interface will the initial Goose adapter use (CLI, RPC, or direct library)?
- Is Docker the right initial sandbox runtime, or should an alternative/lighter isolation strategy be considered?
- What local persistence backend fits MVP needs with minimal operational complexity?
- What authentication, allowlisting, and approval flow will govern Telegram commands?
- When should Git be initialized for this repository, and what branch/worktree conventions will be used?

## 9. Success Criteria

Observable milestone criteria for future phases (no unmeasured benchmark numbers):

- The native desktop application launches in its own standalone window.
- Pond Desktop communicates reliably with Pond Core across a defined boundary.
- Agent execution progress, outputs, and failures are visible in the workspace.
- Agent engine implementations remain replaceable behind the adapter boundary.
- Execution environments run isolated from the host with predictable creation and cleanup.
- Pond Core functionality can be tested independently of the desktop UI.
- Builds and basic execution are verified on target platforms (Windows and Linux first; macOS separately).
