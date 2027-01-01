# Pond — Session Lifecycle and Transcript Boundaries

**Status:** Phase 04 Slice 3 — Hardened in `pond-core` on Linux (engine adapters and desktop wiring deferred)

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
| Any except `Error` | `Failed` | `Error` | None *(partial output discarded; bounded error retained)* |
| `Ready` / `Error` | `Reset` | `Idle` | None |

All other combinations fail with `SessionError::InvalidTransition` (or `SessionMismatch` / `PermissionRequestMismatch` / payload limit / `SequenceOverflow` errors) without mutating `Session`.

## 3. Persisted vs. Runtime-Only Data

- **Persisted (JSONL v1):** Finalized `user_message` and `assistant_message` records only.
- **Runtime-only (never persisted):** `ThoughtChunk` reasoning, `ToolActivity` metadata (raw tool inputs/outputs are not represented), `PermissionRequested` / `PermissionResolved`, in-flight streaming deltas, cancelled or failed partial assistant text, `SessionFailure`, and `AppState` drafts.
- **Non-secret schema vs. secret scanner:** Unknown top-level and nested JSON fields are rejected with `TranscriptError::UnknownField { line_number, field }` (key path only, never value). Duplicate keys anywhere in the JSON object are rejected with `TranscriptError::DuplicateField { line_number, field }`. Parser, validation, and warning diagnostics never echo raw JSON lines or payloads. However, Pond is **not** a general-purpose secret scanner — finalized user and assistant message text may contain sensitive content.

## 4. JSONL Format, API Safety & Bounds

One JSONL file per `SessionId` at an explicit caller-supplied path (platform user-data path discovery is deferred):

```json
{"schema_version":1,"session_id":"sess-1","sequence":1,"kind":"user_message","text":"Hello Pond"}
{"schema_version":1,"session_id":"sess-1","sequence":2,"kind":"assistant_message","text":"Hello."}
```

- **Schema version:** `TRANSCRIPT_SCHEMA_VERSION = 1`. Unsupported/missing versions fail explicitly (no migration, no silent rewrite).
- **Validated record API:** `TranscriptRecord` fields are private with read-only getters and validated constructors (`user_message`, `assistant_message`) returning `Result<Self, TranscriptError>`.
- **Contiguous 1-based sequence contract:** Records must form a strict contiguous sequence `1, 2, 3, ...` with no gaps, duplicates, or backward jumps. Overflow beyond `u64::MAX` returns `SequenceOverflow`. Callers can query `TranscriptLoadOutcome::next_expected_sequence()` or `next_expected_sequence(&records)`.
- **Bounds:** `MAX_PROMPT_BYTES = 64 KiB`, `MAX_CHUNK_BYTES = 16 KiB`, `MAX_ASSISTANT_TEXT_BYTES = 256 KiB`, `MAX_RUNTIME_THOUGHT_BYTES = 32 KiB`, `MAX_TOOL_ACTIVITIES = 64`, `MAX_TOOL_NAME_LEN = 128`, `MAX_TOOL_SUMMARY_BYTES = 4096`, `MAX_PERMISSION_ID_LEN = 128`, `MAX_ERROR_MESSAGE_BYTES = 1024`, `MAX_RECORD_BYTES = 300 KiB`, `MAX_TRANSCRIPT_BYTES = 16 MiB`.

## 5. Final-Newline, Load & Recovery Matrix

| File Shape | `load_transcript` Result | `append_record` Result | File Mutated? |
| --- | --- | --- | --- |
| Missing | `Missing` (no dirs/files created) | Allowed if `sequence == 1` | Only on valid append |
| Empty (`0` B) | `Loaded { records: [] }` | Allowed if `sequence == 1` | Only on valid append |
| Valid record(s) ending with `\n` or `\r\n` | `Loaded { records }` | Allowed if `sequence == last + 1` | Only on valid append |
| Valid record(s) without trailing `\n` | `Loaded { records }` (not corrupt) | `Err(MissingTrailingNewline)` | Never |
| Malformed/truncated final line (with or without `\n`) | `LoadedWithCorruptTail { records, warning }` | `Err(CorruptExistingTranscript)` | Never |
| Whitespace-only final line | `LoadedWithCorruptTail { records, warning }` | `Err(CorruptExistingTranscript)` | Never |
| Multiple trailing blank lines | `Err(MalformedJson)` (middle blank line) | `Err(MalformedJson)` | Never |
| Malformed middle line | `Err(MalformedJson)` | `Err(MalformedJson)` | Never |
| Final line: invalid UTF-8, unsupported version, unknown/duplicate field, non-object JSON, wrong session, bad sequence, oversized record | Hard `Err(...)` | Hard `Err(...)` | Never |

- No automatic truncation, repair, newline insertion, overwrite, or retry is performed.
- `CorruptTailWarning` carries only `line_number` and a static `serde_json::error::Category` reason.

## 6. Append Preconditions, Mutation & Durability Guarantees

- **Pure reducer vs. storage errors:** `Session::apply` performs zero filesystem I/O. Persistence failures never transition `Session` into `Error` or inject `SessionEvent::Failed`.
- **Full existing-file validation before append:** `append_record` validates and serializes the record first, then inspects any existing file through the same bounded `inspect_transcript` parser used by `load_transcript` before opening for append. Wrong-session files, corrupt tails, missing trailing newlines, schema/duplicate/unknown errors, invalid sequences, and size overflows are rejected before mutation.
- **Error distinctions:**
  - `OpenFailed`: failure before any transcript record bytes are written (invalid path, directory, `create_dir_all`, or `OpenOptions::open`). Existing transcript bytes are not modified by the open failure, though parent-directory creation via `create_dir_all` may already have occurred; no general zero-filesystem-mutation guarantee is made.
  - `AppendWriteFailed`: `write_all` or `flush` failed; the file may contain partial trailing bytes.
  - `SyncFailed`: bytes were written and flushed, but `sync_all()` failed; durability is uncertain.
- **Assumptions & limitations:** Single logical writer per transcript file (no cross-process locking); no universal append atomicity claim across filesystems/platforms; parent-directory `fsync` is not performed (no full crash-durability claim across sudden power loss); Windows and macOS behavior remain untested (`BLOCKED` / `UNVERIFIED`).

## 7. Deferred Items

- Platform user-data directory discovery (`XDG`, `%APPDATA%`, macOS Application Support).
- `AgentEngine` trait and `MockEngineAdapter` (Slice 4).
- `GooseAcpAdapter` and engine-native session IDs (Slice 5).
- Desktop transcript loading and Conversation UI wiring (Slice 6).
