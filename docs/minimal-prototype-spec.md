# Pond — Minimal Prototype Specification

**Status:** Phase 03 — Revised Minimal Prototype Specification (Sandbox Excluded)

Defines the smallest vertical slice for Phase 04 ([phase-04-plan.md](phase-04-plan.md)) implementing the consolidated decisions in [architecture-decisions.md](architecture-decisions.md) and tool boundaries in [tool-integration.md](tool-integration.md).

**Revision note:** Per `ADR-004`, Docker, container lifecycle management, and sandboxing are **excluded** from the MVP prototype. Spike D (`spike/sandbox-lifecycle`, `43d0501`) remains preserved as historical research. **Omitting a sandbox reduces complexity but does NOT provide OS-level isolation from the host environment.**

## 1. Purpose

Prove Pond's minimal native architecture end-to-end:

`Presentation (GPUI)` → `UI State` → `Application Core` → `AgentEngine` (`Mock` / `Goose`) + `External Tool Registry` + `Config` + `Local Session Files` *(Host Environment — No Sandbox)*

## 2. Scope Evaluation

| Candidate Item | Decision | Rationale & Concrete Boundary |
| --- | --- | --- |
| Native application window | **Include** | Standalone GPUI window (`ADR-001`) with explicit `WindowOptions.app_id` (fixes Spike A empty Wayland `app_id`), resizing, and non-blocking UI loop. |
| Minimal navigation | **Include** | Linear-inspired two-panel shell (bounded left sidebar with independently collapsible navigation groups + adaptive main content panel; **no permanent third panel**). Organizes the three MVP views (*Overview*, *Conversation*, *Settings*) and preserves state across route changes and group collapse ([ui-architecture.md](ui-architecture.md), `ADR-008`). |
| Workspace & execution context overview | **Include** | Shows active workspace `cwd`, active engine mode/version, detected external tools summary, and explicit **"Host Environment — No Sandbox"** notice. |
| One conversation surface | **Include** | Single active session: non-blocking prompt send, streaming text/thought/tool activity, cancel button, and blocking human `Approve`/`Deny` permission prompt rendered as a contextual overlay/dialog (no permanent third panel). |
| Basic engine status | **Include** | Separates `Mock` (explicitly selected), `Goose Ready` (`initialize` + configured provider), `Goose Missing` (`NotFound`), and `Provider Unconfigured` (`GOOSE_PROVIDER` missing). |
| External tool integration metadata | **Include** | Read-only availability detection for supported executables/user-configured MCP entries, actionable missing-dependency guidance, and pass-through of approved `mcpServers` to ACP `session/new`. |
| Simple configuration | **Include** | Non-secret TOML/JSON config (explicit engine mode, binary path override, workspace `cwd`, enabled integrations). Never stores API keys or tokens. |
| Explicit unavailable / error states | **Include** | Honest UX without silent installs or silent fallbacks (e.g., missing Goose stays an explicit error rather than silently switching to `Mock`). |
| Sandbox / Docker manager | **Exclude** | Excluded from MVP (`ADR-004`). Spike D findings preserved as historical research. |
| Lua scripting | **Exclude** | Deferred (`ADR-006`). Spike B findings preserved as post-MVP candidate. |
| Generic unrestricted shell executor | **Exclude** | Rejected as a default capability (`ADR-005`). Tool execution stays delegated to the active engine. |

## 3. Explicitly Excluded Capabilities

Deferred beyond the minimal prototype:

- Docker, sandbox adapters, container lifecycle, or isolated execution environments (`ADR-004`).
- Lua runtime, Lua config hooks, or Lua UI widgets (`ADR-006`).
- Custom Pond-owned MCP client (`ADR-005`).
- Telegram channel integration.
- Task scheduling and background daemon/service execution.
- Multi-agent orchestration.
- Complex memory / retrieval / indexing.
- Plugin marketplace.
- Production-grade runtime skill loading from Obsidian vaults.
- Decorative animations or onboarding wizards.

## 4. Required UX & Error States

Aligned with [engineering-rules.md](engineering-rules.md) (keyboard-first navigation, visible focus rings, WCAG AA contrast, honest errors). Application-level permission prompts are **user-consent controls, NOT OS-level isolation**.

| State | Expected Behavior |
| --- | --- |
| First-run / empty | Overview displays active defaults, explicit engine selection (`Mock` or `Goose`), `cwd`, detected tool status, and host-execution notice. |
| Connecting / loading | Shows explicit engine startup status without blocking navigation, resizing, or window close. |
| Streaming response & tool activity | Renders incremental text/thought chunks and compact tool activity entries (`started`, `updated`, `finished`, `failed`). |
| Permission requested | Blocks only that request until user clicks `Approve` or `Deny`; displays tool name, origin, raw inputs, `cwd`, and host-environment notice. No auto-approve default. |
| Cancellation | `Cancel` triggers `session/cancel` and transitions cleanly back to idle/cancelled state. |
| Mock mode | Explicitly chosen and visibly labeled **Mock Engine (Offline Synthetic)** so synthetic output is never confused with a live agent. |
| Missing Goose binary | Actionable `NotFound` message listing where Pond checked, with manual install link/guidance and explicit button to switch to Mock mode (no silent fallback, no silent install). |
| Provider / model unconfigured | Actionable `NotConfigured` message distinguishing missing `GOOSE_PROVIDER` / credentials from an engine crash, without exposing secrets. |
| Unexpected process exit | Typed `ProcessExited` message with exit code and bounded sanitized `stderr` tail; UI remains responsive and orphan-free. |

## 5. Offline & Evaluator Demonstration Mode

Evaluators must **not** be assumed to have Goose or LLM API keys installed:
- Selecting `Mock` mode explicitly runs `MockEngineAdapter` fully offline.
- Demonstrates window launch, navigation, config persistence, execution-context visibility, streaming output, tool activity, permission `Approve`/`Deny`, cancellation, and honest error/missing-dependency states.
- Selecting `Goose` mode activates `GooseAcpAdapter` only when `probe_availability()` succeeds; if unavailable, Pond reports the failure explicitly instead of silently falling back.

## 6. Architecture Verification & Exit Criteria

The minimal prototype (Phase 04) is complete when all criteria pass with fresh evidence:

1. **Native launch:** Opens standalone without a browser on Linux (verified in Phase 04) and Windows (open gate until Windows host/VM is available).
2. **UI-independent Core:** Pure-Rust Core unit tests (state, config, tool registry, permission decisions, session lifecycle) pass without GPUI.
3. **Engine replaceability:** Swapping `MockEngineAdapter` ↔ `GooseAcpAdapter` requires zero Presentation layer changes.
4. **Non-blocking UI:** Navigation, resize, scrolling, and `Cancel` remain responsive during streaming turns.
5. **Honest execution boundaries:** Execution context (`cwd`, active engine, non-sandboxed host notice) is always visible; no silent installs, no silent fallbacks, no default unrestricted shell runner.
6. **Clean lifecycle:** Closing the window cleanly terminates any spawned engine child process (zero orphans).
7. **Minimal dependencies:** Zero Docker, Lua, custom MCP client, database, web server, daemon, or copied Obsidian development skills exist in the build.
