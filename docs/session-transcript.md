# Pond — Session Lifecycle and Transcript Boundaries

**Status:** Phase 04 Slice 3 — Implemented in `pond-core` on Linux (engine adapters and desktop wiring deferred)

Defines Pond's engine-independent single-session lifecycle, bounded event reducer, and versioned single-session JSONL transcript persistence (`ADR-002`, `ADR-003`, `ADR-004`, `ADR-007`).

## 1. Ownership & Identity

- **`SessionId`:** Caller-supplied, engine-independent opaque identifier (`1..=64` ASCII chars, starting with an alphanumeric char, remaining chars alphanumeric/`-`/`_`). No UUID, clock, or randomness crate is added to `pond-core`.
- **Sibling ownership:** `Session` lives alongside `AppState` in `pond-core` rather than duplicating lifecycle state inside `AppState` or breaking `pond-desktop`. `AppState` continues to own UI route, draft text, config, and host execution-context metadata.
- **Engine independence:** Zero ACP, Goose, Tokio, or GPUI types appear in `Session`, `SessionEvent`, `TranscriptRecord`, or `transcript_store`. Engine-native session IDs are deferred to Slices 4–5.

## 2. Lifecycle State Machine

Explicit closed enum `SessionPhase`: `Idle`, `Starting`, `Ready`, `Streaming`, `AwaitingPermission`, `Cancelling`, `Error`.

| From | Event | To | Persisted Output |
| --- | --- | --- | --- |
| `Idle` | `Start` | `Starting` | None |
| `Starting` | `Initialized` | `Ready` | None |
| `Ready` | `SubmitPrompt` | `Streaming` | `user_message` |
| `Streaming` | `TextChunk` | `Streaming` | None (bounded buffer) |
| `Streaming` | `ThoughtChunk` | `Streaming` | None (runtime-only) |
| `Streaming` | `ToolActivity` | `Streaming` | None (runtime-only metadata) |
| `Streaming` | `PermissionRequested` | `AwaitingPermission` | None (runtime-only) |
| `AwaitingPermission` | `PermissionResolved` *(matching ID)* | `Streaming` | None (runtime-only) |
| `Streaming` | `Completed` | `Ready` | `assistant_message` *(if non-empty)* |
| `Starting` / `Streaming` / `AwaitingPermission` | `RequestCancel` | `Cancelling` | None |
| `Cancelling` | `Cancelled` | `Ready` | None *(partial output discarded)* |
| Any except `Error` | `Failed` | `Error` | None *(bounded error retained)* |
| `Ready` / `Error` | `Reset` | `Idle` | None |

All other combinations fail with `SessionError::InvalidTransition` (or `SessionMismatch` / `PermissionRequestMismatch` / payload limit errors) without mutating `Session`.

## 3. Persisted vs. Runtime-Only Data

- **Persisted (JSONL v1):** Finalized `user_message` and `assistant_message` records only.
- **Runtime-only (never persisted):** `ThoughtChunk` reasoning, `ToolActivity` metadata (and raw tool inputs/outputs are not accepted at all), `PermissionRequested` / `PermissionResolved`, in-flight streaming deltas, cancelled partial assistant text, `SessionFailure`, and `AppState` drafts.
- **Non-secret schema vs. secret scanner:** Unknown top-level and nested JSON fields are rejected with `TranscriptError::UnknownField { line_number, field }` (key path only, never value), and parser/validation errors never echo raw JSON lines or payloads. However, Pond is **not** a general-purpose secret scanner for arbitrary user or assistant message text.

## 4. JSONL Format & Size Limits

One JSONL file per `SessionId` at an explicit caller-supplied path (platform user-data path discovery is deferred):

```json
{"schema_version":1,"session_id":"sess-1","sequence":1,"kind":"user_message","text":"Hello Pond"}
{"schema_version":1,"session_id":"sess-1","sequence":2,"kind":"assistant_message","text":"Hello."}
```

- `CURRENT_SCHEMA_VERSION`: `TRANSCRIPT_SCHEMA_VERSION = 1`.
- Unsupported/missing versions fail explicitly (no migration machinery, no silent rewrite).
- **Bounds:** `MAX_PROMPT_BYTES = 64 KiB`, `MAX_CHUNK_BYTES = 16 KiB`, `MAX_ASSISTANT_TEXT_BYTES = 256 KiB`, `MAX_RUNTIME_THOUGHT_BYTES = 32 KiB`, `MAX_TOOL_ACTIVITIES = 64`, `MAX_TOOL_NAME_LEN = 128`, `MAX_TOOL_SUMMARY_BYTES = 512`, `MAX_PERMISSION_ID_LEN = 128`, `MAX_ERROR_MESSAGE_BYTES = 1024`, `MAX_RECORD_BYTES = 300 KiB`, `MAX_TRANSCRIPT_BYTES = 16 MiB`.

## 5. Append, Reload & Recovery Semantics

- **Pure reducer vs. storage errors:** `Session::apply` performs zero filesystem I/O and returns `persist_record: Option<TranscriptRecord>`. Callers persist via `append_record`; append failures are reported separately without mutating session lifecycle state.
- **Loading (`load_transcript`):**
  - Missing file → `TranscriptLoadOutcome::Missing` (creates no files or directories).
  - Empty file → `TranscriptLoadOutcome::Loaded { records: [] }`.
  - Malformed or incomplete **final** line → `TranscriptLoadOutcome::LoadedWithCorruptTail { records, warning }` containing valid preceding records and a non-leaking `CorruptTailWarning` (file is **never** auto-truncated or rewritten).
  - Malformed middle line, invalid UTF-8, unsupported schema version, unknown field, session mismatch, non-monotonic/duplicate sequence, or size overflow → hard `Err(TranscriptError)`.
- **Appending (`append_record`):**
  - Assumes a **single writer** per transcript file (no cross-process file lock).
  - Creates parent directories only on explicit append.
  - Refuses to append (`IncompleteExistingTail`) if an existing non-empty file does not end with `\n`, leaving the file untouched.
  - Calls `flush()` and `sync_all()` on the appended file.
  - **Guarantee caveats:** Append atomicity is not guaranteed universally across filesystems or platforms. Parent-directory `fsync` is not performed, so full crash durability across sudden power loss is not claimed. Windows and macOS runtime behavior remain untested.

## 6. Deferred Items

- Platform user-data directory discovery (`XDG`, `%APPDATA%`, macOS Application Support).
- `AgentEngine` trait and `MockEngineAdapter` (Slice 4).
- `GooseAcpAdapter` and engine-native session IDs (Slice 5).
- Desktop transcript loading and Conversation UI wiring (Slice 6).
