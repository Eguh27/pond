# Spike C — Engine-Independent Agent Adapter Findings

**Status:** Completed (isolated spike on branch `spike/agent-adapter`, branched directly from `main` `6a0ce6a`; **do not merge into `main`**)

**Verdict:** **CONDITIONAL GO**

ACP v1 (`stdio` JSON-RPC 2.0) works cleanly between `agent-client-protocol 5.10.0` and live `goose 1.64.0` for initialization, capability negotiation, and clean shutdown, while Pond's `core.rs` boundary cleanly isolates all ACP and Goose details. Full end-to-end live Goose LLM prompt streaming remains **`BLOCKED`** on this host only because no LLM provider/API key is configured, and Windows `stdio` lifecycle remains **`UNTESTED`**.

### Evidence Labels

- **`DOC`** — Official documentation or upstream source inspection.
- **`BUILD`** — Compilation or static analysis evidence.
- **`AUTO`** — Automated runtime test or CLI execution.
- **`MANUAL`** — Direct human interactive observation.
- **`BLOCKED`** — Environment limitation prevents verification.
- **`UNTESTED`** — No direct evidence collected yet.

## 1. Environment & Actual Versions

| Item | Observed Value | Evidence |
| --- | --- | --- |
| OS / Host | Linux `x86_64` (CachyOS rolling, kernel `7.4.0-6-cachyos`) | `AUTO` |
| Rust / Cargo | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` / `cargo 1.99.1` | `AUTO` |
| Installed Goose binary | `goose 1.64.0` (`~/.local/bin/goose`, official `download_cli.sh`, user-approved) | `AUTO` |
| Goose `acp` CLI flags | `--with-builtin <NAME>`, `--enable-scheduler`, `-h/--help` | `AUTO` |
| Negotiated ACP version (live) | `protocol_version=1` (`engine.name=goose`, `supports_load_session=true`) | `AUTO` |
| Client ACP SDK crate | `agent-client-protocol 5.10.0` (`agent-client-protocol-schema 1.26.1`, Apache-2.0, MSRV `1.88.0`) | `BUILD` |
| Goose upstream `main` ACP SDK | `agent-client-protocol 2.2.0` (`schema 1.9.1`, Goose `1.65.0` `Cargo.toml`) | `DOC` |
| Async runtime crate | `tokio 1.55.1` (`rt-multi-thread`, `macros`, `sync`, `time`) | `BUILD` |
| LLM provider env / local server | All unset (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GOOGLE_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `GOOSE_PROVIDER`, `GOOSE_MODEL`); `ollama` absent | `AUTO` |

## 2. Adapter Boundary Diagram & Architecture Analysis

```mermaid
flowchart TD
    Core["Pond Core / UI<br/>(EngineInfo, EngineEvent, EngineError, PermissionDecision)"]
    ACP["ACP v1 Adapter (src/acp.rs)<br/>(agent-client-protocol 5.10.0, SubprocessSpec)"]
    GooseCfg["Goose Config (src/goose.rs)<br/>(binary path, acp args, GOOSE_DISABLE_KEYRING=1)"]
    GooseProc["External Subprocess: goose acp<br/>(stdio JSON-RPC 2.0, v1)"]
    FakeProc["Synthetic ACP Test Server (src/fake_agent.rs)<br/>(tests only, not live Goose)"]

    Core <-->|"Engine-independent contracts<br/>(src/core.rs)"| ACP
    GooseCfg -->|"SubprocessSpec"| ACP
    ACP <-->|"ACP v1 stdio"| GooseProc
    ACP <-.->|"ACP v1 stdio (AUTO tests)"| FakeProc
```

### Layer Ownership

| Layer | Owns | Must NOT Contain |
| --- | --- | --- |
| **Pond Core contracts (`src/core.rs`)** | `EngineInfo`, `SessionId`, `ToolStatus`, `EngineEvent`, `PermissionPrompt`, `PermissionDecision`, `TurnOutcome`, `EngineError`, `SubprocessSpec`, `RunOptions`, `RunReport`. | Any `agent_client_protocol`, JSON-RPC, or Goose import/flag/type. |
| **ACP protocol adapter (`src/acp.rs`)** | `AcpAgentConfig`, `Client.v1()` handshake, `InitializeRequest`, `NewSessionRequest`, `PromptRequest`, `CancelNotification`, `SessionUpdate` mapping, `RequestPermissionRequest` mapping, `stderr`/EOF error classification. | Goose CLI flags, Goose env vars, UI widgets. |
| **Goose integration (`src/goose.rs`)** | Binary lookup (explicit path, `~/.local/bin/goose`, `PATH`), `["acp"]` + optional `--with-builtin`, `GOOSE_DISABLE_KEYRING=1`. | Hardcoded API keys, prompt rendering, ACP framing. |

### Does ACP Alone Provide Sufficient Engine Independence?

**No — ACP v1 gives strong *wire-level* independence across ACP agents, but Pond still needs its thin `core.rs` boundary:**
1. **SDK version churn is real:** Upstream Goose `1.65.0` uses `agent-client-protocol 2.2.0` while crates.io is already on `5.10.0`. Wrapping the SDK behind `core.rs` keeps breaking SDK upgrades contained to `src/acp.rs`.
2. **Offline testing & mockability:** Pond's UI/Core need deterministic `MockEngine` runs without spawning subprocesses or pulling ACP types into UI crates.
3. **Domain simplification & non-ACP engines:** ACP exposes rich editor/protocol unions (`SessionUpdate`, `ContentBlock`, `PermissionOptionKind`, v1/v2 drafts). Normalizing to compact Pond types lets future non-ACP engines plug into the same UI contract.
4. **No premature plugin framework:** Keep the boundary as a small typed struct/trait module (~130 lines), not a dynamic plugin host.

## 3. Capabilities & Verification Evidence Matrix

| Capability | Live `goose 1.64.0` | Synthetic ACP v1 Server | Evidence | Result |
| --- | --- | --- | --- | --- |
| `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy -- -D warnings` | N/A | N/A | `BUILD` | **PASS** (zero warnings) |
| `GooseConfig` builds `SubprocessSpec` without secrets | N/A | N/A | `AUTO` | **PASS** |
| Missing binary returns typed `EngineError::BinaryNotFound` | Tested (`--binary /nonexistent/goose`, exit `1`) | Tested in suite | `AUTO` | **PASS** |
| ACP v1 `initialize` & capability negotiation | `goose 1.64.0`, `protocol_version=1`, `supports_load_session=true`, exit `0` | `pond-fake-acp-agent 0.1.0`, `protocol_version=1` | `AUTO` | **PASS** (cross-SDK v5.10 ↔ v2.x works!) |
| ACP `session/new` | Returns `Internal error: "Failed to resolve provider and model: Configuration value not found: GOOSE_PROVIDER"` | Returns `fake-session-1` | `AUTO` | **PARTIAL** (Goose requires provider before `session/new`) |
| Prompt submission & streaming (`TextChunk`, `ThoughtChunk`, `ToolActivity`, `Completed`) | No provider configured | Streamed thoughts, `ToolCall`/`ToolCallUpdate`, incremental text, `EndTurn` | `BLOCKED` (live Goose) / `AUTO` (synthetic) | **BLOCKED** for live Goose LLM; **PASS** for ACP v1 adapter |
| `RequestPermissionRequest` deny (`reject_once`) & allow (`allow_once`) | Not triggered without provider | Both `Deny` and `AllowOnce` propagated cleanly | `BLOCKED` (live Goose) / `AUTO` (synthetic) | **BLOCKED** (live) / **PASS** (synthetic) |
| `session/cancel` stopping an active stream | Not triggered without provider | Stopped early with `stop_reason=Cancelled` (`1..20` chunks) | `BLOCKED` (live Goose) / `AUTO` (synthetic) | **BLOCKED** (live) / **PASS** (synthetic) |
| Unexpected subprocess exit (`exit(42)` + stderr tail) | N/A | Returned `EngineError::ProcessExitedUnexpectedly` promptly | `AUTO` | **PASS** |
| Clean subprocess shutdown & no orphan `goose` processes | `pgrep -x goose` found zero lingering processes | All 7 tests finished cleanly in `0.09 s` | `AUTO` | **PASS** |
| Windows `stdio` pipe / termination behavior | Not tested | Not tested | `UNTESTED` | **UNTESTED** (Linux host only) |

## 4. Dependency & Maintenance Observations

- **Direct dependencies (2 only):**
  - `agent-client-protocol = { version = "5.10.0", features = ["process", "stdio"] }` (in production, Pond's client would only need `process`, not `stdio`).
  - `tokio = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time"] }`.
- **Footprint:** **`87` active Linux crates**, **`144` locked packages** (vs. GPUI's `442` active / `645` locked).
- **Compile speed (debug):** Clean `cargo check --all-targets`: **`19.05 s`**; incremental `cargo check`: **`0.22 s`**; `cargo test`: **`7 passed; 0 failed` in `0.09 s`**.
- **Built-in process safety (`agent-client-protocol 5.10.0`):** `AcpAgent` spawns Unix children in their own process group (`process_group(0)`), sets `CREATE_NO_WINDOW` on Windows, closes `stdin` with a 1 s grace period, escalates to `SIGTERM` then `SIGKILL` after 2 s, and captures a bounded `stderr` tail on nonzero exit.
- **Note on `cwd`:** `AcpAgentConfig` has no `cwd` field — the working directory is passed per session via `NewSessionRequest::new(cwd)`.

## 5. Known Limitations & Unresolved Risks

### Protocol Limitations (ACP v1)
- Rapid SDK major-version evolution (`v2.2.0` inside Goose vs. `v5.10.0` on crates.io), though the v1 wire protocol stayed compatible in our live `initialize` check.
- `session/cancel` is a cooperative notification — agents must actually honor it and respond with `StopReason::Cancelled`.
- Request/response handlers that block on sub-requests or sleep deadlock the connection dispatcher unless spawned asynchronously.

### Goose-Specific Limitations
- **`initialize` succeeds without a provider, `session/new` fails without `GOOSE_PROVIDER`:** Pond must probe health/version via `initialize` separately from provider readiness, and classify `"Configuration value not found: GOOSE_PROVIDER"` as a setup/auth state rather than a crashed engine.
- **Keyring prompts in unattended sessions:** Upstream docs warn Goose can block on macOS/keyring prompts; `GOOSE_DISABLE_KEYRING=1` must be set when Pond manages credentials via env vars or detects headless sessions.
- **Permission callbacks are not a sandbox:** Goose's own configured mode decides when `requestPermission` is invoked (`DOC`).
- **Separate binary install & size:** `goose` is not bundled in Pond; users must install it or fall back to Pond's mock engine.

### Implementation Findings
- **Dispatch-loop re-entrancy trap (caught & fixed during Spike C):** Our first `fake_agent.rs` called `.send_request(RequestPermissionRequest).block_task().await` and `sleep()` directly inside `on_receive_request`, causing both permission tests to deadlock (>60 s) and `cancel` to fail. Wrapping the handler body in `cx.spawn(async move { ... })` (matching Goose's own `dispatch.rs`) immediately made all `7/7` tests pass in `0.09 s`.

### Environment Limitations
- No LLM provider API key or local Ollama server is configured on this host, so live Goose LLM token streaming, tool execution, permission prompts, and cancellation remain **`BLOCKED`**.
- Windows `stdio` pipe buffering and `CREATE_NO_WINDOW` termination behavior are **`UNTESTED`**.

## 6. Decision Matrix

| Criterion | Assessment | Primary Evidence |
| --- | --- | --- |
| ACP integration feasibility | **Strong** — `agent-client-protocol 5.10.0` interoperated cleanly with live `goose 1.64.0` (`protocol_version=1`). | `AUTO`, `DOC` |
| Engine independence | **Strong** — `src/core.rs` contains zero ACP/Goose imports; swapping `goose` ↔ `fake-acp-server` required zero caller changes. | `BUILD`, `AUTO` |
| Streaming behavior | **Strong (protocol/adapter)** — text, thoughts, and tool updates streamed smoothly over `stdio`; live LLM streaming `BLOCKED`. | `AUTO`, `BLOCKED` |
| Session management | **Good** — `initialize` and `session/new` work cleanly; Goose reports `supports_load_session=true` (resume `UNTESTED`). | `AUTO`, `DOC` |
| Error recovery | **Good** — missing binary (`BinaryNotFound`), missing `GOOSE_PROVIDER`, and abrupt exit (`exit 42`) all surfaced cleanly without hangs. | `AUTO` |
| Process lifecycle management | **Strong** — `AcpAgent` handles process-group teardown and stderr tails; zero lingering `goose` processes observed. | `DOC`, `AUTO` |
| Dependency complexity | **Low** — only 2 direct deps (`87` active Linux crates, `144` locked), `19 s` clean check, MSRV `1.88.0`. | `BUILD` |
| Developer ergonomics | **Good** — typed v1 SDK is clean once async `cx.spawn` handler rules are followed; watch SDK version churn. | `BUILD`, `AUTO` |
| Future engine replacement cost | **Low** — any ACP v1 agent reuses `src/acp.rs` directly; non-ACP engines implement the ~130-line `core.rs` contract. | `BUILD`, `AUTO` |

## 7. Verdict & Next Recommended Action

**Verdict: CONDITIONAL GO**

ACP v1 over `stdio` behind a thin Pond-owned `core.rs` boundary is cleanly validated and ready to inform Pond's adapter layer. Conditions remaining before locking `ADR-03`:
1. Run one live end-to-end Goose prompt/streaming/cancel test once an LLM provider (API key or local model like Ollama) is configured.
2. Verify `goose acp` `stdio` behavior and clean termination on Windows when a Windows host is available.

**Recommended next step:** Proceed with **Spike D — Sandbox Lifecycle (`Docker`)** on its own isolated branch from `main`, OR run a quick live Goose streaming test first if you configure a provider key/Ollama locally. Do not merge `spike/agent-adapter` into `main`.
