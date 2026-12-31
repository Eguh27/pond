//! Goose-specific binary discovery and subprocess configuration.
//!
//! Keeps Goose CLI flags and environment workarounds isolated outside Pond Core
//! and outside the generic ACP protocol adapter.

use std::path::PathBuf;

use crate::core::SubprocessSpec;

/// Goose process launch configuration (contains zero credentials or secrets).
#[derive(Debug, Clone)]
pub struct GooseConfig {
    pub binary: Option<PathBuf>,
    pub builtins: Vec<String>,
    pub disable_keyring: bool,
}

impl Default for GooseConfig {
    fn default() -> Self {
        Self {
            binary: None,
            builtins: Vec::new(),
            disable_keyring: true,
        }
    }
}

impl GooseConfig {
    pub fn with_binary(mut self, binary: PathBuf) -> Self {
        self.binary = Some(binary);
        self
    }

    pub fn resolve_binary(&self) -> PathBuf {
        if let Some(explicit) = &self.binary {
            return explicit.clone();
        }

        if let Some(home) = std::env::var_os("HOME") {
            let local_bin = PathBuf::from(home).join(".local/bin/goose");
            if local_bin.is_file() {
                return local_bin;
            }
        }

        PathBuf::from("goose")
    }

    pub fn to_subprocess_spec(&self) -> SubprocessSpec {
        let mut args = vec!["acp".to_string()];
        if !self.builtins.is_empty() {
            args.push("--with-builtin".to_string());
            args.push(self.builtins.join(","));
        }

        let mut env = Vec::new();
        if self.disable_keyring {
            env.push(("GOOSE_DISABLE_KEYRING".to_string(), "1".to_string()));
        }

        SubprocessSpec {
            program: self.resolve_binary(),
            args,
            env,
        }
    }
}
