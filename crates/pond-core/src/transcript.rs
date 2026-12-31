use std::fmt;
use std::io;
use std::path::PathBuf;

use serde::Serialize;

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
/// Enforces a non-secret schema and rejects unknown fields; this is not a
/// general-purpose secret scanner for arbitrary user message text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranscriptRecord {
    pub schema_version: u32,
    pub session_id: SessionId,
    pub sequence: u64,
    pub kind: TranscriptEntryKind,
    pub text: String,
}

impl TranscriptRecord {
    pub fn user_message(session_id: SessionId, sequence: u64, text: impl Into<String>) -> Self {
        Self {
            schema_version: TRANSCRIPT_SCHEMA_VERSION,
            session_id,
            sequence,
            kind: TranscriptEntryKind::UserMessage,
            text: text.into(),
        }
    }

    pub fn assistant_message(
        session_id: SessionId,
        sequence: u64,
        text: impl Into<String>,
    ) -> Self {
        Self {
            schema_version: TRANSCRIPT_SCHEMA_VERSION,
            session_id,
            sequence,
            kind: TranscriptEntryKind::AssistantMessage,
            text: text.into(),
        }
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
            return Err(TranscriptError::InvalidSchema {
                line_number: 0,
                field: "sequence",
                reason: "must be >= 1",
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
    pub fn from_json_line(line: &str, line_number: usize) -> Result<Self, TranscriptError> {
        if line.len() > MAX_RECORD_BYTES {
            return Err(TranscriptError::RecordTooLarge {
                line_number: Some(line_number),
                limit_bytes: MAX_RECORD_BYTES,
            });
        }

        let value: serde_json::Value =
            serde_json::from_str(line).map_err(|err| TranscriptError::MalformedJson {
                line_number,
                reason: classify_json_error(err.classify()),
            })?;

        let Some(object) = value.as_object() else {
            return Err(TranscriptError::InvalidSchema {
                line_number,
                field: "record",
                reason: "expected JSON object",
            });
        };

        let schema_version = parse_schema_version(object, line_number)?;

        if let Some(unknown) = find_unknown_field(object) {
            return Err(TranscriptError::UnknownField {
                line_number,
                field: unknown,
            });
        }

        let session_id = parse_session_id(object, line_number)?;
        let sequence = parse_sequence(object, line_number)?;
        let kind = parse_kind(object, line_number)?;
        let text = parse_text(object, line_number)?;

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
        let line = serde_json::to_string(self).map_err(|err| TranscriptError::SerializeFailed {
            message: err.to_string(),
        })?;
        if line.len() > MAX_RECORD_BYTES {
            return Err(TranscriptError::RecordTooLarge {
                line_number: None,
                limit_bytes: MAX_RECORD_BYTES,
            });
        }
        if line.contains('\n') || line.contains('\r') {
            return Err(TranscriptError::SerializeFailed {
                message: "serialized record contained unescaped newline".to_string(),
            });
        }
        Ok(line)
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
        TranscriptError::RecordTooLarge { limit_bytes, .. } => TranscriptError::RecordTooLarge {
            line_number: Some(line_number),
            limit_bytes,
        },
        other => other,
    }
}

fn parse_schema_version(
    object: &serde_json::Map<String, serde_json::Value>,
    line_number: usize,
) -> Result<u32, TranscriptError> {
    let value = object
        .get("schema_version")
        .ok_or(TranscriptError::MissingSchemaVersion { line_number })?;
    let Some(num) = value.as_u64() else {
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

fn find_unknown_field(object: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    for key in keys {
        if !ALLOWED_KEYS.contains(&key) {
            return Some(nested_field_path(key, &object[key]));
        }
    }
    None
}

fn nested_field_path(prefix: &str, value: &serde_json::Value) -> String {
    if let Some(sub) = value.as_object() {
        let mut keys: Vec<&str> = sub.keys().map(String::as_str).collect();
        keys.sort_unstable();
        if let Some(child_key) = keys.first() {
            return nested_field_path(&format!("{prefix}.{child_key}"), &sub[*child_key]);
        }
    }
    prefix.to_string()
}

fn parse_session_id(
    object: &serde_json::Map<String, serde_json::Value>,
    line_number: usize,
) -> Result<SessionId, TranscriptError> {
    let value = object
        .get("session_id")
        .ok_or(TranscriptError::InvalidSchema {
            line_number,
            field: "session_id",
            reason: "missing required field",
        })?;
    let raw = value.as_str().ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "session_id",
        reason: "expected string",
    })?;
    SessionId::new(raw).map_err(|_| TranscriptError::InvalidSchema {
        line_number,
        field: "session_id",
        reason: "failed session id validation",
    })
}

fn parse_sequence(
    object: &serde_json::Map<String, serde_json::Value>,
    line_number: usize,
) -> Result<u64, TranscriptError> {
    let value = object
        .get("sequence")
        .ok_or(TranscriptError::InvalidSchema {
            line_number,
            field: "sequence",
            reason: "missing required field",
        })?;
    let seq = value.as_u64().ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "sequence",
        reason: "expected unsigned integer",
    })?;
    if seq == 0 {
        return Err(TranscriptError::InvalidSchema {
            line_number,
            field: "sequence",
            reason: "must be >= 1",
        });
    }
    Ok(seq)
}

fn parse_kind(
    object: &serde_json::Map<String, serde_json::Value>,
    line_number: usize,
) -> Result<TranscriptEntryKind, TranscriptError> {
    let value = object.get("kind").ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "kind",
        reason: "missing required field",
    })?;
    let raw = value.as_str().ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "kind",
        reason: "expected string",
    })?;
    TranscriptEntryKind::parse_id(raw).ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "kind",
        reason: "unsupported entry kind",
    })
}

fn parse_text(
    object: &serde_json::Map<String, serde_json::Value>,
    line_number: usize,
) -> Result<String, TranscriptError> {
    let value = object.get("text").ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "text",
        reason: "missing required field",
    })?;
    let raw = value.as_str().ok_or(TranscriptError::InvalidSchema {
        line_number,
        field: "text",
        reason: "expected string",
    })?;
    Ok(raw.to_string())
}

/// Typed transcript parsing and persistence errors. Never echoes raw JSON lines or secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptError {
    ReadFailed {
        path: PathBuf,
        kind: io::ErrorKind,
        message: String,
    },
    WriteFailed {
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
    SessionMismatch {
        line_number: usize,
    },
    NonMonotonicSequence {
        line_number: usize,
        sequence: u64,
    },
    RecordTooLarge {
        line_number: Option<usize>,
        limit_bytes: usize,
    },
    TranscriptTooLarge {
        path: PathBuf,
        limit_bytes: u64,
    },
    IncompleteExistingTail {
        path: PathBuf,
    },
    SerializeFailed {
        message: String,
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
            TranscriptError::WriteFailed { path, message, .. } => {
                write!(
                    f,
                    "failed to write transcript at {}: {message}",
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
            TranscriptError::SessionMismatch { line_number } => {
                write!(
                    f,
                    "transcript record at line {line_number} does not match expected session id"
                )
            }
            TranscriptError::NonMonotonicSequence {
                line_number,
                sequence,
            } => {
                write!(
                    f,
                    "non-monotonic transcript sequence {sequence} at line {line_number}"
                )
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
            TranscriptError::IncompleteExistingTail { path } => {
                write!(
                    f,
                    "cannot append to transcript at {}: existing file has an incomplete trailing line",
                    path.display()
                )
            }
            TranscriptError::SerializeFailed { message } => {
                write!(f, "failed to serialize transcript record: {message}")
            }
        }
    }
}

impl std::error::Error for TranscriptError {}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_SENTINEL: &str = "sk-test-TRANSCRIPT-DO-NOT-LEAK-12345";

    fn assert_no_secret_leak(err: &TranscriptError) {
        let display = err.to_string();
        let debug = format!("{err:?}");
        assert!(
            !display.contains(SECRET_SENTINEL),
            "Display leaked: {display}"
        );
        assert!(!debug.contains(SECRET_SENTINEL), "Debug leaked: {debug}");
    }

    #[test]
    fn round_trips_user_and_assistant_records() {
        let sid = SessionId::new("sess-1").unwrap();
        let user = TranscriptRecord::user_message(sid.clone(), 1, "Hello\nPond");
        let assistant = TranscriptRecord::assistant_message(sid, 2, "Hello back.");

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
    fn rejects_unsupported_versions_and_missing_fields() {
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

        let bad_kind = format!(
            r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"{SECRET_SENTINEL}","text":"hi"}}"#
        );
        let err = TranscriptRecord::from_json_line(&bad_kind, 1).unwrap_err();
        assert!(matches!(
            err,
            TranscriptError::InvalidSchema { field: "kind", .. }
        ));
        assert_no_secret_leak(&err);
    }

    #[test]
    fn rejects_unknown_and_nested_secret_fields_without_leaking_values() {
        let cases = [
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","api_key":"{SECRET_SENTINEL}"}}"#
                ),
                "api_key",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","provider":{{"api_key":"{SECRET_SENTINEL}"}}}}"#
                ),
                "provider.api_key",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","mcp":{{"server":{{"token":"{SECRET_SENTINEL}"}}}}}}"#
                ),
                "mcp.server.token",
            ),
            (
                format!(
                    r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"user_message","text":"hi","env":{{"OPENAI_API_KEY":"{SECRET_SENTINEL}"}}}}"#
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
    fn malformed_json_and_oversized_records_never_leak_content() {
        let truncated = format!(
            r#"{{"schema_version":1,"session_id":"s1","sequence":1,"kind":"assistant_message","text":"{SECRET_SENTINEL}"#
        );
        let err = TranscriptRecord::from_json_line(&truncated, 2).unwrap_err();
        assert!(matches!(
            err,
            TranscriptError::MalformedJson { line_number: 2, .. }
        ));
        assert_no_secret_leak(&err);

        let oversized = "x".repeat(MAX_RECORD_BYTES + 1);
        assert_eq!(
            TranscriptRecord::from_json_line(&oversized, 1),
            Err(TranscriptError::RecordTooLarge {
                line_number: Some(1),
                limit_bytes: MAX_RECORD_BYTES,
            })
        );
    }
}
