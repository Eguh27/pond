use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

use crate::session_event::SessionId;
use crate::transcript::{
    MAX_RECORD_BYTES, MAX_TRANSCRIPT_BYTES, TranscriptError, TranscriptRecord,
    next_expected_sequence,
};

/// Explicit diagnostic for a malformed or incomplete final JSONL line.
/// Never echoes raw line contents so accidentally pasted secrets are not leaked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorruptTailWarning {
    pub line_number: usize,
    pub reason: &'static str,
}

/// Outcome of loading a single-session JSONL transcript from an explicit path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptLoadOutcome {
    Missing,
    Loaded {
        records: Vec<TranscriptRecord>,
    },
    LoadedWithCorruptTail {
        records: Vec<TranscriptRecord>,
        warning: CorruptTailWarning,
    },
}

impl TranscriptLoadOutcome {
    /// Returns the valid record prefix regardless of whether a corrupt tail warning occurred.
    pub fn records(&self) -> &[TranscriptRecord] {
        match self {
            TranscriptLoadOutcome::Missing => &[],
            TranscriptLoadOutcome::Loaded { records }
            | TranscriptLoadOutcome::LoadedWithCorruptTail { records, .. } => records,
        }
    }

    /// Returns the next expected contiguous 1-based sequence number for a clean transcript.
    /// Returns `CorruptExistingTranscript` if the loaded outcome contained a corrupt tail.
    pub fn next_expected_sequence(&self) -> Result<u64, TranscriptError> {
        match self {
            TranscriptLoadOutcome::Missing => Ok(1),
            TranscriptLoadOutcome::Loaded { records } => next_expected_sequence(records),
            TranscriptLoadOutcome::LoadedWithCorruptTail { warning, .. } => {
                Err(TranscriptError::CorruptExistingTranscript {
                    path: std::path::PathBuf::new(),
                    line_number: warning.line_number,
                })
            }
        }
    }
}

struct TranscriptInspection {
    outcome: TranscriptLoadOutcome,
    ends_with_newline: bool,
    file_len: u64,
}

/// Loads a single-session JSONL transcript from an explicit caller-supplied path.
///
/// Missing files return `TranscriptLoadOutcome::Missing` without creating files
/// or directories. A malformed or incomplete **final** JSONL line returns the valid
/// preceding records alongside an explicit `CorruptTailWarning` without modifying,
/// truncating, or repairing the file. Middle-line corruption, invalid UTF-8,
/// unsupported schema versions, unknown/duplicate fields, non-object JSON values,
/// session mismatches, invalid/non-contiguous sequences, and size overflows are
/// hard errors.
pub fn load_transcript(
    path: &Path,
    expected_session: &SessionId,
) -> Result<TranscriptLoadOutcome, TranscriptError> {
    Ok(inspect_transcript(path, expected_session)?.outcome)
}

fn inspect_transcript(
    path: &Path,
    expected_session: &SessionId,
) -> Result<TranscriptInspection, TranscriptError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(TranscriptInspection {
                outcome: TranscriptLoadOutcome::Missing,
                ends_with_newline: false,
                file_len: 0,
            });
        }
        Err(err) => {
            return Err(read_err(path, err.kind(), err.to_string()));
        }
    };

    let metadata = file
        .metadata()
        .map_err(|err| read_err(path, err.kind(), err.to_string()))?;
    if metadata.is_dir() {
        return Err(read_err(
            path,
            io::ErrorKind::IsADirectory,
            "transcript path is a directory".to_string(),
        ));
    }
    let file_len = metadata.len();
    if file_len > MAX_TRANSCRIPT_BYTES {
        return Err(TranscriptError::TranscriptTooLarge {
            path: path.to_path_buf(),
            limit_bytes: MAX_TRANSCRIPT_BYTES,
        });
    }

    let mut reader = BufReader::new(file);
    let mut records = Vec::new();
    let mut total_bytes = 0u64;
    let mut line_number = 0usize;
    let mut expected_seq = 1u64;
    let mut ends_with_newline = false;
    let mut raw_buf = Vec::new();

    loop {
        raw_buf.clear();
        let read_limit = (MAX_RECORD_BYTES + 2) as u64;
        let bytes_read = {
            let mut limited = reader.by_ref().take(read_limit);
            limited
                .read_until(b'\n', &mut raw_buf)
                .map_err(|err| read_err(path, err.kind(), err.to_string()))?
        };
        if bytes_read == 0 {
            break;
        }

        line_number += 1;
        total_bytes = total_bytes.saturating_add(bytes_read as u64);
        if total_bytes > MAX_TRANSCRIPT_BYTES {
            return Err(TranscriptError::TranscriptTooLarge {
                path: path.to_path_buf(),
                limit_bytes: MAX_TRANSCRIPT_BYTES,
            });
        }

        ends_with_newline = raw_buf.ends_with(b"\n");
        let content_bytes = trim_line_ending(&raw_buf);
        if content_bytes.len() > MAX_RECORD_BYTES
            || (!ends_with_newline && bytes_read as u64 == read_limit)
        {
            return Err(TranscriptError::RecordTooLarge {
                line_number: Some(line_number),
                limit_bytes: MAX_RECORD_BYTES,
            });
        }

        let line = std::str::from_utf8(content_bytes)
            .map_err(|_| TranscriptError::InvalidUtf8 { line_number })?;

        let is_last_line = reader
            .fill_buf()
            .map_err(|err| read_err(path, err.kind(), err.to_string()))?
            .is_empty();

        match TranscriptRecord::from_json_line(line, line_number) {
            Ok(record) => {
                if record.session_id() != expected_session {
                    return Err(TranscriptError::SessionMismatch { line_number });
                }
                if record.sequence() != expected_seq {
                    return Err(TranscriptError::InvalidSequence {
                        line_number: Some(line_number),
                        expected: expected_seq,
                        found: record.sequence(),
                    });
                }
                expected_seq = record
                    .sequence()
                    .checked_add(1)
                    .ok_or(TranscriptError::SequenceOverflow)?;
                records.push(record);
            }
            Err(TranscriptError::MalformedJson {
                line_number,
                reason,
            }) if is_last_line => {
                return Ok(TranscriptInspection {
                    outcome: TranscriptLoadOutcome::LoadedWithCorruptTail {
                        records,
                        warning: CorruptTailWarning {
                            line_number,
                            reason,
                        },
                    },
                    ends_with_newline,
                    file_len,
                });
            }
            Err(err) => return Err(err),
        }
    }

    Ok(TranscriptInspection {
        outcome: TranscriptLoadOutcome::Loaded { records },
        ends_with_newline,
        file_len,
    })
}

/// Validates existing transcript integrity and appends one record to an explicit JSONL path.
///
/// Preconditions enforced before any filesystem mutation:
/// - `record` validates and serializes cleanly within `MAX_RECORD_BYTES`.
/// - `path` is non-empty, includes a file name, and is not a directory (`OpenFailed`).
/// - If `path` already exists, the entire file is inspected via `inspect_transcript`:
///   corrupt tails fail with `CorruptExistingTranscript`, non-empty valid files without
///   a trailing `\n` fail with `MissingTrailingNewline`, and wrong-session, schema,
///   duplicate-key, unknown-field, UTF-8, or size errors fail without modifying the file.
/// - `record.sequence()` must equal the exact next contiguous 1-based sequence number
///   (`1` for a missing or empty file, `last_seq + 1` otherwise).
/// - `existing_len + rendered_len <= MAX_TRANSCRIPT_BYTES`.
///
/// Assumptions and guarantees:
/// - Assumes a **single logical writer** per transcript file (no cross-process locking).
/// - `OpenFailed` indicates no transcript record bytes were written by this call
///   and existing transcript bytes were not modified by the open failure, though
///   `create_dir_all` may already have created parent directories (no general
///   zero-filesystem-mutation guarantee).
/// - `AppendWriteFailed` indicates `write_all`/`flush` failed; the file may contain
///   partial trailing bytes.
/// - `SyncFailed` indicates bytes were written and flushed, but `sync_all()` failed;
///   durability is uncertain.
/// - Parent-directory `fsync` is not performed, append atomicity is not guaranteed
///   universally across filesystems/platforms, and Windows/macOS behavior are untested.
pub fn append_record(path: &Path, record: &TranscriptRecord) -> Result<(), TranscriptError> {
    let mut line = record.to_json_line()?;
    line.push('\n');

    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err(open_err(
            path,
            io::ErrorKind::InvalidInput,
            "destination must include a file name".to_string(),
        ));
    }
    if path.is_dir() {
        return Err(open_err(
            path,
            io::ErrorKind::IsADirectory,
            "destination path is a directory".to_string(),
        ));
    }

    let inspection = inspect_transcript(path, record.session_id())?;
    let expected_seq = match &inspection.outcome {
        TranscriptLoadOutcome::Missing => 1,
        TranscriptLoadOutcome::Loaded { records } => {
            if !records.is_empty() && !inspection.ends_with_newline {
                return Err(TranscriptError::MissingTrailingNewline {
                    path: path.to_path_buf(),
                });
            }
            next_expected_sequence(records)?
        }
        TranscriptLoadOutcome::LoadedWithCorruptTail { warning, .. } => {
            return Err(TranscriptError::CorruptExistingTranscript {
                path: path.to_path_buf(),
                line_number: warning.line_number,
            });
        }
    };

    if record.sequence() != expected_seq {
        return Err(TranscriptError::InvalidSequence {
            line_number: None,
            expected: expected_seq,
            found: record.sequence(),
        });
    }

    if inspection.file_len.saturating_add(line.len() as u64) > MAX_TRANSCRIPT_BYTES {
        return Err(TranscriptError::TranscriptTooLarge {
            path: path.to_path_buf(),
            limit_bytes: MAX_TRANSCRIPT_BYTES,
        });
    }

    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).map_err(|err| open_err(path, err.kind(), err.to_string()))?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|err| open_err(path, err.kind(), err.to_string()))?;
    file.write_all(line.as_bytes())
        .map_err(|err| TranscriptError::AppendWriteFailed {
            path: path.to_path_buf(),
            kind: err.kind(),
            message: err.to_string(),
        })?;
    file.flush()
        .map_err(|err| TranscriptError::AppendWriteFailed {
            path: path.to_path_buf(),
            kind: err.kind(),
            message: err.to_string(),
        })?;
    file.sync_all().map_err(|err| TranscriptError::SyncFailed {
        path: path.to_path_buf(),
        kind: err.kind(),
        message: err.to_string(),
    })?;

    Ok(())
}

fn trim_line_ending(bytes: &[u8]) -> &[u8] {
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    bytes.strip_suffix(b"\r").unwrap_or(bytes)
}

fn read_err(path: &Path, kind: io::ErrorKind, message: String) -> TranscriptError {
    TranscriptError::ReadFailed {
        path: path.to_path_buf(),
        kind,
        message,
    }
}

fn open_err(path: &Path, kind: io::ErrorKind, message: String) -> TranscriptError {
    TranscriptError::OpenFailed {
        path: path.to_path_buf(),
        kind,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use crate::session_event::{SessionEvent, SessionEventKind};
    use tempfile::TempDir;

    const SECRET_1: &str = "POND_SENTINEL_SECRET_123";
    const SECRET_2: &str = "POND_SENTINEL_TOKEN_456";

    fn sid(raw: &str) -> SessionId {
        SessionId::new(raw).unwrap()
    }

    #[test]
    fn final_newline_matrix_covers_all_edge_cases() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-nl");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "one").unwrap();
        let r2 = TranscriptRecord::assistant_message(id.clone(), 2, "two").unwrap();
        let r3 = TranscriptRecord::user_message(id.clone(), 3, "three").unwrap();
        let l1 = r1.to_json_line().unwrap();
        let l2 = r2.to_json_line().unwrap();

        // 1. Empty file -> Loaded([]), append seq 1 allowed.
        let p_empty = tmp.path().join("01-empty.jsonl");
        fs::write(&p_empty, "").unwrap();
        assert_eq!(
            load_transcript(&p_empty, &id).unwrap(),
            TranscriptLoadOutcome::Loaded { records: vec![] }
        );
        append_record(&p_empty, &r1).unwrap();

        // 2. 1 valid + \n -> Loaded([r1]), append seq 2 allowed.
        let p_one_nl = tmp.path().join("02-one-nl.jsonl");
        fs::write(&p_one_nl, format!("{l1}\n")).unwrap();
        assert_eq!(
            load_transcript(&p_one_nl, &id).unwrap(),
            TranscriptLoadOutcome::Loaded {
                records: vec![r1.clone()]
            }
        );
        append_record(&p_one_nl, &r2).unwrap();

        // 3. 1 valid without \n -> Loaded([r1]) (NOT corrupt), append rejected with MissingTrailingNewline.
        let p_one_no_nl = tmp.path().join("03-one-no-nl.jsonl");
        fs::write(&p_one_no_nl, &l1).unwrap();
        assert_eq!(
            load_transcript(&p_one_no_nl, &id).unwrap(),
            TranscriptLoadOutcome::Loaded {
                records: vec![r1.clone()]
            }
        );
        assert!(matches!(
            append_record(&p_one_no_nl, &r2),
            Err(TranscriptError::MissingTrailingNewline { .. })
        ));
        assert_eq!(fs::read_to_string(&p_one_no_nl).unwrap(), l1);

        // 4. Multi valid without final \n -> Loaded([r1, r2]), append rejected without modifying bytes.
        let p_multi_no_nl = tmp.path().join("04-multi-no-nl.jsonl");
        let raw_multi = format!("{l1}\n{l2}");
        fs::write(&p_multi_no_nl, &raw_multi).unwrap();
        assert_eq!(
            load_transcript(&p_multi_no_nl, &id).unwrap(),
            TranscriptLoadOutcome::Loaded {
                records: vec![r1.clone(), r2.clone()]
            }
        );
        assert!(matches!(
            append_record(&p_multi_no_nl, &r3),
            Err(TranscriptError::MissingTrailingNewline { .. })
        ));
        assert_eq!(fs::read_to_string(&p_multi_no_nl).unwrap(), raw_multi);

        // 5. Malformed final without \n -> LoadedWithCorruptTail, append rejected.
        let p_bad_no_nl = tmp.path().join("05-bad-no-nl.jsonl");
        let raw_bad_no_nl = format!("{l1}\n{{\"secret\":\"{SECRET_1}");
        fs::write(&p_bad_no_nl, &raw_bad_no_nl).unwrap();
        match load_transcript(&p_bad_no_nl, &id).unwrap() {
            TranscriptLoadOutcome::LoadedWithCorruptTail { records, warning } => {
                assert_eq!(records, vec![r1.clone()]);
                assert_eq!(warning.line_number, 2);
                assert!(!format!("{warning:?}").contains(SECRET_1));
            }
            other => panic!("expected LoadedWithCorruptTail, got {other:?}"),
        }
        assert!(matches!(
            append_record(&p_bad_no_nl, &r2),
            Err(TranscriptError::CorruptExistingTranscript { line_number: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&p_bad_no_nl).unwrap(), raw_bad_no_nl);

        // 6. Malformed final WITH \n -> LoadedWithCorruptTail, append rejected.
        let p_bad_nl = tmp.path().join("06-bad-nl.jsonl");
        let raw_bad_nl = format!("{l1}\n{{broken \"{SECRET_2}\"\n");
        fs::write(&p_bad_nl, &raw_bad_nl).unwrap();
        match load_transcript(&p_bad_nl, &id).unwrap() {
            TranscriptLoadOutcome::LoadedWithCorruptTail { records, warning } => {
                assert_eq!(records, vec![r1.clone()]);
                assert_eq!(warning.line_number, 2);
                assert!(!format!("{warning:?}").contains(SECRET_2));
            }
            other => panic!("expected LoadedWithCorruptTail, got {other:?}"),
        }
        assert!(matches!(
            append_record(&p_bad_nl, &r2),
            Err(TranscriptError::CorruptExistingTranscript { line_number: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&p_bad_nl).unwrap(), raw_bad_nl);

        // 7. Whitespace-only final line -> LoadedWithCorruptTail, append rejected.
        let p_ws = tmp.path().join("07-ws.jsonl");
        let raw_ws = format!("{l1}\n   \n");
        fs::write(&p_ws, &raw_ws).unwrap();
        assert!(matches!(
            load_transcript(&p_ws, &id).unwrap(),
            TranscriptLoadOutcome::LoadedWithCorruptTail {
                warning: CorruptTailWarning { line_number: 2, .. },
                ..
            }
        ));
        assert!(matches!(
            append_record(&p_ws, &r2),
            Err(TranscriptError::CorruptExistingTranscript { line_number: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&p_ws).unwrap(), raw_ws);

        // 8. Multiple trailing blank lines -> hard error on middle blank line 2.
        let p_blanks = tmp.path().join("08-blanks.jsonl");
        let raw_blanks = format!("{l1}\n\n\n");
        fs::write(&p_blanks, &raw_blanks).unwrap();
        assert!(matches!(
            load_transcript(&p_blanks, &id),
            Err(TranscriptError::MalformedJson { line_number: 2, .. })
        ));
        assert!(matches!(
            append_record(&p_blanks, &r2),
            Err(TranscriptError::MalformedJson { line_number: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&p_blanks).unwrap(), raw_blanks);

        // 9. CRLF input -> Loaded([r1]), append allowed.
        let p_crlf = tmp.path().join("09-crlf.jsonl");
        fs::write(&p_crlf, format!("{l1}\r\n")).unwrap();
        assert_eq!(
            load_transcript(&p_crlf, &id).unwrap(),
            TranscriptLoadOutcome::Loaded {
                records: vec![r1.clone()]
            }
        );
        append_record(&p_crlf, &r2).unwrap();

        // 10. Final \n followed by partial data -> LoadedWithCorruptTail, append rejected.
        let p_partial = tmp.path().join("10-partial.jsonl");
        let raw_partial = format!("{l1}\n{{\"schema_version\":1");
        fs::write(&p_partial, &raw_partial).unwrap();
        assert!(matches!(
            load_transcript(&p_partial, &id).unwrap(),
            TranscriptLoadOutcome::LoadedWithCorruptTail {
                warning: CorruptTailWarning { line_number: 2, .. },
                ..
            }
        ));
        assert!(matches!(
            append_record(&p_partial, &r2),
            Err(TranscriptError::CorruptExistingTranscript { line_number: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&p_partial).unwrap(), raw_partial);
    }

    #[test]
    fn append_validates_existing_file_integrity_and_preserves_bytes() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-1");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "one").unwrap();
        let r2 = TranscriptRecord::assistant_message(id.clone(), 2, "two").unwrap();
        let r3 = TranscriptRecord::user_message(id.clone(), 3, "skip").unwrap();

        // Missing file rejects starting at sequence != 1 and creates no file/dir.
        let missing = tmp.path().join("no-dir").join("sess.jsonl");
        assert_eq!(
            append_record(&missing, &r2),
            Err(TranscriptError::InvalidSequence {
                line_number: None,
                expected: 1,
                found: 2,
            })
        );
        assert!(!tmp.path().join("no-dir").exists());

        // Wrong session existing file.
        let wrong = tmp.path().join("wrong.jsonl");
        let other = TranscriptRecord::user_message(sid("sess-2"), 1, "other").unwrap();
        let wrong_raw = format!("{}\n", other.to_json_line().unwrap());
        fs::write(&wrong, &wrong_raw).unwrap();
        assert_eq!(
            append_record(&wrong, &r2),
            Err(TranscriptError::SessionMismatch { line_number: 1 })
        );
        assert_eq!(fs::read_to_string(&wrong).unwrap(), wrong_raw);

        // Unsupported existing schema version.
        let bad_ver = tmp.path().join("bad-ver.jsonl");
        let bad_ver_raw = "{\"schema_version\":2,\"session_id\":\"sess-1\",\"sequence\":1,\"kind\":\"user_message\",\"text\":\"x\"}\n";
        fs::write(&bad_ver, bad_ver_raw).unwrap();
        assert_eq!(
            append_record(&bad_ver, &r2),
            Err(TranscriptError::UnsupportedSchemaVersion {
                line_number: 1,
                found: 2,
                supported: 1,
            })
        );
        assert_eq!(fs::read_to_string(&bad_ver).unwrap(), bad_ver_raw);

        // Duplicate sequence and skipped sequence.
        let seq_file = tmp.path().join("seq.jsonl");
        let seq_raw = format!("{}\n", r1.to_json_line().unwrap());
        fs::write(&seq_file, &seq_raw).unwrap();
        assert_eq!(
            append_record(&seq_file, &r1),
            Err(TranscriptError::InvalidSequence {
                line_number: None,
                expected: 2,
                found: 1,
            })
        );
        assert_eq!(
            append_record(&seq_file, &r3),
            Err(TranscriptError::InvalidSequence {
                line_number: None,
                expected: 2,
                found: 3,
            })
        );
        assert_eq!(fs::read_to_string(&seq_file).unwrap(), seq_raw);
    }

    #[test]
    fn final_line_semantic_and_integrity_errors_remain_hard_errors() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-hard");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "ok").unwrap();
        let l1 = r1.to_json_line().unwrap();

        let cases = [
            (
                format!(
                    "{l1}\n{{\"schema_version\":9,\"session_id\":\"sess-hard\",\"sequence\":2,\"kind\":\"assistant_message\",\"text\":\"hi\"}}"
                ),
                "unsupported schema",
            ),
            (
                format!(
                    "{l1}\n{{\"schema_version\":1,\"session_id\":\"sess-hard\",\"sequence\":2,\"kind\":\"assistant_message\",\"text\":\"hi\",\"api_key\":\"{SECRET_1}\"}}"
                ),
                "unknown field",
            ),
            (
                format!(
                    "{l1}\n{{\"schema_version\":1,\"session_id\":\"sess-hard\",\"session_id\":\"sess-2\",\"sequence\":2,\"kind\":\"assistant_message\",\"text\":\"hi\"}}"
                ),
                "duplicate field",
            ),
            (
                format!(
                    "{l1}\n{{\"schema_version\":1,\"session_id\":\"sess-other\",\"sequence\":2,\"kind\":\"assistant_message\",\"text\":\"hi\"}}"
                ),
                "session mismatch",
            ),
            (
                format!(
                    "{l1}\n{{\"schema_version\":1,\"session_id\":\"sess-hard\",\"sequence\":4,\"kind\":\"assistant_message\",\"text\":\"hi\"}}"
                ),
                "skipped sequence",
            ),
            (format!("{l1}\n[1,2,3]"), "non-object JSON"),
        ];

        for (i, (raw, label)) in cases.into_iter().enumerate() {
            let path = tmp.path().join(format!("hard-{i}.jsonl"));
            fs::write(&path, &raw).unwrap();
            let err = load_transcript(&path, &id).expect_err(label);
            assert!(!err.to_string().contains(SECRET_1));
            assert!(!format!("{err:?}").contains(SECRET_1));
        }

        // Invalid UTF-8 on final line.
        let utf8_path = tmp.path().join("hard-utf8.jsonl");
        let mut bytes = format!("{l1}\n").into_bytes();
        bytes.extend_from_slice(&[0xFF, 0xFE]);
        fs::write(&utf8_path, &bytes).unwrap();
        assert_eq!(
            load_transcript(&utf8_path, &id),
            Err(TranscriptError::InvalidUtf8 { line_number: 2 })
        );

        // Oversized malformed trailing line remains hard RecordTooLarge (never CorruptTailWarning).
        let huge_tail = tmp.path().join("hard-huge-tail.jsonl");
        let mut huge_bytes = format!("{l1}\n").into_bytes();
        huge_bytes.extend(vec![b'{'; MAX_RECORD_BYTES + 1]);
        fs::write(&huge_tail, &huge_bytes).unwrap();
        assert_eq!(
            load_transcript(&huge_tail, &id),
            Err(TranscriptError::RecordTooLarge {
                line_number: Some(2),
                limit_bytes: MAX_RECORD_BYTES,
            })
        );
    }

    #[test]
    fn append_reload_and_session_continuation_round_trip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("sessions").join("sess-1.jsonl");
        let id = sid("sess-1");

        let mut session = Session::new(id.clone());
        session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::Start,
            })
            .unwrap();
        session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::Initialized,
            })
            .unwrap();

        let u1 = session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::SubmitPrompt {
                    text: "Hello Pond".to_string(),
                },
            })
            .unwrap()
            .persist_record
            .unwrap();
        append_record(&path, &u1).unwrap();

        session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::TextChunk {
                    delta: "Hi user.".to_string(),
                },
            })
            .unwrap();
        let a1 = session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::Completed,
            })
            .unwrap()
            .persist_record
            .unwrap();
        append_record(&path, &a1).unwrap();

        let outcome = load_transcript(&path, &id).unwrap();
        assert_eq!(outcome.next_expected_sequence().unwrap(), 3);
        let reloaded = outcome.records().to_vec();
        assert_eq!(reloaded, vec![u1, a1]);

        let mut next = Session::from_reloaded(id.clone(), &reloaded).unwrap();
        next.apply(SessionEvent {
            session_id: id.clone(),
            kind: SessionEventKind::Start,
        })
        .unwrap();
        next.apply(SessionEvent {
            session_id: id.clone(),
            kind: SessionEventKind::Initialized,
        })
        .unwrap();
        let u2 = next
            .apply(SessionEvent {
                session_id: id,
                kind: SessionEventKind::SubmitPrompt {
                    text: "Follow-up".to_string(),
                },
            })
            .unwrap()
            .persist_record
            .unwrap();
        assert_eq!(u2.sequence(), 3);
        append_record(&path, &u2).unwrap();
    }

    #[test]
    fn enforces_file_size_boundaries_and_reducer_independence() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-lim");

        // File exactly at MAX_TRANSCRIPT_BYTES passes size guard (fails only on syntax).
        let at_limit = tmp.path().join("at-limit.jsonl");
        let f1 = File::create(&at_limit).unwrap();
        f1.set_len(MAX_TRANSCRIPT_BYTES).unwrap();
        assert!(!matches!(
            load_transcript(&at_limit, &id),
            Err(TranscriptError::TranscriptTooLarge { .. })
        ));

        // File 1 byte over MAX_TRANSCRIPT_BYTES fails immediately before reading.
        let over_limit = tmp.path().join("over-limit.jsonl");
        let f2 = File::create(&over_limit).unwrap();
        f2.set_len(MAX_TRANSCRIPT_BYTES + 1).unwrap();
        assert_eq!(
            load_transcript(&over_limit, &id),
            Err(TranscriptError::TranscriptTooLarge {
                path: over_limit,
                limit_bytes: MAX_TRANSCRIPT_BYTES,
            })
        );

        // Simulated persistence failure does not mutate Session lifecycle into Error.
        let mut session = Session::new(id.clone());
        session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::Start,
            })
            .unwrap();
        session
            .apply(SessionEvent {
                session_id: id.clone(),
                kind: SessionEventKind::Initialized,
            })
            .unwrap();
        let outcome = session
            .apply(SessionEvent {
                session_id: id,
                kind: SessionEventKind::SubmitPrompt {
                    text: "persist fails".to_string(),
                },
            })
            .unwrap();
        let persist_err = append_record(tmp.path(), &outcome.persist_record.unwrap()).unwrap_err();
        assert!(matches!(
            persist_err,
            TranscriptError::OpenFailed {
                kind: io::ErrorKind::IsADirectory,
                ..
            }
        ));
        assert_eq!(
            session.phase(),
            crate::session_event::SessionPhase::Streaming
        );
        assert!(session.last_error().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn append_failure_on_readonly_file_reports_open_failed_and_preserves_bytes() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("sess.jsonl");
        let id = sid("sess-ro");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "initial").unwrap();
        append_record(&path, &r1).unwrap();
        let original = fs::read_to_string(&path).unwrap();

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o444);
        fs::set_permissions(&path, perms).unwrap();

        let r2 = TranscriptRecord::assistant_message(id, 2, "second").unwrap();
        let res = append_record(&path, &r2);

        let mut restore = fs::metadata(&path).unwrap().permissions();
        restore.set_mode(0o644);
        fs::set_permissions(&path, restore).unwrap();

        let euid_is_zero = fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .and_then(|l| l.split_whitespace().nth(2))
                    .map(|euid| euid == "0")
            })
            .unwrap_or(false);
        if !euid_is_zero {
            assert!(matches!(res, Err(TranscriptError::OpenFailed { .. })));
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
    }
}
