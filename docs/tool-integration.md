# Pond — External Tool Integration Boundaries

**Status:** Phase 03 — Architecture Consolidation (Revised)

Defines how Pond discovers, registers, configures, gates, and reports external tools while running directly in the user's existing host environment (`ADR-004`, `ADR-005`, `ADR-007`).

**Core boundary:** Pond detects and orchestrates supported external tools and delegates tool/MCP execution to the active agent engine. Pond does **not** bundle unnecessary runtimes, does **not** duplicate an agent engine's tool-calling or MCP client logic, and does **not** provide a generic shell executor or unrestricted command runner as a default capability.

```mermaid
flowchart TD
    UI["Pond UI (Execution Context & Approval Prompts)"]
    Core["Pond Core (Tool Registry, Config & Permission Gate)"]
    Adapter["AgentEngine Adapter (ACP v1 / MockEngine)"]
    Engine["Active Engine (e.g., goose acp: Engine Tools + MCP Client)"]
    Host["User Host Environment (Existing Executables & Configured Integrations)"]

    UI <-->|"Context, Tool Metadata, Approve/Deny"| Core
    Core <-->|"Normalized Events & Permission Decisions"| Adapter
    Adapter <-->|"stdio JSON-RPC 2.0"| Engine
    Core -.->|"Read-only discovery & --version probe"| Host
    Engine <-->|"Delegated tool & MCP execution"| Host
```

---

## 1. Tool Discovery and Availability Detection

- Discovery is **read-only and non-mutating**: it inspects explicit user-configured paths first, then documented user locations (e.g., `~/.local/bin/goose`), then `PATH`.
- Availability checks run off the UI thread with a short bounded timeout (e.g., executing `<binary> --version` only for recognized integrations).
- Probing must **never** modify host configuration, create background services, or download missing binaries.
- For ACP-capable engines like Goose, **binary availability** (`probe_availability()` via `--version` / `initialize`) is reported separately from **provider readiness** (`session/new` verifying configured provider/model).

## 2. Tool Registration and Capability Metadata

Pond Core maintains a lightweight, declarative registry describing every known integration — separate from engine execution internals:

| Field | Purpose |
| --- | --- |
| `ToolId` | Stable Pond identifier (opaque string, independent of engine wire names). |
| `display_name` | Human-readable name shown in Overview, Settings, and approval prompts. |
| `origin` | `SystemExecutable`, `AgentProvided`, or `UserConfigured`. |
| `status` | `Available(version)`, `Missing`, `Misconfigured(reason)`, or `Disabled`. |
| `capabilities` | Concise summary of declared actions (read, write, network, external RPC). |
| `approval_class` | `ReadOnlyInfo` or `RequiresApproval` (default for mutating/external actions). |

- Capability metadata and upstream tool annotations are **descriptive only** and must not be treated as a security guarantee (aligned with MCP spec `2026-07-28`).

## 3. Existing System Executables

- Pond probes and launches only **explicitly supported integrations** (initially the configured agent engine binary such as `goose`) and explicitly registered user integrations.
- Process invocation uses **structured argument arrays** (fixed subcommands and typed flags), never interpolated shell strings (`sh -c`, `cmd /C`).
- **No default generic shell executor:** Pond MVP does not expose an unrestricted "run arbitrary command" tool of its own. Command execution requested during agent turns remains owned by the active engine and subject to its mode plus Pond's surfaced permission prompts.

## 4. Agent-Provided Tools

- Tools built into or managed by the active engine (e.g., Goose built-in extensions) remain **owned and executed by that engine**.
- Pond does not re-implement engine file, git, web, or shell tools.
- Over the `AgentEngine` contract, Pond receives normalized `ToolActivity` updates (`started`, `updated`, `finished`, `failed`) and `PermissionRequested` callbacks so execution stays visible and controllable in the native UI.

## 5. MCP Responsibility Ownership

- **Pond acts as the Host policy and visibility layer:** it reads user-configured MCP entries, displays their enabled state and origin, passes explicitly approved `mcpServers` entries to the engine via ACP `session/new`, and surfaces consent prompts.
- **The active agent engine acts as the MCP Client** for MVP (e.g., Goose's built-in MCP client over `stdio` or Streamable HTTP).
- Pond does **not** implement a duplicate MCP client in MVP. Revisit a Pond-owned MCP client only if a future non-MCP engine requires it or Pond needs engine-independent tool interception.

## 6. User-Configured Integrations

- Users declare optional integrations in Pond's non-secret local config (label, enabled flag, executable path or MCP endpoint, explicit args, non-secret env var names).
- **Secrets stay out of Pond config:** API keys and tokens are read from environment variables or the OS keyring only, never stored plaintext in config files or logged.
- Disabled integrations are neither launched nor passed into engine sessions.

## 7. Missing Dependencies and Installation Responsibility

- Installing, updating, and configuring external tools (`goose`, LLM provider accounts/keys, MCP servers, language runtimes) is **strictly the user's responsibility**.
- When a required binary or provider configuration is missing, Pond displays an actionable diagnostic state (what is missing, where it was checked, and manual setup reference).
- **No silent installation:** Pond never runs package managers, curl-pipe scripts, or downloads binaries automatically.
- **No silent fallback:** If a user selects live `Goose` and it is missing or unconfigured, Pond stays in an explicit error/unavailable state rather than silently switching to `MockEngineAdapter` or another execution mechanism.

## 8. Permission Requests

- Sensitive, mutating, or external tool invocations surfaced by the adapter require an explicit human decision (`Approve` / `Deny`) before Pond sends a reply (`AllowOnce` / `Deny`).
- Each prompt displays:
  - Tool name and `origin`.
  - Raw inputs / target arguments (truncated safely only with an option to inspect; never silently hiding destructive parameters).
  - Active execution context (`cwd`, active engine, host-environment indicator).
- No autonomous unrestricted execution and no silent auto-approval default in MVP.
- **Honest security boundary:** Application-level permission prompts are **user-consent controls, NOT OS-level sandboxing or kernel isolation**. Because Pond MVP executes in the user's host environment (`ADR-004`), an approved action or an engine running outside Pond's prompt gate acts with the user's host OS privileges.

## 9. Failure Handling

All tool and integration failures map to typed, non-crashing Pond errors rather than panics or raw stack dumps:

| Error Class | Meaning | Required Behavior |
| --- | --- | --- |
| `NotFound` | Configured or expected binary missing from host. | Show actionable missing-dependency notice with manual install guidance. |
| `NotConfigured` | Binary present, required provider/model/setting absent (e.g., `GOOSE_PROVIDER`). | Distinguish cleanly from engine crash; direct user to configuration step. |
| `PermissionDenied` | User denied prompt or host OS rejected access. | Surface clean cancellation/denial without retrying silently. |
| `Timeout` | Probe, startup, or tool call exceeded bounded wait. | Abort/terminate bounded wait and report timeout clearly. |
| `ProcessExited` | Subprocess exited unexpectedly (e.g., nonzero status). | Report exit code + bounded sanitized `stderr` tail; verify no orphan child. |
| `ProtocolError` | Malformed or incompatible RPC message. | Reset session state cleanly; avoid crashing UI. |

## 10. Execution Context Visibility

Before and during every session, the UI must keep the live execution context visible — never hidden behind menus or ambiguous badges:

- **Active engine & mode:** e.g., `Mock Engine (Offline Synthetic)` vs. `Goose 1.64.0 (Live ACP)`.
- **Working directory (`cwd`):** Exact absolute host path passed to `session/new`.
- **Active integrations:** Count/names of configured MCP servers or external tools passed into the session.
- **Host execution notice:** Explicit persistent indicator stating that actions run directly in the **user's host environment (no sandbox isolation)**.
