# Pond — Minimal Prototype Specification

**Status:** Phase 02 — Specification Only (**Not Implemented**)

Defines the smallest vertical slice needed to validate Pond's architecture end-to-end once [technical-spikes.md](technical-spikes.md) (Spikes A, C, and D) succeed. This prototype validates architectural boundaries — it is **not** the full MVP described in [project-brief.md](project-brief.md).

## 1. Purpose

Prove that Pond's minimal architecture works cleanly as a standalone native desktop app:

`Presentation (GPUI)` → `UI State` → `Application Core` → `AgentEngine` (`Mock` / `Goose`) + `SandboxAdapter` (`Unavailable` / `Docker`) + `Config` + `Local Session Files`

## 2. Scope Evaluation

Every candidate item was evaluated for architectural validation value before inclusion:

| Candidate Item | Decision | Rationale & Concrete Boundary |
| --- | --- | --- |
| Native application window | **Include** | Directly validates standalone native-first goal, GPUI rendering, resizing, and non-blocking UI loop. |
| Minimal navigation | **Include** | Validates view routing and state preservation across 3 views only: *Overview*, *Conversation*, *Settings*. |
| Workspace overview | **Include** | Surfaces active workspace path, detected engine status, sandbox status, and recent session entry. No charts or telemetry bloat. |
| One conversation surface | **Include** | Validates non-blocking prompt send, streaming text/thought/tool activity, cancel button, and one explicit human `Approve`/`Deny` permission prompt. Single active session at a time. |
| Basic engine status | **Include** | Proves `probe_availability()` cleanly distinguishes *Mock*, *Goose Ready*, *Goose Missing*, and *Misconfigured*. |
| Simple configuration | **Include** | Reads/writes non-secret TOML/JSON config (engine mode: `mock` / `goose`, workspace path, optional Docker toggle). Never stores API keys. |
| Explicit unavailable / error states | **Include** | Essential for honest UX and lecturer demos when Goose, API keys, or Docker are absent. |
| Lua scripting | **Exclude** | Not needed to validate core desktop/engine/sandbox boundaries; revisit only if Spike B succeeds and justifies it. |

## 3. Explicitly Excluded Capabilities

These remain deferred beyond the minimal prototype (longer-term vision stays preserved in [project-brief.md](project-brief.md)):

- Telegram channel integration.
- Task scheduling and background daemon/service execution.
- Multi-agent orchestration.
- Complex memory / retrieval / indexing.
- Advanced MCP server management UI (prototype only surfaces permission prompts for engine-reported tool calls).
- Plugin marketplace.
- Full sandbox management UI (container browser, image builder, shell console).
- Production-grade runtime skill loading from Obsidian vaults.
- Decorative animations, custom chrome flourishes, or marketing/onboarding wizards.

## 4. Required UX & Error States

Aligned with [engineering-rules.md](engineering-rules.md) (keyboard-first navigation, visible focus rings, contrast, honest errors). Live engine cancellation and interactive `Approve`/`Deny` permission handling are **proposed prototype requirements pending Spike C experimental verification**; deterministic offline versions run in `MockEngineAdapter`.

| State | Expected Behavior |
| --- | --- |
| First-run / empty | Overview displays active defaults, engine mode (`Mock` if Goose absent), and primary action to start a conversation. |
| Connecting / loading | Shows explicit engine startup status without freezing navigation or window controls. |
| Streaming response & tool activity | Renders incremental text chunks and compact tool status entries (`started`, `finished`, `failed`). |
| Permission requested | Blocks only that engine request until the user selects `Approve` or `Deny`, displaying tool name and raw inputs. |
| Cancellation | `Cancel` triggers adapter cancellation and transitions predictably back to idle/cancelled state. |
| Mock mode | Visibly labeled as **Mock Engine** so synthetic output is never confused with a live agent. |
| Missing Goose binary | Actionable message explaining Goose was not detected, with option to stay on Mock mode. |
| Provider / API key error | Surfaces classified error clearly without dumping secrets or crashing the window. |
| Docker unavailable | Displays *Sandbox: Unavailable* with detected reason; conversation remains usable in Mock mode or explicitly non-sandboxed engine mode with warning. |

## 5. Offline & Lecturer Demonstration Mode

Evaluators must **not** be assumed to have Goose, LLM API keys, or Docker installed:
- Default fallback boots directly into `MockEngineAdapter` + `UnavailableSandbox`.
- Demonstrates full window launch, navigation, configuration persistence, streaming output, tool permission `Approve`/`Deny`, cancellation, and explicit unavailable-state reporting **fully offline**.
- Selecting live `Goose` or `Docker` activates real adapters only when `probe_availability()` succeeds.

## 6. Architecture Verification & Exit Criteria

The minimal prototype is complete only when all observable criteria pass with fresh verification evidence:

1. **Native launch:** Opens in its own standalone window on Linux and Windows without a browser.
2. **UI-independent Core:** Application Core unit tests (session state, permission decisions, config parsing, mock event flow) pass without launching GPUI.
3. **Engine replaceability:** Switching between `MockEngineAdapter` and `GooseAcpAdapter` requires zero Presentation layer changes.
4. **Non-blocking UI:** Navigation, scrolling, resizing, and `Cancel` remain responsive during active streaming turns.
5. **Graceful degradation:** App launches cleanly and reports honest states when `goose` is absent, provider auth fails, or Docker is stopped.
6. **Clean lifecycle:** Closing the window cleanly terminates any spawned child subprocess or test container (no orphans).
7. **Minimal dependencies:** No Lua runtime, database engine, web server, or copied Obsidian development skills exist in the prototype build.
