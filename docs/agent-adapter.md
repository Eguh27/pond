# Pond — Agent Adapter Architecture

**Status:** Phase 04 Slice 4 — Implemented in `pond-core` with deterministic `MockAdapter` (real Goose/ACP integration deferred to Slice 5; desktop wiring deferred to Slice 6)

Defines Pond's synchronous, engine-independent agent adapter boundary connecting `Session` to concrete engine implementations (`ADR-002`, `ADR-003`, `ADR-004`, `ADR-005`, `ADR-007`).

## 1. Purpose & Scope

- **Implemented & tested (`pond-core`):** `AgentAdapter` trait, `AdapterHandle`, `AdapterInfo`, `AdapterEvent`/`AdapterEventKind`, `AdapterError`, explicit `ensure_mock_engine_selected` gate, deterministic offline `MockAdapter` + `MockScenario`/`MockTurnScript`, and bounded synchronous `SessionCoordinator`.
- **Deferred (not implemented):** Real `goose acp` subprocess adapter (`Slice 5`), ACP JSON-RPC transport, `tokio` async runtime, live LLM streaming, MCP server pass-through (`Slice 7`), desktop UI wiring (`Slice 6`), and Windows/macOS verification (`BLOCKED` / `UNVERIFIED`).

## 2. Contract Shape & Rejected Alternatives

Pond uses a small synchronous trait (`AgentAdapter`) with an opaque `AdapterHandle` (`session_id` + monotonic `generation`) and explicit bounded polling (`poll_events(&mut self, handle, max_events)`):

- **Operations:** `engine_mode`, `info`, `start_session`, `submit_prompt`, `resolve_permission`, `request_cancel`, `poll_events`, `shutdown_session`.
- **Why synchronous + handle + bounded poll:** Fits `pond-core`'s zero-runtime, deterministic TDD architecture without introducing `tokio`, `async_trait`, background threads, or unbounded channels prematurely. Any engine-native session identifier stays private to concrete adapter implementations.
- **Rejected alternatives for Slice 4:** Async trait + channel actor (premature runtime lock-in before Slice 5), dynamic plugin loader (unnecessary complexity), linking Goose crates directly (couples Core to engine internals).

## 3. Ownership Boundaries

| Layer | Owns | Does NOT Own |
| --- | --- | --- |
| **`AgentAdapter` (`MockAdapter`, future `GooseAdapter`)** | Engine-specific execution, translating engine output to `AdapterEvent`, reporting typed `AdapterError`, validating handle/generation, honoring cancel. | `Session` lifecycle state machine, transcript I/O, GPUI widgets, silent fallback. |
| **`Session` ([session-transcript.md](session-transcript.md))** | Lifecycle transition validation, bounded runtime buffers (`streaming_text`, `streaming_thoughts`, `recent_tools`, `pending_permission`), sequence allocation, finalized record eligibility. | Subprocess/protocol transport, filesystem I/O. |
| **`SessionCoordinator`** | Dry-run validating outgoing commands against `Session::apply`, forwarding valid commands to the adapter, bounded polling/draining (`MAX_EVENT_BATCH = 128`, `MAX_DRAIN_STEPS = 16`), routing incoming events into `Session::apply`, reporting `RecoverableError` separately. | Duplicate lifecycle state machine, transcript I/O, hidden infinite loops. |
| **`transcript_store` ([session-transcript.md](session-transcript.md))** | Persisting eligible finalized `user_message` and `assistant_message` records at explicit caller-supplied paths. | Adapter errors, session lifecycle transitions. |

## 4. Event, Error & Cancellation Flow

- **Runtime-only events (never persisted):** `ThoughtChunk`, `ToolActivity`, `PermissionRequested`, `RecoverableError`, in-flight `TextChunk` deltas.
- **Eligible transcript records (returned to caller, not written inside coordinator):** finalized `user_message` (from `submit_prompt`) and completed non-empty `assistant_message` (from `Completed`).
- **Errors remain distinct:** `CoordinatorError::Adapter(AdapterError)` vs. `CoordinatorError::Session(SessionError)` vs. caller-handled `TranscriptError`. None echo raw prompts, chunks, transport payloads, or secrets.
- **Cancellation:** `request_cancel` validates via `Session::apply` before invoking the adapter; `MockAdapter` clears queued turn events and emits `Cancelled`; `Session` discards partial assistant output and returns to `Ready`. Stale post-cancel events fail with `InvalidTransition`.
- **Bounded drain:** `SessionCoordinator::drain(max_steps, batch_size)` executes at most `max_steps` (`1..=16`) polls and returns `DrainStepLimitExceeded` if the adapter still emits events on the final allowed step.
- **Per-event step atomicity:** If event `k` in a polled batch fails validation, `step` returns immediately; events `0..k` that already passed remain applied.

## 5. Mock Scenarios (`MockAdapter`)

All output is clearly labeled as simulated and uses zero network, subprocess, filesystem, clock, random, or thread operations:

1. `default_offline` / `happy_path` (ordered multi-chunk text + `Completed`)
2. `with_thought_and_tool` (`ThoughtChunk` + metadata-only `ToolActivity` + text + `Completed`)
3. `with_permission` (pauses turn until matching `request_id` is resolved)
4. `empty_response` (`Completed` with zero text chunks)
5. `cancellable` (partial chunks followed by cooperative `Cancelled`)
6. `recoverable_error_then_complete` (non-terminal diagnostic + completion)
7. `terminal_failure` (partial text discarded + `SessionPhase::Error`)
8. `raw_injection` (wrong-session, duplicate terminal, oversized payload boundary testing)
9. `startup_failure` (typed startup error without activating handle)
10. Repeated `start_session`/`shutdown_session` (monotonic generation invalidates stale handles)

## 6. Engine Selection, Security & Known Limitations

- **No silent fallback:** `EngineMode::Goose` remains the default configured engine (`docs/configuration.md`); `MockAdapter::for_engine_mode` and `ensure_mock_engine_selected` reject `EngineMode::Goose` with `AdapterError::EngineNotImplemented` instead of silently instantiating `MockAdapter`.
- **Host execution boundary:** Pond continues executing in the user's host environment with no sandbox isolation (`ADR-004`). No Goose binary probing, ACP transport, credentials, or tool execution exist in Slice 4.
- **Known limitations:** Synchronous polling only (no async bridge yet); `SessionCoordinator` manages a single active session; `AdapterHandle::new` is public so future external adapter crates can construct handles (adapters must still validate active handle equality).

## 7. Slice 5 Integration Path

Slice 5 will add `GooseAcpAdapter` (behind `agent-client-protocol` and minimal `tokio` features) implementing `AgentAdapter` while keeping ACP/Goose types private, separating `initialize` health from `session/new` provider readiness (`GOOSE_PROVIDER`), setting `GOOSE_DISABLE_KEYRING=1` when appropriate, bridging async ACP updates into bounded `poll_events` drains, and enforcing child-process cleanup on shutdown/drop.
