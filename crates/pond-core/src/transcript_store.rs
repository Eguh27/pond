use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::session_event::SessionId;
use crate::transcript::{
    MAX_RECORD_BYTES, MAX_TRANSCRIPT_BYTES, TranscriptError, TranscriptRecord,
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

/// Loads a single-session JSONL transcript from an explicit caller-supplied path.
///
/// Missing files return `TranscriptLoadOutcome::Missing` without creating files
/// or directories. A malformed or incomplete **final** JSONL line returns the valid
/// preceding records alongside an explicit `CorruptTailWarning` without modifying,
/// truncating, or repairing the file. Malformed middle lines, invalid UTF-8,
/// unsupported schema versions, unknown/disallowed fields, session mismatches,
/// non-monotonic sequences, and size overflows are hard errors.
pub fn load_transcript(
    path: &Path,
    expected_session: &SessionId,
) -> Result<TranscriptLoadOutcome, TranscriptError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(TranscriptLoadOutcome::Missing);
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
    if metadata.len() > MAX_TRANSCRIPT_BYTES {
        return Err(TranscriptError::TranscriptTooLarge {
            path: path.to_path_buf(),
            limit_bytes: MAX_TRANSCRIPT_BYTES,
        });
    }

    let mut reader = BufReader::new(file);
    let mut records = Vec::new();
    let mut total_bytes = 0u64;
    let mut line_number = 0usize;
    let mut last_seq = 0u64;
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

        let ended_with_newline = raw_buf.ends_with(b"\n");
        let content_bytes = trim_line_ending(&raw_buf);
        if content_bytes.len() > MAX_RECORD_BYTES
            || (!ended_with_newline && bytes_read as u64 == read_limit)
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
                if record.session_id != *expected_session {
                    return Err(TranscriptError::SessionMismatch { line_number });
                }
                if record.sequence <= last_seq {
                    return Err(TranscriptError::NonMonotonicSequence {
                        line_number,
                        sequence: record.sequence,
                    });
                }
                last_seq = record.sequence;
                records.push(record);
            }
            Err(TranscriptError::MalformedJson {
                line_number,
                reason,
            }) if is_last_line => {
                return Ok(TranscriptLoadOutcome::LoadedWithCorruptTail {
                    records,
                    warning: CorruptTailWarning {
                        line_number,
                        reason,
                    },
                });
            }
            Err(err) => return Err(err),
        }
    }

    Ok(TranscriptLoadOutcome::Loaded { records })
}

/// Appends one validated versioned transcript record to an explicit JSONL file path.
///
/// Assumes a single writer per transcript file (no cross-process file lock is used).
/// Parent directories are created only during an explicit append. If an existing
/// non-empty file does not end with `\n`, append fails with `IncompleteExistingTail`
/// without modifying or truncating the file.
///
/// Guarantee distinctions:
/// - File-content flush: calls `flush()` and `sync_all()` on the appended file.
/// - Append atomicity: not guaranteed universally across filesystems or platforms.
/// - Crash durability: parent-directory `fsync` is not performed, so full durability
///   of directory-entry creation across sudden power loss is not claimed.
/// - Platform verification: Windows and macOS behavior remain untested.
pub fn append_record(path: &Path, record: &TranscriptRecord) -> Result<(), TranscriptError> {
    let mut line = record.to_json_line()?;
    line.push('\n');

    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err(write_err(
            path,
            io::ErrorKind::InvalidInput,
            "destination must include a file name".to_string(),
        ));
    }
    if path.is_dir() {
        return Err(write_err(
            path,
            io::ErrorKind::IsADirectory,
            "destination path is a directory".to_string(),
        ));
    }

    if path.exists() {
        let mut existing =
            File::open(path).map_err(|err| write_err(path, err.kind(), err.to_string()))?;
        let existing_len = existing
            .metadata()
            .map_err(|err| write_err(path, err.kind(), err.to_string()))?
            .len();
        if existing_len.saturating_add(line.len() as u64) > MAX_TRANSCRIPT_BYTES {
            return Err(TranscriptError::TranscriptTooLarge {
                path: path.to_path_buf(),
                limit_bytes: MAX_TRANSCRIPT_BYTES,
            });
        }
        if existing_len > 0 {
            existing
                .seek(SeekFrom::End(-1))
                .map_err(|err| write_err(path, err.kind(), err.to_string()))?;
            let mut last_byte = [0u8; 1];
            existing
                .read_exact(&mut last_byte)
                .map_err(|err| write_err(path, err.kind(), err.to_string()))?;
            if last_byte[0] != b'\n' {
                return Err(TranscriptError::IncompleteExistingTail {
                    path: path.to_path_buf(),
                });
            }
        }
    }

    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).map_err(|err| write_err(path, err.kind(), err.to_string()))?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|err| write_err(path, err.kind(), err.to_string()))?;
    file.write_all(line.as_bytes())
        .map_err(|err| write_err(path, err.kind(), err.to_string()))?;
    file.flush()
        .map_err(|err| write_err(path, err.kind(), err.to_string()))?;
    file.sync_all()
        .map_err(|err| write_err(path, err.kind(), err.to_string()))?;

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

fn write_err(path: &Path, kind: io::ErrorKind, message: String) -> TranscriptError {
    TranscriptError::WriteFailed {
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

    fn sid(raw: &str) -> SessionId {
        SessionId::new(raw).unwrap()
    }

    #[test]
    fn missing_and_empty_transcripts_do_not_create_dirs_or_fail() {
        let tmp = TempDir::new().unwrap();
        let nested = tmp.path().join("absent").join("sess.jsonl");
        let id = sid("sess-empty");

        assert_eq!(
            load_transcript(&nested, &id).unwrap(),
            TranscriptLoadOutcome::Missing
        );
        assert!(!tmp.path().join("absent").exists());

        let empty = tmp.path().join("empty.jsonl");
        fs::write(&empty, b"").unwrap();
        assert_eq!(
            load_transcript(&empty, &id).unwrap(),
            TranscriptLoadOutcome::Loaded { records: vec![] }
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

        // Simulate restart reload.
        let reloaded = match load_transcript(&path, &id).unwrap() {
            TranscriptLoadOutcome::Loaded { records } => records,
            other => panic!("expected Loaded, got {other:?}"),
        };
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
        assert_eq!(u2.sequence, 3);
        append_record(&path, &u2).unwrap();
    }

    #[test]
    fn corrupt_final_line_returns_warning_without_modifying_file() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("tail.jsonl");
        let id = sid("sess-tail");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "valid first");
        let secret = "sk-test-TAIL-SECRET-777";
        let raw = format!(
            "{}\n{{\"schema_version\":1,\"session_id\":\"sess-tail\",\"text\":\"{secret}",
            r1.to_json_line().unwrap()
        );
        fs::write(&path, &raw).unwrap();

        let outcome = load_transcript(&path, &id).unwrap();
        match outcome {
            TranscriptLoadOutcome::LoadedWithCorruptTail { records, warning } => {
                assert_eq!(records, vec![r1.clone()]);
                assert_eq!(warning.line_number, 2);
                assert!(!format!("{warning:?}").contains(secret));
            }
            other => panic!("expected LoadedWithCorruptTail, got {other:?}"),
        }

        // File must not be auto-truncated or repaired.
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);

        // Appending onto an incomplete tail must fail without mutating the file.
        let r2 = TranscriptRecord::assistant_message(id, 2, "next");
        assert!(matches!(
            append_record(&path, &r2),
            Err(TranscriptError::IncompleteExistingTail { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    }

    #[test]
    fn rejects_middle_corruption_mismatch_duplicates_version_and_utf8() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-err");

        let middle_bad = tmp.path().join("middle.jsonl");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "one");
        let r2 = TranscriptRecord::assistant_message(id.clone(), 2, "two");
        fs::write(
            &middle_bad,
            format!(
                "{}\n{{not json\n{}\n",
                r1.to_json_line().unwrap(),
                r2.to_json_line().unwrap()
            ),
        )
        .unwrap();
        assert!(matches!(
            load_transcript(&middle_bad, &id),
            Err(TranscriptError::MalformedJson { line_number: 2, .. })
        ));

        let mismatch = tmp.path().join("mismatch.jsonl");
        let other_rec = TranscriptRecord::user_message(sid("sess-other"), 1, "oops");
        fs::write(
            &mismatch,
            format!("{}\n", other_rec.to_json_line().unwrap()),
        )
        .unwrap();
        assert_eq!(
            load_transcript(&mismatch, &id),
            Err(TranscriptError::SessionMismatch { line_number: 1 })
        );

        let dup = tmp.path().join("dup.jsonl");
        let r1_dup = TranscriptRecord::assistant_message(id.clone(), 1, "dup seq");
        fs::write(
            &dup,
            format!(
                "{}\n{}\n",
                r1.to_json_line().unwrap(),
                r1_dup.to_json_line().unwrap()
            ),
        )
        .unwrap();
        assert_eq!(
            load_transcript(&dup, &id),
            Err(TranscriptError::NonMonotonicSequence {
                line_number: 2,
                sequence: 1,
            })
        );

        let bad_ver = tmp.path().join("bad-ver.jsonl");
        fs::write(
            &bad_ver,
            r#"{"schema_version":2,"session_id":"sess-err","sequence":1,"kind":"user_message","text":"hi"}
"#,
        )
        .unwrap();
        assert_eq!(
            load_transcript(&bad_ver, &id),
            Err(TranscriptError::UnsupportedSchemaVersion {
                line_number: 1,
                found: 2,
                supported: 1,
            })
        );

        let bad_utf8 = tmp.path().join("bad-utf8.jsonl");
        fs::write(&bad_utf8, [0xFF, 0xFE, b'\n']).unwrap();
        assert_eq!(
            load_transcript(&bad_utf8, &id),
            Err(TranscriptError::InvalidUtf8 { line_number: 1 })
        );
    }

    #[test]
    fn enforces_record_and_file_size_limits_and_path_errors() {
        let tmp = TempDir::new().unwrap();
        let id = sid("sess-lim");

        let huge_line = tmp.path().join("huge-line.jsonl");
        fs::write(&huge_line, vec![b'a'; MAX_RECORD_BYTES + 10]).unwrap();
        assert_eq!(
            load_transcript(&huge_line, &id),
            Err(TranscriptError::RecordTooLarge {
                line_number: Some(1),
                limit_bytes: MAX_RECORD_BYTES,
            })
        );

        let huge_file = tmp.path().join("huge-file.jsonl");
        let f = File::create(&huge_file).unwrap();
        f.set_len(MAX_TRANSCRIPT_BYTES + 1).unwrap();
        assert_eq!(
            load_transcript(&huge_file, &id),
            Err(TranscriptError::TranscriptTooLarge {
                path: huge_file,
                limit_bytes: MAX_TRANSCRIPT_BYTES,
            })
        );

        assert!(matches!(
            load_transcript(tmp.path(), &id),
            Err(TranscriptError::ReadFailed {
                kind: io::ErrorKind::IsADirectory,
                ..
            })
        ));

        let rec = TranscriptRecord::user_message(id, 1, "hi");
        assert!(matches!(
            append_record(tmp.path(), &rec),
            Err(TranscriptError::WriteFailed {
                kind: io::ErrorKind::IsADirectory,
                ..
            })
        ));
        assert!(matches!(
            append_record(Path::new(""), &rec),
            Err(TranscriptError::WriteFailed {
                kind: io::ErrorKind::InvalidInput,
                ..
            })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn append_failure_on_readonly_file_does_not_mutate_file() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("sess.jsonl");
        let id = sid("sess-ro");
        let r1 = TranscriptRecord::user_message(id.clone(), 1, "initial");
        append_record(&path, &r1).unwrap();
        let original = fs::read_to_string(&path).unwrap();

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o444);
        fs::set_permissions(&path, perms).unwrap();

        let r2 = TranscriptRecord::assistant_message(id, 2, "second");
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
            assert!(matches!(res, Err(TranscriptError::WriteFailed { .. })));
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
    }
}
