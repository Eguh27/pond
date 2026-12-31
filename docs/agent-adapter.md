# Pond — Agent Adapter Architecture

**Status:** Phase 04 Slice 4 — Implemented in `pond-core` with deterministic `MockAdapter` (real Goose/ACP integration deferred to Slice 5; desktop wiring deferred to Slice 6)

Defines Pond's synchronous, engine-independent agent adapter boundary connecting `Session` to concrete engine implementations (`ADR-002`, `ADR-003`, `ADR-004`, `ADR-005`, `ADR-007`).

## 1. Purpose & Scope

- **Implemented & tested (`pond-core`):** `AgentAdapter` trait, `AdapterHandle`, `AdapterInfo`, `AdapterEvent` (`session_id`, `generation`, `kind`), `AdapterError`, explicit `ensure_mock_engine_selected` gate, deterministic offline `MockAdapter` (`MAX_MOCK_QUEUE_EVENTS = 512`) + `MockScenario`/`MockTurnScript`, and bounded synchronous `SessionCoordinator` (`StepReport`, `StepStatus`, fault latch).
- **Deferred (not implemented):** Real `goose acp` subprocess adapter (`Slice 5`), ACP JSON-RPC transport, `tokio` async runtime, live LLM streaming, MCP server pass-through (`Slice 7`), desktop UI wiring (`Slice 6`), and Windows/macOS verification (`BLOCKED` / `UNVERIFIED`).

## 2. Contract Shape & Rejected Alternatives

Pond uses a small synchronous trait (`AgentAdapter`) with an opaque `AdapterHandle` (`session_id` + monotonic `generation`) and explicit bounded polling (`poll_events(&mut self, handle, max_events)`):

- **Operations:** `engine_mode`, `info`, `start_session`, `submit_prompt`, `resolve_permission`, `request_cancel`, `poll_events`, `shutdown_session`.
- **Why synchronous + handle + bounded poll:** Fits `pond-core`'s zero-runtime, deterministic TDD architecture without introducing `tokio`, `async_trait`, background threads, or unbounded channels prematurely. Any engine-native session identifier stays private to concrete adapter implementations.
- **Rejected alternatives for Slice 4:** Async trait + channel actor (premature runtime lock-in before Slice 5), dynamic plugin loader (unnecessary complexity), linking Goose crates directly (couples Core to engine internals).

## 3. Ownership Boundaries

| Layer | Owns | Does NOT Own |
| --- | --- | --- |
| **`AgentAdapter` (`MockAdapter`, future `GooseAdapter`)** | Engine-specific execution, translating engine output to generation-tagged `AdapterEvent`, reporting typed `AdapterError`, validating handle/generation, bounding adapter queue capacity (`MAX_MOCK_QUEUE_EVENTS = 512` in `MockAdapter`), honoring cancel. | `Session` lifecycle state machine, transcript I/O, GPUI widgets, silent fallback. |
| **`Session` ([session-transcript.md](session-transcript.md))** | Lifecycle transition validation, bounded runtime buffers (`streaming_text`, `streaming_thoughts`, `recent_tools`, `pending_permission`), sequence allocation, finalized record eligibility. | Subprocess/protocol transport, filesystem I/O. |
| **`SessionCoordinator`** | Dry-run validating outgoing commands against `Session::apply`, forwarding valid commands to the adapter, bounded polling/draining (`MAX_EVENT_BATCH = 128`, `MAX_DRAIN_STEPS = 16`), checking event `session_id` and `generation`, preserving partial-batch outcomes in `StepReport`, latching `faulted` on protocol violations, routing `RecoverableError` separately. | Duplicate lifecycle state machine, transcript I/O, hidden infinite loops, unbounded event retention. |
| **`transcript_store` ([session-transcript.md](session-transcript.md))** | Persisting eligible finalized `user_message` and `assistant_message` records at explicit caller-supplied paths. | Adapter errors, session lifecycle transitions. |

## 4. Event, Error & Cancellation Flow

- **Runtime-only events (never persisted):** `ThoughtChunk`, `ToolActivity`, `PermissionRequested`, `RecoverableError`, in-flight `TextChunk` deltas.
- **Eligible transcript records (returned to caller, not written inside coordinator):** finalized `user_message` (from `submit_prompt`) and completed non-empty `assistant_message` (from `Completed`). At most one assistant `TranscriptRecord` is emitted per turn (`step` or `drain` call returns any record produced before stopping). Empty completions emit no record; cancelled and failed turns discard partial assistant output.
- **Step outcomes (`StepReport` + `StepStatus`):**
  - `StepReport` carries `events_applied`, `events_discarded`, `final_phase`, `eligible_records`, `recoverable_errors`, and `status` (`is_ok()`, `is_partial()`, `error()`).
  - `StepStatus::NoEvents` — adapter returned zero events for the poll/drain call (distinguishes idle polling from completion or shutdown; prevents duplicate record delivery).
  - `StepStatus::Applied` — all polled events passed validation and were applied cleanly.
  - `StepStatus::StoppedOnError { error }` — event processing stopped on an error (wrong `session_id`, stale `generation`, invalid `RecoverableError`, `SessionError`, or a subsequent step's poll failure during `drain`). All earlier valid events, `eligible_records`, and `recoverable_errors` remain preserved in `StepReport` so callers never lose finalized records.
  - `StepStatus::DrainLimitReached { max_steps }` — `drain` exhausted its bounded `max_steps` budget while the adapter still returned events; accumulated `eligible_records` and `recoverable_errors` remain preserved.
- **Pre-poll & boundary errors (`Err(CoordinatorError)`):** Invalid `batch_size` (`InvalidBatchSize`), invalid `max_steps` (`InvalidDrainStepLimit`), inactive/shut-down/faulted coordinator (`NoActiveAdapterSession`, `SessionShutDown`, `AdapterProtocolFaulted`), initial `poll_events` failure (`Adapter(_)`), or an adapter returning more than `max_events` (`Adapter(EventBatchLimitExceeded)`, which also latches `faulted = true`).
- **Unprocessed trailing events & fault latch:** Events returned by `poll_events` are already removed from the adapter's queue. If event `k` in a polled batch fails validation, trailing unprocessed events `k+1..len` are discarded (counted explicitly in `events_discarded`), and `SessionCoordinator` latches `faulted = true` (`is_faulted() == true`, `is_active() == false`). Subsequent `submit_prompt`, `resolve_permission`, `request_cancel`, `step`, and `drain` calls return `Err(CoordinatorError::AdapterProtocolFaulted)` until explicit `shutdown()` closes the handle (a second `shutdown()` returns `Err(CoordinatorError::SessionShutDown)`).
- **Recoverable diagnostics:** `RecoverableError` stays non-terminal across active phases, is never persisted in `eligible_records`, is rejected if empty/whitespace, exceeds `MAX_ERROR_MESSAGE_BYTES`, or arrives after terminal `SessionPhase::Error`, and is preserved alongside `eligible_records` if a later event in the same batch fails.
- **Handle & generation validation:** Every `AdapterEvent` carries `session_id` and `generation`. `SessionCoordinator::step` verifies both against the active `AdapterHandle`; stale-generation events for the same `SessionId` after a restart are rejected with `AdapterError::InvalidHandle` inside `StoppedOnError` and latch `faulted = true`.
- **Errors remain distinct:** `CoordinatorError::Adapter(AdapterError)` vs. `CoordinatorError::Session(SessionError)` vs. coordinator boundary variants vs. caller-handled `TranscriptError`. None echo raw prompts, chunks, transport payloads, or secrets.
- **Cancellation:** `request_cancel` validates via `Session::apply` before invoking the adapter; `MockAdapter` clears queued turn events and emits `Cancelled`; `Session` discards partial assistant output and returns to `Ready`. Stale post-cancel events fail with `InvalidTransition`.
- **Resource bounds:**
  - `MAX_EVENT_BATCH` (`128`) bounds a single `poll_events` call — it is **not** a total adapter queue memory limit.
  - `MAX_DRAIN_STEPS` (`16`) bounds the number of polls in one `drain` call.
  - `MAX_MOCK_QUEUE_EVENTS` (`512`) bounds `MockAdapter`'s internal queue atomically via `AdapterError::QueueLimitExceeded` (checked before mutating `active_handle`, `turn_index`, `pending_permission`, or `queue`).
  - `Session` independently enforces per-field byte and tool-activity caps (see [session-transcript.md](session-transcript.md)).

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
10. Repeated `start_session`/`shutdown_session` (monotonic generation tags emitted events and invalidates stale handles)
11. Queue bounds (`MAX_MOCK_QUEUE_EVENTS = 512`, atomic rejection before mutation) and overlapping `submit_prompt` rejection while permission is pending

## 6. Engine Selection, Security & Known Limitations

- **No silent fallback:** `EngineMode::Goose` remains the default configured engine (`docs/configuration.md`); `MockAdapter::for_engine_mode` and `ensure_mock_engine_selected` reject `EngineMode::Goose` with `AdapterError::EngineNotImplemented` instead of silently instantiating `MockAdapter`.
- **Host execution boundary:** Pond continues executing in the user's host environment with no sandbox isolation (`ADR-004`). No Goose binary probing, ACP transport, credentials, or tool execution exist in Slice 4.
- **Known limitations:** Synchronous polling only (no async bridge yet); `SessionCoordinator` manages a single active session; `AdapterHandle::new` is public so future external adapter crates can construct handles (adapters must still validate active handle equality).

## 7. Slice 5 Integration Path

Slice 5 will add `GooseAcpAdapter` (behind `agent-client-protocol` and minimal `tokio` features) implementing `AgentAdapter` while keeping ACP/Goose types private, separating `initialize` health from `session/new` provider readiness (`GOOSE_PROVIDER`), setting `GOOSE_DISABLE_KEYRING=1` when appropriate, bridging async ACP updates into bounded `poll_events` drains, and enforcing child-process cleanup on shutdown/drop.
