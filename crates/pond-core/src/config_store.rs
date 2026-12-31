use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::config::{ConfigError, ConfigSource, PondConfig};

const MAX_TEMP_CREATE_ATTEMPTS: usize = 16;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Result of reading configuration from an explicit path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLoadOutcome {
    DefaultMissing { config: PondConfig, path: PathBuf },
    Loaded { config: PondConfig, path: PathBuf },
}

impl ConfigLoadOutcome {
    pub fn config(&self) -> &PondConfig {
        match self {
            ConfigLoadOutcome::DefaultMissing { config, .. }
            | ConfigLoadOutcome::Loaded { config, .. } => config,
        }
    }

    pub fn into_config(self) -> PondConfig {
        match self {
            ConfigLoadOutcome::DefaultMissing { config, .. }
            | ConfigLoadOutcome::Loaded { config, .. } => config,
        }
    }

    pub fn path(&self) -> &Path {
        match self {
            ConfigLoadOutcome::DefaultMissing { path, .. }
            | ConfigLoadOutcome::Loaded { path, .. } => path.as_path(),
        }
    }

    pub fn source(&self) -> ConfigSource {
        match self {
            ConfigLoadOutcome::DefaultMissing { path, .. } => {
                ConfigSource::DefaultMissing(path.clone())
            }
            ConfigLoadOutcome::Loaded { path, .. } => ConfigSource::File(path.clone()),
        }
    }
}

/// Result of persisting a validated configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSaveOutcome {
    Written,
    Unchanged,
}

/// Loads `PondConfig` from an explicit caller-supplied path.
///
/// Missing files resolve to `ConfigLoadOutcome::DefaultMissing` without creating
/// files or directories. Any other I/O, UTF-8, syntax, schema, or validation error
/// is returned explicitly rather than falling back to defaults.
pub fn load_config(path: &Path) -> Result<ConfigLoadOutcome, ConfigError> {
    let raw = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(ConfigLoadOutcome::DefaultMissing {
                config: PondConfig::default(),
                path: path.to_path_buf(),
            });
        }
        Err(err) => {
            return Err(ConfigError::ReadFailed {
                path: path.to_path_buf(),
                kind: err.kind(),
                message: err.to_string(),
            });
        }
    };

    let config = PondConfig::from_toml_str(&raw)?;
    Ok(ConfigLoadOutcome::Loaded {
        config,
        path: path.to_path_buf(),
    })
}

/// Validates and persists `PondConfig` to an explicit caller-supplied path.
///
/// Validation and serialization happen before any filesystem writes. Parent
/// directories are created only during an explicit save. Writes go to a uniquely
/// created sibling temporary file (`create_new`), call `sync_all` on the temporary
/// file to flush file contents, close it, and rename it into place (removing only
/// the newly created temporary file on failure).
///
/// Guarantee distinctions:
/// - File-content synchronization: `sync_all()` flushes the temporary file before rename.
/// - Atomic visibility of replacement: on Linux/POSIX, same-directory `rename(2)`
///   atomically replaces the destination directory entry. Windows replacement
///   semantics for `std::fs::rename` are platform-dependent and untested; macOS is
///   unverified/deferred.
/// - Crash durability: parent-directory `fsync` is not performed, so full durability
///   of the directory entry across sudden power loss is not claimed.
pub fn save_config(path: &Path, config: &PondConfig) -> Result<ConfigSaveOutcome, ConfigError> {
    let rendered = config.to_toml_string()?;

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

    if path.is_file()
        && let Ok(existing) = fs::read(path)
        && existing == rendered.as_bytes()
    {
        return Ok(ConfigSaveOutcome::Unchanged);
    }

    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };

    fs::create_dir_all(parent).map_err(|err| write_err(path, err.kind(), err.to_string()))?;

    let (temp_path, mut file) = create_unique_temp_file(parent)
        .map_err(|err| write_err(path, err.kind(), err.to_string()))?;

    let write_result = (|| -> io::Result<()> {
        file.write_all(rendered.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(write_err(path, err.kind(), err.to_string()));
    }

    Ok(ConfigSaveOutcome::Written)
}

fn create_unique_temp_file(parent: &Path) -> io::Result<(PathBuf, fs::File)> {
    for _ in 0..MAX_TEMP_CREATE_ATTEMPTS {
        let temp_path = next_temp_path(parent);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => return Ok((temp_path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "exhausted attempts to allocate a unique temporary config file",
    ))
}

fn next_temp_path(parent: &Path) -> PathBuf {
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    parent.join(format!(".pond-config.{pid}.{seq}.tmp"))
}

fn write_err(path: &Path, kind: io::ErrorKind, message: String) -> ConfigError {
    ConfigError::WriteFailed {
        path: path.to_path_buf(),
        kind,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CURRENT_SCHEMA_VERSION, EngineMode};
    use tempfile::TempDir;

    fn has_temp_files(dir: &Path) -> bool {
        fs::read_dir(dir)
            .map(|entries| {
                entries.filter_map(Result::ok).any(|entry| {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    name.starts_with(".pond-config.") && name.ends_with(".tmp")
                })
            })
            .unwrap_or(false)
    }

    #[test]
    fn load_missing_file_returns_default_without_creating_dirs() {
        let tmp = TempDir::new().unwrap();
        let nested = tmp.path().join("does-not-exist").join("pond.toml");

        let outcome = load_config(&nested).unwrap();
        assert_eq!(
            outcome,
            ConfigLoadOutcome::DefaultMissing {
                config: PondConfig::default(),
                path: nested.clone(),
            }
        );
        assert_eq!(
            outcome.source(),
            ConfigSource::DefaultMissing(nested.clone())
        );
        assert!(!tmp.path().join("does-not-exist").exists());
        assert!(!nested.exists());
    }

    #[test]
    fn load_rejects_malformed_unsupported_and_unreadable_without_fallback() {
        let tmp = TempDir::new().unwrap();

        let malformed = tmp.path().join("bad.toml");
        fs::write(&malformed, "schema_version = 1\nengine = \"oops\"\n").unwrap();
        assert_eq!(load_config(&malformed), Err(ConfigError::InvalidEngineMode));

        let future = tmp.path().join("future.toml");
        let future_raw = "schema_version = 9\nengine = \"goose\"\n";
        fs::write(&future, future_raw).unwrap();
        assert_eq!(
            load_config(&future),
            Err(ConfigError::UnsupportedSchemaVersion {
                found: 9,
                supported: CURRENT_SCHEMA_VERSION,
            })
        );
        assert_eq!(fs::read_to_string(&future).unwrap(), future_raw);

        let dir_as_file = tmp.path().join("dir-config");
        fs::create_dir(&dir_as_file).unwrap();
        assert!(matches!(
            load_config(&dir_as_file),
            Err(ConfigError::ReadFailed { .. })
        ));

        let bad_utf8 = tmp.path().join("bad-utf8.toml");
        fs::write(&bad_utf8, [0xFF, 0xFE, 0xFD]).unwrap();
        assert!(matches!(
            load_config(&bad_utf8),
            Err(ConfigError::ReadFailed { .. })
        ));
    }

    #[test]
    fn save_and_load_round_trip_and_repeated_save_is_unchanged() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("nested").join("pond.toml");

        let cfg = PondConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            engine: EngineMode::Mock,
            workspace_dir: Some(PathBuf::from("/tmp/example-pond-workspace")),
        };

        assert_eq!(
            save_config(&path, &cfg).unwrap(),
            ConfigSaveOutcome::Written
        );
        assert!(path.exists());
        assert!(!has_temp_files(path.parent().unwrap()));

        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("api_key"));
        assert!(!text.contains("token"));
        assert!(!text.contains("password"));

        let loaded = load_config(&path).unwrap();
        assert_eq!(
            loaded,
            ConfigLoadOutcome::Loaded {
                config: cfg.clone(),
                path: path.clone(),
            }
        );

        assert_eq!(
            save_config(&path, &cfg).unwrap(),
            ConfigSaveOutcome::Unchanged
        );

        let default_cfg = PondConfig::default();
        assert_eq!(
            save_config(&path, &default_cfg).unwrap(),
            ConfigSaveOutcome::Written
        );
        let default_text = fs::read_to_string(&path).unwrap();
        assert!(!default_text.contains("workspace_dir"));
        assert_eq!(load_config(&path).unwrap().into_config(), default_cfg);
    }

    #[test]
    fn invalid_config_save_preserves_existing_file() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("pond.toml");

        let valid = PondConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            engine: EngineMode::Mock,
            workspace_dir: None,
        };
        save_config(&path, &valid).unwrap();
        let original = fs::read_to_string(&path).unwrap();

        let invalid_schema = PondConfig {
            schema_version: 2,
            ..valid.clone()
        };
        assert!(matches!(
            save_config(&path, &invalid_schema),
            Err(ConfigError::UnsupportedSchemaVersion { found: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);

        let invalid_workspace = PondConfig {
            workspace_dir: Some(PathBuf::from("relative/dir")),
            ..valid
        };
        assert!(matches!(
            save_config(&path, &invalid_workspace),
            Err(ConfigError::InvalidWorkspaceDir { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert!(!has_temp_files(tmp.path()));
    }

    #[test]
    fn save_to_directory_or_empty_path_fails_cleanly() {
        let tmp = TempDir::new().unwrap();
        let cfg = PondConfig::default();

        assert!(matches!(
            save_config(tmp.path(), &cfg),
            Err(ConfigError::WriteFailed {
                kind: io::ErrorKind::IsADirectory,
                ..
            })
        ));
        assert!(matches!(
            save_config(Path::new(""), &cfg),
            Err(ConfigError::WriteFailed {
                kind: io::ErrorKind::InvalidInput,
                ..
            })
        ));
        assert!(!has_temp_files(tmp.path()));
    }

    #[cfg(unix)]
    #[test]
    fn failed_temp_write_preserves_existing_file_and_leaves_no_tmp() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new().unwrap();
        let ro_dir = tmp.path().join("readonly");
        fs::create_dir(&ro_dir).unwrap();
        let path = ro_dir.join("pond.toml");

        let original_cfg = PondConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            engine: EngineMode::Goose,
            workspace_dir: None,
        };
        save_config(&path, &original_cfg).unwrap();
        let original = fs::read_to_string(&path).unwrap();

        let mut perms = fs::metadata(&ro_dir).unwrap().permissions();
        perms.set_mode(0o555);
        fs::set_permissions(&ro_dir, perms).unwrap();

        let updated = PondConfig {
            engine: EngineMode::Mock,
            ..original_cfg
        };
        let result = save_config(&path, &updated);

        // Restore write permission so TempDir can clean up reliably.
        let mut restore = fs::metadata(&ro_dir).unwrap().permissions();
        restore.set_mode(0o755);
        fs::set_permissions(&ro_dir, restore).unwrap();

        // Only assert failure when running as non-root; root bypasses Unix 0555.
        if fs::metadata("/proc/self").is_ok() {
            let euid_is_zero = std::fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find(|l| l.starts_with("Uid:"))
                        .and_then(|l| l.split_whitespace().nth(2))
                        .map(|euid| euid == "0")
                })
                .unwrap_or(false);
            if !euid_is_zero {
                assert!(matches!(result, Err(ConfigError::WriteFailed { .. })));
                assert_eq!(fs::read_to_string(&path).unwrap(), original);
            }
        }
        assert!(!has_temp_files(&ro_dir));
    }
}
