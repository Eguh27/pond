use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::PathBuf;

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

use crate::session_event::{MAX_ASSISTANT_TEXT_BYTES, SessionId};

pub const TRANSCRIPT_SCHEMA_VERSION: u32 = 1;
pub const MAX_RECORD_BYTES: usize = 300 * 1024;
pub const MAX_TRANSCRIPT_BYTES: u64 = 16 * 1024 * 1024;

const ALLOWED_KEYS: &[&str] = &["schema_version", "session_id", "sequence", "kind", "text"];

/// Durable user-facing transcript record kinds.
///
/// Runtime reasoning (`ThoughtChunk`), tool activity, raw tool inputs/outputs,
/// permission events, streaming deltas, and cancelled partial text are excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptEntryKind {
    UserMessage,
    AssistantMessage,
}

impl TranscriptEntryKind {
    fn parse_id(value: &str) -> Option<Self> {
        match value {
            "user_message" => Some(TranscriptEntryKind::UserMessage),
            "assistant_message" => Some(TranscriptEntryKind::AssistantMessage),
            _ => None,
        }
    }
}

/// Versioned durable transcript record serialized as one JSONL line.
///
/// Fields are private so callers cannot construct invalid schema versions,
/// zero sequences, or empty/oversized message records directly.
/// Enforces a non-secret schema and rejects unknown/duplicate fields; this is
/// not a general-purpose secret scanner for arbitrary user or assistant text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranscriptRecord {
    schema_version: u32,
    session_id: SessionId,
    sequence: u64,
    kind: TranscriptEntryKind,
    text: String,
}

impl TranscriptRecord {
    pub fn user_message(
        session_id: SessionId,
        sequence: u64,
        text: impl Into<String>,
    ) -> Result<Self, TranscriptError> {
        Self::build(
            session_id,
            sequence,
            TranscriptEntryKind::UserMessage,
            text.into(),
        )
    }

    pub fn assistant_message(
        session_id: SessionId,
        sequence: u64,
        text: impl Into<String>,
    ) -> Result<Self, TranscriptError> {
        Self::build(
            session_id,
            sequence,
            TranscriptEntryKind::AssistantMessage,
            text.into(),
        )
    }

    fn build(
        session_id: SessionId,
        sequence: u64,
        kind: TranscriptEntryKind,
        text: String,
    ) -> Result<Self, TranscriptError> {
        let record = Self {
            schema_version: TRANSCRIPT_SCHEMA_VERSION,
            session_id,
            sequence,
            kind,
            text,
        };
        record.validate()?;
        Ok(record)
    }

    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    pub fn session_id(&self) -> &SessionId {
        &self.session_id
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn kind(&self) -> TranscriptEntryKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn validate(&self) -> Result<(), TranscriptError> {
        if self.schema_version != TRANSCRIPT_SCHEMA_VERSION {
            return Err(TranscriptError::UnsupportedSchemaVersion {
                line_number: 0,
                found: self.schema_version,
                supported: TRANSCRIPT_SCHEMA_VERSION,
            });
        }
        if self.sequence == 0 {
            return Err(TranscriptError::InvalidSequence {
                line_number: None,
                expected: 1,
                found: 0,
            });
        }
        if self.text.is_empty() {
            return Err(TranscriptError::InvalidSchema {
                line_number: 0,
                field: "text",
                reason: "must not be empty",
            });
        }
        if self.text.len() > MAX_ASSISTANT_TEXT_BYTES {
            return Err(TranscriptError::RecordTooLarge {
                line_number: None,
                limit_bytes: MAX_ASSISTANT_TEXT_BYTES,
            });
        }
        Ok(())
    }

    /// Parses and strictly validates one JSONL record without echoing raw JSON or values.
    ///
    /// Uses a strict duplicate-rejecting deserializer so duplicate keys cannot use
    /// first-wins or last-wins semantics. Non-object valid JSON values are hard schema
    /// errors rather than recoverable syntax corruption.
    pub fn from_json_line(line: &str, line_number: usize) -> Result<Self, TranscriptError> {
        if line.len() > MAX_RECORD_BYTES {
            return Err(TranscriptError::RecordTooLarge {
                line_number: Some(line_number),
                limit_bytes: MAX_RECORD_BYTES,
            });
        }

        let mut deserializer = serde_json::Deserializer::from_str(line);
        let parsed = match StrictJson::deserialize(&mut deserializer) {
            Ok(value) => value,
            Err(err) => {
                if let Some(dup_field) = err.to_string().strip_prefix(DUP_KEY_MARKER) {
                    let field = dup_field
                        .split(" at line")
                        .next()
                        .unwrap_or("unknown")
                        .to_string();
                    return Err(TranscriptError::DuplicateField { line_number, field });
                }
                return Err(TranscriptError::MalformedJson {
                    line_number,
                    reason: classify_json_error(err.classify()),
                });
            }
        };

        // Reject trailing tokens after the JSON value.
        deserializer
            .end()
            .map_err(|err| TranscriptError::MalformedJson {
                line_number,
                reason: classify_json_error(err.classify()),
            })?;

        let StrictJson::Object(object) = parsed else {
            return Err(TranscriptError::InvalidSchema {
                line_number,
                field: "record",
                reason: "expected JSON object",
            });
        };

        let schema_version = parse_schema_version(&object, line_number)?;

        if let Some(unknown) = find_unknown_field(&object) {
            return Err(TranscriptError::UnknownField {
                line_number,
                field: unknown,
            });
        }

        let session_id = parse_session_id(&object, line_number)?;
        let sequence = parse_sequence(&object, line_number)?;
        let kind = parse_kind(&object, line_number)?;
        let text = parse_text(&object, line_number)?;

        let record = Self {
            schema_version,
            session_id,
            sequence,
            kind,
            text,
        };
        record
            .validate()
            .map_err(|err| with_line(err, line_number))?;
        Ok(record)
    }

    pub fn to_json_line(&self) -> Result<String, TranscriptError> {
        self.validate()?;
        let line = serde_json::to_string(self).map_err(|_| TranscriptError::SerializeFailed {
            reason: "JSON serialization failed",
        })?;
        if line.len() > MAX_RECORD_BYTES {
            return Err(TranscriptError::RecordTooLarge {
                line_number: None,
                limit_bytes: MAX_RECORD_BYTES,
            });
        }
        if line.contains('\n') || line.contains('\r') {
            return Err(TranscriptError::SerializeFailed {
                reason: "serialized record contained unescaped newline",
            });
        }
        Ok(line)
    }
}

/// Computes the next contiguous 1-based sequence number from a validated record slice.
pub fn next_expected_sequence(records: &[TranscriptRecord]) -> Result<u64, TranscriptError> {
    let mut expected = 1u64;
    for (idx, record) in records.iter().enumerate() {
        let line_number = idx + 1;
        if record.sequence != expected {
            return Err(TranscriptError::InvalidSequence {
                line_number: Some(line_number),
                expected,
                found: record.sequence,
            });
        }
        expected = record
            .sequence
            .checked_add(1)
            .ok_or(TranscriptError::SequenceOverflow)?;
    }
    Ok(expected)
}

const DUP_KEY_MARKER: &str = "__POND_DUP_KEY__:";

enum StrictJson {
    Null,
    Bool,
    UInt(u64),
    Int,
    Float,
    String(String),
    Array,
    Object(BTreeMap<String, StrictJson>),
}

impl<'de> Deserialize<'de> for StrictJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrictVisitor;

        impl<'de> Visitor<'de> for StrictVisitor {
            type Value = StrictJson;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a valid JSON value without duplicate object keys")
            }

            fn visit_bool<E: de::Error>(self, _v: bool) -> Result<Self::Value, E> {
                Ok(StrictJson::Bool)
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(StrictJson::UInt(v))
            }

            fn visit_i64<E: de::Error>(self, _v: i64) -> Result<Self::Value, E> {
                Ok(StrictJson::Int)
            }

            fn visit_f64<E: de::Error>(self, _v: f64) -> Result<Self::Value, E> {
                Ok(StrictJson::Float)
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(StrictJson::String(v.to_string()))
            }

            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(StrictJson::String(v))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictJson::Null)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<StrictJson>()?.is_some() {}
                Ok(StrictJson::Array)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if entries.contains_key(&key) {
                        return Err(de::Error::custom(format!("{DUP_KEY_MARKER}{key}")));
                    }
                    let value = map.next_value()?;
                    entries.insert(key, value);
                }
                Ok(StrictJson::Object(entries))
            }
        }

        deserializer.deserialize_any(StrictVisitor)
    }
}

fn classify_json_error(category: serde_json::error::Category) -> &'static str {
    match category {
        serde_json::error::Category::Eof => "unexpected end of JSON input",
        serde_json::error::Category::Syntax => "invalid JSON syntax",
        serde_json::error::Category::Data => "invalid JSON value",
        serde_json::error::Category::Io => "JSON reader error",
    }
}

fn with_line(err: TranscriptError, line_number: usize) -> TranscriptError {
    match err {
        TranscriptError::UnsupportedSchemaVersion {
            found, supported, ..
        } => TranscriptError::UnsupportedSchemaVersion {
            line_number,
            found,
            supported,
        },
        TranscriptError::InvalidSchema { field, reason, .. } => TranscriptError::InvalidSchema {
            line_number,
            field,
            reason,
        },
        TranscriptError::InvalidSequence {
            expected, found, ..
        } => TranscriptError::InvalidSequence {
            line_number: Some(line_number),
            expected,
            found,
        },
        TranscriptError::RecordTooLarge { limit_bytes, .. } => TranscriptError::RecordTooLarge {
            line_number: Some(line_number),
            limit_bytes,
        },
        other => other,
    }
}

fn parse_schema_version(
    object: &BTreeMap<String, StrictJson>,
    line_number: usize,
) -> Result<u32, TranscriptError> {
    let value = object
        .get("schema_version")
        .ok_or(TranscriptError::MissingSchemaVersion { line_number })?;
    let StrictJson::UInt(num) = *value else {
        return Err(TranscriptError::InvalidSchema {
            line_number,
            field: "schema_version",
            reason: "expected unsigned integer",
        });
    };
    let version = u32::try_from(num).map_err(|_| TranscriptError::InvalidSchema {
        line_number,
        field: "schema_version",
        reason: "expected unsigned integer",
    })?;
    if version != TRANSCRIPT_SCHEMA_VERSION {
        return Err(TranscriptError::UnsupportedSchemaVersion {
            line_number,
            found: version,
            supported: TRANSCRIPT_SCHEMA_VERSION,
        });
    }
    Ok(version)
}

fn find_unknown_field(object: &BTreeMap<String, StrictJson>) -> Option<String> {
    for (key, value) in object {
        if !ALLOWED_KEYS.contains(&key.as_str()) {
            return Some(nested_field_path(key, value));
        }
    }
    None
}

fn nested_field_path(prefix: &str, value: &StrictJson) -> String {
    if let StrictJson::Object(sub) = value
        && let Some((child_key, child_value)) = sub.iter().next()
    {
        return nested_field_path(&format!("{prefix}.{child_key}"), child_value);
    }
    prefix.to_string()
}

fn parse_session_id(
    object: &BTreeMap<String, StrictJson>,
    line_number: usize,
) -> Result<SessionId, TranscriptError> {
    let value = object
        .get("session_id")
        .ok_or(TranscriptError::InvalidSchema {
            line_number,
            field: "session_id",
            reason: "missing required field",
        })?;
    let StrictJson::String(raw) = value else {
        return Err(TranscriptError::InvalidSchema {
            line_number,
            field: "session_id",
            reason: "expected string",
        });
    };
    SessionId::new(raw).map_err(|_| TranscriptError::InvalidSchema {
        line_number,
        field: "session_id",
        reason: "failed session id validation",
    })
}

fn parse_sequence(
    object: &BTreeMap<String, StrictJson>,
    line_number: usize,
) -> Result<u64, TranscriptError> {
    let value = object
        .get("sequence")
        .ok_or(TranscriptError::InvalidSchema {
            line_number,
            field: "sequence",
            reason: "missing required field",
        })?;
    let StrictJson::UInt(seq) = *value else {
        return Err(TranscriptError::InvalidSchema {
            line_number,
            field: "sequence",
            reason: "expected unsigned integer",
        });
    };
    if seq == 0 {
        return Err(TranscriptError::InvalidSequence {
            line_number: Some(line_number),
            expected: 1,
            found: 0,
        });
    }
    Ok(seq)
}

fn parse_kind(
    object: &BTreeMap<String, StrictJson>,
    line_number: usize,
) -> Result<TranscriptEntryKind, TranscriptError> {
    let value = object.get("kind").ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "kind",
        reason: "missing required field",
    })?;
    let StrictJson::String(raw) = value else {
        return Err(TranscriptError::InvalidSchema {
            line_number,
            field: "kind",
            reason: "expected string",
        });
    };
    TranscriptEntryKind::parse_id(raw).ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "kind",
        reason: "unsupported entry kind",
    })
}

fn parse_text(
    object: &BTreeMap<String, StrictJson>,
    line_number: usize,
) -> Result<String, TranscriptError> {
    let value = object.get("text").ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "text",
        reason: "missing required field",
    })?;
    let StrictJson::String(raw) = value else {
        return Err(TranscriptError::InvalidSchema {
            line_number,
            field: "text",
            reason: "expected string",
        });
    };
    Ok(raw.clone())
}

/// Typed transcript parsing and persistence errors. Never echoes raw JSON lines or secrets.
///
/// Append error variants distinguish:
/// - `OpenFailed`: no transcript record bytes were written by the failing call and existing transcript bytes were not modified, though parent-directory creation (`create_dir_all`) may already have occurred (no general zero-filesystem-mutation guarantee).
/// - `AppendWriteFailed`: write/flush failure where the file may contain partial trailing bytes.
/// - `SyncFailed`: bytes were written and flushed, but `sync_all()` failed so durability is uncertain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptError {
    ReadFailed {
        path: PathBuf,
        kind: io::ErrorKind,
        message: String,
    },
    OpenFailed {
        path: PathBuf,
        kind: io::ErrorKind,
        message: String,
    },
    AppendWriteFailed {
        path: PathBuf,
        kind: io::ErrorKind,
        message: String,
    },
    SyncFailed {
        path: PathBuf,
        kind: io::ErrorKind,
        message: String,
    },
    InvalidUtf8 {
        line_number: usize,
    },
    MalformedJson {
        line_number: usize,
        reason: &'static str,
    },
    MissingSchemaVersion {
        line_number: usize,
    },
    InvalidSchema {
        line_number: usize,
        field: &'static str,
        reason: &'static str,
    },
    UnsupportedSchemaVersion {
        line_number: usize,
        found: u32,
        supported: u32,
    },
    UnknownField {
        line_number: usize,
        field: String,
    },
    DuplicateField {
        line_number: usize,
        field: String,
    },
    SessionMismatch {
        line_number: usize,
    },
    InvalidSequence {
        line_number: Option<usize>,
        expected: u64,
        found: u64,
    },
    SequenceOverflow,
    RecordTooLarge {
        line_number: Option<usize>,
        limit_bytes: usize,
    },
    TranscriptTooLarge {
        path: PathBuf,
        limit_bytes: u64,
    },
    MissingTrailingNewline {
        path: PathBuf,
    },
    CorruptExistingTranscript {
        path: PathBuf,
        line_number: usize,
    },
    SerializeFailed {
        reason: &'static str,
    },
}

impl fmt::Display for TranscriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TranscriptError::ReadFailed { path, message, .. } => {
                write!(
                    f,
                    "failed to read transcript at {}: {message}",
                    path.display()
                )
            }
            TranscriptError::OpenFailed { path, message, .. } => {
                write!(
                    f,
                    "failed to open transcript for append at {}: {message}",
                    path.display()
                )
            }
            TranscriptError::AppendWriteFailed { path, message, .. } => {
                write!(
                    f,
                    "failed while appending to transcript at {} (file may contain partial bytes): {message}",
                    path.display()
                )
            }
            TranscriptError::SyncFailed { path, message, .. } => {
                write!(
                    f,
                    "failed to sync transcript at {} (bytes were written, durability uncertain): {message}",
                    path.display()
                )
            }
            TranscriptError::InvalidUtf8 { line_number } => {
                write!(f, "invalid UTF-8 in transcript at line {line_number}")
            }
            TranscriptError::MalformedJson {
                line_number,
                reason,
            } => {
                write!(f, "malformed JSON at line {line_number}: {reason}")
            }
            TranscriptError::MissingSchemaVersion { line_number } => {
                write!(
                    f,
                    "missing required field `schema_version` at line {line_number}"
                )
            }
            TranscriptError::InvalidSchema {
                line_number,
                field,
                reason,
            } => {
                write!(f, "invalid field `{field}` at line {line_number}: {reason}")
            }
            TranscriptError::UnsupportedSchemaVersion {
                line_number,
                found,
                supported,
            } => {
                write!(
                    f,
                    "unsupported transcript schema_version {found} at line {line_number} (supported: {supported})"
                )
            }
            TranscriptError::UnknownField { line_number, field } => {
                write!(
                    f,
                    "unknown or disallowed transcript field `{field}` at line {line_number}"
                )
            }
            TranscriptError::DuplicateField { line_number, field } => {
                write!(
                    f,
                    "duplicate transcript field `{field}` at line {line_number}"
                )
            }
            TranscriptError::SessionMismatch { line_number } => {
                write!(
                    f,
                    "transcript record at line {line_number} does not match expected session id"
                )
            }
            TranscriptError::InvalidSequence {
                line_number,
                expected,
                found,
            } => match line_number {
                Some(line) => write!(
                    f,
                    "invalid transcript sequence at line {line}: expected {expected}, found {found}"
                ),
                None => write!(
                    f,
                    "invalid transcript sequence: expected {expected}, found {found}"
                ),
            },
            TranscriptError::SequenceOverflow => {
                write!(f, "transcript sequence overflowed u64::MAX")
            }
            TranscriptError::RecordTooLarge {
                line_number,
                limit_bytes,
            } => match line_number {
                Some(line) => write!(
                    f,
                    "transcript record at line {line} exceeds {limit_bytes} bytes"
                ),
                None => write!(f, "transcript record exceeds {limit_bytes} bytes"),
            },
            TranscriptError::TranscriptTooLarge { path, limit_bytes } => {
                write!(
                    f,
                    "transcript at {} exceeds {limit_bytes} bytes",
                    path.display()
                )
            }
            TranscriptError::MissingTrailingNewline { path } => {
                write!(
                    f,
                    "cannot append to transcript at {}: existing non-empty file does not end with a newline",
                    path.display()
                )
            }
            TranscriptError::CorruptExistingTranscript { path, line_number } => {
                write!(
                    f,
                    "cannot append to transcript at {}: existing file has corrupt trailing line {line_number}",
                    path.display()
                )
            }
            TranscriptError::SerializeFailed { reason } => {
                write!(f, "failed to serialize transcript record: {reason}")
            }
        }
    }
}

impl std::error::Error for TranscriptError {}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_1: &str = "POND_SENTINEL_SECRET_123";
    const SECRET_2: &str = "POND_SENTINEL_TOKEN_456";

    fn assert_no_secret_leak(err: &TranscriptError) {
        let display = err.to_string();
        let debug = format!("{err:?}");
        for sentinel in [SECRET_1, SECRET_2] {
            assert!(!display.contains(sentinel), "Display leaked: {display}");
            assert!(!debug.contains(sentinel), "Debug leaked: {debug}");
        }
    }

    #[test]
    fn round_trips_user_and_assistant_records() {
        let sid = SessionId::new("sess-1").unwrap();
        let user = TranscriptRecord::user_message(sid.clone(), 1, "Hello\nPond").unwrap();
        let assistant = TranscriptRecord::assistant_message(sid, 2, "Hello back.").unwrap();

        let user_line = user.to_json_line().unwrap();
        assert!(!user_line.contains('\n'));
        assert_eq!(
            TranscriptRecord::from_json_line(&user_line, 1).unwrap(),
            user
        );

        let assistant_line = assistant.to_json_line().unwrap();
        assert_eq!(
            TranscriptRecord::from_json_line(&assistant_line, 2).unwrap(),
            assistant
        );
    }

    #[test]
    fn constructors_enforce_sequence_and_text_invariants() {
        let sid = SessionId::new("sess-1").unwrap();
        assert!(matches!(
            TranscriptRecord::user_message(sid.clone(), 0, "hi"),
            Err(TranscriptError::InvalidSequence {
                expected: 1,
                found: 0,
                ..
            })
        ));
        assert!(matches!(
            TranscriptRecord::assistant_message(sid.clone(), 1, ""),
            Err(TranscriptError::InvalidSchema { field: "text", .. })
        ));
        assert!(matches!(
            TranscriptRecord::assistant_message(sid, 1, "x".repeat(MAX_ASSISTANT_TEXT_BYTES + 1)),
            Err(TranscriptError::RecordTooLarge { .. })
        ));
    }

    #[test]
    fn rejects_unsupported_versions_missing_fields_and_non_object_json() {
        let future = r#"{"schema_version":2,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi"}"#;
        assert_eq!(
            TranscriptRecord::from_json_line(future, 3),
            Err(TranscriptError::UnsupportedSchemaVersion {
                line_number: 3,
                found: 2,
                supported: 1
            })
        );

        let zero = r#"{"schema_version":0,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi"}"#;
        assert!(matches!(
            TranscriptRecord::from_json_line(zero, 1),
            Err(TranscriptError::UnsupportedSchemaVersion { found: 0, .. })
        ));

        let missing_ver = r#"{"session_id":"s1","sequence":1,"kind":"user_message","text":"hi"}"#;
        assert_eq!(
            TranscriptRecord::from_json_line(missing_ver, 1),
            Err(TranscriptError::MissingSchemaVersion { line_number: 1 })
        );

        for non_obj in ["[1,2,3]", "\"hello\"", "42", "true", "null"] {
            assert_eq!(
                TranscriptRecord::from_json_line(non_obj, 1),
                Err(TranscriptError::InvalidSchema {
                    line_number: 1,
                    field: "record",
                    reason: "expected JSON object"
                })
            );
        }

        let bad_kind = format!(
            r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"{SECRET_1}","text":"{SECRET_2}"}}"#
        );
        let err = TranscriptRecord::from_json_line(&bad_kind, 1).unwrap_err();
        assert!(matches!(
            err,
            TranscriptError::InvalidSchema { field: "kind", .. }
        ));
        assert_no_secret_leak(&err);
    }

    #[test]
    fn rejects_duplicate_json_keys_without_leaking_values() {
        let cases = [
            (
                format!(
                    r#"{{"schema_version":1,"schema_version":1,"session_id":"sess-1","sequence":1,"kind":"user_message","text":"{SECRET_1}"}}"#
                ),
                "schema_version",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"sess-1","session_id":"{SECRET_2}","sequence":1,"kind":"user_message","text":"hi"}}"#
                ),
                "session_id",
            ),
            (
                r#"{"schema_version":1,"session_id":"sess-1","sequence":1,"sequence":2,"kind":"user_message","text":"hi"}"#
                    .to_string(),
                "sequence",
            ),
            (
                r#"{"schema_version":1,"session_id":"sess-1","sequence":1,"kind":"user_message","kind":"assistant_message","text":"hi"}"#
                    .to_string(),
                "kind",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"sess-1","sequence":1,"kind":"user_message","text":"{SECRET_1}","text":"{SECRET_2}"}}"#
                ),
                "text",
            ),
        ];

        for (raw, expected_field) in cases {
            let err = TranscriptRecord::from_json_line(&raw, 2).unwrap_err();
            assert_eq!(
                err,
                TranscriptError::DuplicateField {
                    line_number: 2,
                    field: expected_field.to_string(),
                }
            );
            assert_no_secret_leak(&err);
        }
    }

    #[test]
    fn rejects_unknown_and_nested_secret_fields_without_leaking_values() {
        let cases = [
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","api_key":"{SECRET_1}"}}"#
                ),
                "api_key",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","provider":{{"api_key":"{SECRET_1}"}}}}"#
                ),
                "provider.api_key",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","mcp":{{"server":{{"token":"{SECRET_2}"}}}}}}"#
                ),
                "mcp.server.token",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","env":{{"OPENAI_API_KEY":"{SECRET_1}"}}}}"#
                ),
                "env.OPENAI_API_KEY",
            ),
        ];

        for (raw, expected) in cases {
            let err = TranscriptRecord::from_json_line(&raw, 4).unwrap_err();
            assert_eq!(
                err,
                TranscriptError::UnknownField {
                    line_number: 4,
                    field: expected.to_string(),
                }
            );
            assert_no_secret_leak(&err);
        }
    }

    #[test]
    fn rejects_trailing_tokens_malformed_json_and_oversized_records() {
        let trailing = format!(
            r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi"}} {{"extra":"{SECRET_1}"}}"#
        );
        let err = TranscriptRecord::from_json_line(&trailing, 1).unwrap_err();
        assert!(matches!(
            err,
            TranscriptError::MalformedJson { line_number: 1, .. }
        ));
        assert_no_secret_leak(&err);

        let truncated = format!(
            r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"assistant_message","text":"{SECRET_2}"#
        );
        let err = TranscriptRecord::from_json_line(&truncated, 2).unwrap_err();
        assert!(matches!(
            err,
            TranscriptError::MalformedJson { line_number: 2, .. }
        ));
        assert_no_secret_leak(&err);

        let exact = "x".repeat(MAX_RECORD_BYTES);
        assert!(matches!(
            TranscriptRecord::from_json_line(&exact, 1),
            Err(TranscriptError::MalformedJson { line_number: 1, .. })
        ));
        let oversized = "x".repeat(MAX_RECORD_BYTES + 1);
        assert_eq!(
            TranscriptRecord::from_json_line(&oversized, 1),
            Err(TranscriptError::RecordTooLarge {
                line_number: Some(1),
                limit_bytes: MAX_RECORD_BYTES,
            })
        );
    }

    #[test]
    fn next_expected_sequence_enforces_contiguous_one_based_and_overflow() {
        let sid = SessionId::new("sess-seq").unwrap();
        assert_eq!(next_expected_sequence(&[]).unwrap(), 1);

        let r1 = TranscriptRecord::user_message(sid.clone(), 1, "a").unwrap();
        let r2 = TranscriptRecord::assistant_message(sid.clone(), 2, "b").unwrap();
        assert_eq!(next_expected_sequence(&[r1.clone(), r2]).unwrap(), 3);

        let r3 = TranscriptRecord::assistant_message(sid, 3, "gap").unwrap();
        assert_eq!(
            next_expected_sequence(&[r1, r3]),
            Err(TranscriptError::InvalidSequence {
                line_number: Some(2),
                expected: 2,
                found: 3,
            })
        );
    }
}
