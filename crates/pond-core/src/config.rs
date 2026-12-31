use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

const ALLOWED_KEYS: &[&str] = &["schema_version", "engine", "workspace_dir"];

/// Explicit agent engine selection. Pond never silently falls back from `Goose` to `Mock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineMode {
    #[default]
    Goose,
    Mock,
}

impl EngineMode {
    pub fn id(self) -> &'static str {
        match self {
            EngineMode::Goose => "goose",
            EngineMode::Mock => "mock",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EngineMode::Goose => "Goose",
            EngineMode::Mock => "Mock Engine (Offline Synthetic)",
        }
    }

    fn parse_id(value: &str) -> Result<Self, ConfigError> {
        match value {
            "goose" => Ok(EngineMode::Goose),
            "mock" => Ok(EngineMode::Mock),
            _ => Err(ConfigError::InvalidEngineMode),
        }
    }
}

/// Origin of the active `PondConfig` held by `AppState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigSource {
    InMemoryDefault,
    DefaultMissing(PathBuf),
    File(PathBuf),
}

impl ConfigSource {
    pub fn path(&self) -> Option<&Path> {
        match self {
            ConfigSource::InMemoryDefault => None,
            ConfigSource::DefaultMissing(path) | ConfigSource::File(path) => Some(path.as_path()),
        }
    }
}

/// Minimal versioned non-secret persistent configuration.
///
/// Credentials, tokens, and provider secrets are strictly excluded by construction;
/// Pond delegates credential management to the relevant external engines and tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PondConfig {
    pub schema_version: u32,
    pub engine: EngineMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_dir: Option<PathBuf>,
}

impl Default for PondConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            engine: EngineMode::Goose,
            workspace_dir: None,
        }
    }
}

impl PondConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(ConfigError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }

        if let Some(dir) = &self.workspace_dir {
            validate_workspace_dir(dir)?;
        }

        Ok(())
    }

    /// Parses and strictly validates a TOML configuration document without leaking
    /// raw input lines or values (which may contain accidentally pasted secrets).
    pub fn from_toml_str(input: &str) -> Result<Self, ConfigError> {
        let table: toml::Table = toml::from_str(input).map_err(|err| {
            let (line, column) = err
                .span()
                .map(|span| byte_offset_to_line_col(input, span.start))
                .map_or((None, None), |(l, c)| (Some(l), Some(c)));
            ConfigError::InvalidToml {
                line,
                column,
                message: err.message().to_string(),
            }
        })?;

        let schema_version = parse_schema_version(&table)?;

        if let Some(unknown) = find_unknown_field(&table) {
            return Err(ConfigError::UnknownField { field: unknown });
        }

        let engine = parse_engine(&table)?;
        let workspace_dir = parse_workspace_dir(&table)?;

        let config = Self {
            schema_version,
            engine,
            workspace_dir,
        };
        config.validate()?;
        Ok(config)
    }

    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|err| ConfigError::SerializeFailed {
            message: err.to_string(),
        })
    }
}

pub(crate) fn validate_workspace_dir(path: &Path) -> Result<(), ConfigError> {
    let raw = path.to_str().ok_or(ConfigError::InvalidWorkspaceDir {
        reason: "path must be valid UTF-8",
    })?;

    if raw.trim().is_empty() {
        return Err(ConfigError::InvalidWorkspaceDir {
            reason: "path must not be empty or whitespace",
        });
    }

    if raw.chars().any(char::is_control) {
        return Err(ConfigError::InvalidWorkspaceDir {
            reason: "path must not contain control characters",
        });
    }

    if !path.is_absolute() {
        return Err(ConfigError::InvalidWorkspaceDir {
            reason: "path must be absolute",
        });
    }

    Ok(())
}

fn parse_schema_version(table: &toml::Table) -> Result<u32, ConfigError> {
    let value = table
        .get("schema_version")
        .ok_or(ConfigError::MissingSchemaVersion)?;
    let int_val = value.as_integer().ok_or(ConfigError::InvalidSchema {
        field: "schema_version",
        reason: "expected unsigned integer",
    })?;
    let version = u32::try_from(int_val).map_err(|_| ConfigError::InvalidSchema {
        field: "schema_version",
        reason: "expected unsigned integer",
    })?;
    if version != CURRENT_SCHEMA_VERSION {
        return Err(ConfigError::UnsupportedSchemaVersion {
            found: version,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }
    Ok(version)
}

fn find_unknown_field(table: &toml::Table) -> Option<String> {
    for (key, value) in table {
        if !ALLOWED_KEYS.contains(&key.as_str()) {
            return Some(nested_field_path(key, value));
        }
    }
    None
}

fn nested_field_path(prefix: &str, value: &toml::Value) -> String {
    if let Some(subtable) = value.as_table()
        && let Some((child_key, child_value)) = subtable.iter().next()
    {
        return nested_field_path(&format!("{prefix}.{child_key}"), child_value);
    }
    prefix.to_string()
}

fn parse_engine(table: &toml::Table) -> Result<EngineMode, ConfigError> {
    let value = table
        .get("engine")
        .ok_or(ConfigError::MissingField { field: "engine" })?;
    let raw = value.as_str().ok_or(ConfigError::InvalidEngineMode)?;
    EngineMode::parse_id(raw)
}

fn parse_workspace_dir(table: &toml::Table) -> Result<Option<PathBuf>, ConfigError> {
    let Some(value) = table.get("workspace_dir") else {
        return Ok(None);
    };
    let raw = value.as_str().ok_or(ConfigError::InvalidWorkspaceDir {
        reason: "expected string path",
    })?;
    let path = PathBuf::from(raw);
    validate_workspace_dir(&path)?;
    Ok(Some(path))
}

fn byte_offset_to_line_col(input: &str, offset: usize) -> (usize, usize) {
    let bounded = offset.min(input.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in input.char_indices() {
        if idx >= bounded {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Typed configuration errors structured so raw config contents or values are never echoed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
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
    InvalidToml {
        line: Option<usize>,
        column: Option<usize>,
        message: String,
    },
    MissingSchemaVersion,
    InvalidSchema {
        field: &'static str,
        reason: &'static str,
    },
    UnsupportedSchemaVersion {
        found: u32,
        supported: u32,
    },
    MissingField {
        field: &'static str,
    },
    UnknownField {
        field: String,
    },
    InvalidEngineMode,
    InvalidWorkspaceDir {
        reason: &'static str,
    },
    SerializeFailed {
        message: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::ReadFailed { path, message, .. } => {
                write!(f, "failed to read config at {}: {message}", path.display())
            }
            ConfigError::WriteFailed { path, message, .. } => {
                write!(f, "failed to write config at {}: {message}", path.display())
            }
            ConfigError::InvalidToml {
                line,
                column,
                message,
            } => match (line, column) {
                (Some(l), Some(c)) => write!(f, "invalid TOML at line {l}, column {c}: {message}"),
                _ => write!(f, "invalid TOML: {message}"),
            },
            ConfigError::MissingSchemaVersion => {
                write!(f, "missing required field `schema_version`")
            }
            ConfigError::InvalidSchema { field, reason } => {
                write!(f, "invalid field `{field}`: {reason}")
            }
            ConfigError::UnsupportedSchemaVersion { found, supported } => {
                write!(
                    f,
                    "unsupported schema_version {found} (supported: {supported})"
                )
            }
            ConfigError::MissingField { field } => {
                write!(f, "missing required field `{field}`")
            }
            ConfigError::UnknownField { field } => {
                write!(
                    f,
                    "unknown or disallowed config field `{field}` (Pond config is non-secret)"
                )
            }
            ConfigError::InvalidEngineMode => {
                write!(f, "invalid `engine` value (expected \"goose\" or \"mock\")")
            }
            ConfigError::InvalidWorkspaceDir { reason } => {
                write!(f, "invalid `workspace_dir`: {reason}")
            }
            ConfigError::SerializeFailed { message } => {
                write!(f, "failed to serialize config: {message}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_SENTINEL: &str = "sk-test-DO-NOT-LEAK-987654321";

    fn assert_no_secret_leak(err: &ConfigError) {
        let display = err.to_string();
        let debug = format!("{err:?}");
        assert!(
            !display.contains(SECRET_SENTINEL),
            "Display leaked secret: {display}"
        );
        assert!(
            !debug.contains(SECRET_SENTINEL),
            "Debug leaked secret: {debug}"
        );
    }

    #[test]
    fn default_config_uses_current_schema_and_goose_engine() {
        let cfg = PondConfig::default();
        assert_eq!(cfg.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(cfg.engine, EngineMode::Goose);
        assert_eq!(cfg.workspace_dir, None);
        assert_eq!(EngineMode::Goose.id(), "goose");
        assert_eq!(EngineMode::Mock.id(), "mock");
        assert_eq!(EngineMode::Goose.label(), "Goose");
        assert_eq!(EngineMode::Mock.label(), "Mock Engine (Offline Synthetic)");
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn parses_valid_toml_variants() {
        let goose = PondConfig::from_toml_str("schema_version = 1\nengine = \"goose\"\n").unwrap();
        assert_eq!(goose.schema_version, 1);
        assert_eq!(goose.engine, EngineMode::Goose);
        assert_eq!(goose.workspace_dir, None);

        let mock = PondConfig::from_toml_str(
            "schema_version = 1\nengine = \"mock\"\nworkspace_dir = \"/tmp/pond-demo\"\n",
        )
        .unwrap();
        assert_eq!(mock.engine, EngineMode::Mock);
        assert_eq!(mock.workspace_dir, Some(PathBuf::from("/tmp/pond-demo")));
    }

    #[test]
    fn valid_nonexistent_absolute_workspace_dir_passes_pure_validation() {
        let cfg = PondConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            engine: EngineMode::Mock,
            workspace_dir: Some(PathBuf::from("/nonexistent-pond-pure-validation-path")),
        };
        assert!(cfg.validate().is_ok());
        assert!(!Path::new("/nonexistent-pond-pure-validation-path").exists());
    }

    #[test]
    fn invalid_toml_reports_location_without_leaking_secret() {
        let raw = format!("schema_version = 1\nengine = \"{SECRET_SENTINEL}\n");
        let err = PondConfig::from_toml_str(&raw).unwrap_err();
        assert!(matches!(
            err,
            ConfigError::InvalidToml {
                line: Some(2),
                column: Some(_),
                ..
            }
        ));
        assert_no_secret_leak(&err);
    }

    #[test]
    fn rejects_missing_invalid_and_unsupported_schema_version() {
        assert_eq!(
            PondConfig::from_toml_str("engine = \"goose\"\n"),
            Err(ConfigError::MissingSchemaVersion)
        );
        assert!(matches!(
            PondConfig::from_toml_str("schema_version = \"1\"\nengine = \"goose\"\n"),
            Err(ConfigError::InvalidSchema {
                field: "schema_version",
                ..
            })
        ));
        assert!(matches!(
            PondConfig::from_toml_str("schema_version = -1\nengine = \"goose\"\n"),
            Err(ConfigError::InvalidSchema {
                field: "schema_version",
                ..
            })
        ));
        assert_eq!(
            PondConfig::from_toml_str("schema_version = 0\nengine = \"goose\"\n"),
            Err(ConfigError::UnsupportedSchemaVersion {
                found: 0,
                supported: 1
            })
        );
        assert_eq!(
            PondConfig::from_toml_str("schema_version = 2\nengine = \"goose\"\n"),
            Err(ConfigError::UnsupportedSchemaVersion {
                found: 2,
                supported: 1
            })
        );
    }

    #[test]
    fn rejects_missing_and_invalid_engine_without_leaking_value() {
        assert_eq!(
            PondConfig::from_toml_str("schema_version = 1\n"),
            Err(ConfigError::MissingField { field: "engine" })
        );

        let err = PondConfig::from_toml_str(&format!(
            "schema_version = 1\nengine = \"{SECRET_SENTINEL}\""
        ))
        .unwrap_err();
        assert_eq!(err, ConfigError::InvalidEngineMode);
        assert_no_secret_leak(&err);

        let non_str = PondConfig::from_toml_str("schema_version = 1\nengine = 42\n").unwrap_err();
        assert_eq!(non_str, ConfigError::InvalidEngineMode);
    }

    #[test]
    fn rejects_unknown_and_secret_top_level_fields() {
        for key in [
            "api_key",
            "token",
            "access_token",
            "refresh_token",
            "password",
            "authorization",
            "credentials",
            "goose_api_key",
            "unknown_option",
        ] {
            let raw =
                format!("schema_version = 1\nengine = \"goose\"\n{key} = \"{SECRET_SENTINEL}\"\n");
            let err = PondConfig::from_toml_str(&raw).unwrap_err();
            assert_eq!(
                err,
                ConfigError::UnknownField {
                    field: key.to_string()
                }
            );
            assert_no_secret_leak(&err);
        }
    }

    #[test]
    fn rejects_nested_secret_fields_without_leaking_values() {
        let cases = [
            (
                format!(
                    "schema_version = 1\nengine = \"goose\"\n[provider]\napi_key = \"{SECRET_SENTINEL}\"\n"
                ),
                "provider.api_key",
            ),
            (
                format!(
                    "schema_version = 1\nengine = \"goose\"\n[mcp.server]\ntoken = \"{SECRET_SENTINEL}\"\n"
                ),
                "mcp.server.token",
            ),
            (
                format!(
                    "schema_version = 1\nengine = \"goose\"\n[env]\nOPENAI_API_KEY = \"{SECRET_SENTINEL}\"\n"
                ),
                "env.OPENAI_API_KEY",
            ),
        ];

        for (raw, expected_path) in cases {
            let err = PondConfig::from_toml_str(&raw).unwrap_err();
            assert_eq!(
                err,
                ConfigError::UnknownField {
                    field: expected_path.to_string()
                }
            );
            assert_no_secret_leak(&err);
        }
    }

    #[test]
    fn rejects_malformed_workspace_dir_values() {
        let bad_cases = [
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"\"\n",
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"   \"\n",
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"relative/path\"\n",
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"/tmp/bad\\npath\"\n",
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = 123\n",
        ];

        for raw in bad_cases {
            let err = PondConfig::from_toml_str(raw).unwrap_err();
            assert!(
                matches!(err, ConfigError::InvalidWorkspaceDir { .. }),
                "{err:?}"
            );
        }
    }

    #[test]
    fn workspace_dir_path_semantics_follow_host_platform() {
        #[cfg(unix)]
        {
            let unicode = "/tmp/pond-日本語-é";
            let trailing = "/tmp/pond-demo/";
            let root = "/";
            let long = format!("/tmp/{}", "a".repeat(512));

            for path in [unicode, trailing, root, long.as_str()] {
                let raw =
                    format!("schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"{path}\"\n");
                let cfg = PondConfig::from_toml_str(&raw).unwrap();
                assert_eq!(cfg.workspace_dir.as_deref(), Some(Path::new(path)));
            }

            // Windows-style absolute path is not a Unix-absolute local path and is not normalized.
            let win_style = "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"C:\\\\Users\\\\demo\\\\pond\"\n";
            assert!(matches!(
                PondConfig::from_toml_str(win_style),
                Err(ConfigError::InvalidWorkspaceDir { .. })
            ));
        }

        for ctrl in [
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"/tmp/bad\\tpath\"\n",
            "schema_version = 1\nengine = \"goose\"\nworkspace_dir = \"/tmp/bad\\rpath\"\n",
        ] {
            assert!(matches!(
                PondConfig::from_toml_str(ctrl),
                Err(ConfigError::InvalidWorkspaceDir { .. })
            ));
        }
    }

    #[test]
    fn missing_config_and_invalid_engine_never_silently_fallback() {
        assert_eq!(PondConfig::default().engine, EngineMode::Goose);

        let explicit_mock =
            PondConfig::from_toml_str("schema_version = 1\nengine = \"mock\"\n").unwrap();
        assert_eq!(explicit_mock.engine, EngineMode::Mock);

        for bad in ["unknown", "Goose", "MOCK", ""] {
            let raw = format!("schema_version = 1\nengine = \"{bad}\"\n");
            assert_eq!(
                PondConfig::from_toml_str(&raw),
                Err(ConfigError::InvalidEngineMode)
            );
        }
    }
}
