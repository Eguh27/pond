use std::path::PathBuf;

use crate::adapter::AdapterError;
use crate::session_event::{MAX_TOOL_NAME_LEN, MAX_TOOL_SUMMARY_BYTES};

const INPUT_PRIORITY_KEYS: &[&str] = &[
    "command",
    "cmd",
    "path",
    "file_path",
    "filepath",
    "target_file",
    "directory",
    "dir",
    "cwd",
    "pattern",
    "script",
    "url",
    "uri",
];

/// Splits `text` into contiguous UTF-8 slices each at most `max_bytes` bytes long.
pub(super) fn split_utf8_chunks(text: &str, max_bytes: usize) -> Vec<String> {
    if text.is_empty() || max_bytes == 0 {
        return Vec::new();
    }
    if text.len() <= max_bytes {
        return vec![text.to_string()];
    }

    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = start.saturating_add(max_bytes).min(text.len());
        while end > start && !text.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            // Ensure forward progress even if `max_bytes` is smaller than one scalar value.
            let Some(ch) = text[start..].chars().next() else {
                break;
            };
            end = start + ch.len_utf8();
        }
        chunks.push(text[start..end].to_string());
        start = end;
    }
    chunks
}

/// Trims leading/trailing whitespace and truncates on a UTF-8 character boundary.
pub(super) fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= max_bytes {
        return trimmed.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].to_string()
}

pub(super) fn bounded_tool_name(name: Option<&str>, title: Option<&str>) -> String {
    let chosen = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| title.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("tool");
    let truncated = truncate_utf8(chosen, MAX_TOOL_NAME_LEN);
    if truncated.is_empty() {
        "tool".to_string()
    } else {
        truncated
    }
}

pub(super) fn extract_input_detail(raw_input: Option<&serde_json::Value>) -> Option<String> {
    let value = raw_input?;
    if value.is_null() {
        return None;
    }

    if let Some(obj) = value.as_object() {
        let mut parts = Vec::new();
        for key in INPUT_PRIORITY_KEYS {
            if let Some(val) = obj.get(*key) {
                let text = match val {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                };
                if !text.is_empty() && !parts.iter().any(|existing: &String| existing == &text) {
                    parts.push(text);
                }
            }
        }
        if !parts.is_empty() {
            return Some(parts.join(" | "));
        }
        if obj.is_empty() {
            return None;
        }
    }

    let rendered = match value {
        serde_json::Value::String(s) => s.trim().to_string(),
        other => other.to_string(),
    };
    if rendered.is_empty() {
        None
    } else {
        Some(rendered)
    }
}

const TRUNCATED_SUFFIX: &str = " [terpotong]";

fn compose_summary_raw(
    title: Option<&str>,
    detail: Option<&str>,
    locations: &[PathBuf],
    fallback_name: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(t.to_string());
    }
    if let Some(d) = detail.map(str::trim).filter(|s| !s.is_empty())
        && !parts.iter().any(|p| p.contains(d))
    {
        parts.push(d.to_string());
    }
    for loc in locations {
        let rendered = loc.to_string_lossy();
        let trimmed = rendered.trim();
        if !trimmed.is_empty() && !parts.iter().any(|p| p.contains(trimmed)) {
            parts.push(trimmed.to_string());
        }
    }

    if parts.is_empty() {
        let fallback = fallback_name.trim();
        if fallback.is_empty() {
            parts.push("tool invocation".to_string());
        } else {
            parts.push(fallback.to_string());
        }
    }

    parts.join(" — ")
}

/// Builds a permission summary without silent truncation.
/// Returns `Err(actual_bytes)` when the composed summary exceeds `MAX_TOOL_SUMMARY_BYTES`.
pub(super) fn build_permission_summary(
    title: Option<&str>,
    detail: Option<&str>,
    locations: &[PathBuf],
    fallback_name: &str,
) -> Result<String, usize> {
    let raw = compose_summary_raw(title, detail, locations, fallback_name);
    if raw.len() > MAX_TOOL_SUMMARY_BYTES {
        return Err(raw.len());
    }
    if raw.trim().is_empty() {
        Ok("tool invocation".to_string())
    } else {
        Ok(raw)
    }
}

/// Builds a bounded tool-activity log summary, marking truncation explicitly with `[terpotong]`.
pub(super) fn build_tool_activity_summary(
    title: Option<&str>,
    detail: Option<&str>,
    locations: &[PathBuf],
    fallback_name: &str,
) -> String {
    let raw = compose_summary_raw(title, detail, locations, fallback_name);
    if raw.len() <= MAX_TOOL_SUMMARY_BYTES {
        return if raw.trim().is_empty() {
            "tool invocation".to_string()
        } else {
            raw
        };
    }

    let prefix_limit = MAX_TOOL_SUMMARY_BYTES.saturating_sub(TRUNCATED_SUFFIX.len());
    let mut end = prefix_limit;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", raw[..end].trim_end(), TRUNCATED_SUFFIX)
}

/// Maps ACP/subprocess failure messages into typed, non-secret `AdapterError` variants.
///
/// Raw stderr, environment variables, and prompt contents are intentionally excluded.
pub(super) fn classify_acp_error(message: &str) -> AdapterError {
    let lower = message.to_ascii_lowercase();

    if [
        "goose_provider",
        "configuration value not found",
        "not configured",
        "missing provider",
        "no provider",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return AdapterError::NotConfigured {
            detail: "goose provider is not configured",
        };
    }

    if [
        "exited",
        "exit status",
        "eof",
        "broken pipe",
        "connection closed",
        "closed unexpectedly",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return AdapterError::ProcessExited {
            code: extract_exit_code(&lower),
            detail: "goose acp subprocess exited unexpectedly",
        };
    }

    if lower.contains("timed out") || lower.contains("timeout") {
        return AdapterError::Timeout {
            detail: "goose acp operation timed out",
        };
    }

    AdapterError::ProtocolError {
        detail: "goose acp protocol error",
    }
}

fn extract_exit_code(lower: &str) -> Option<i32> {
    for marker in ["exit status:", "code "] {
        if let Some(idx) = lower.find(marker) {
            let rest = lower[idx + marker.len()..].trim_start();
            let digits: String = rest
                .chars()
                .take_while(|ch| ch.is_ascii_digit() || *ch == '-')
                .collect();
            if let Ok(code) = digits.parse::<i32>() {
                return Some(code);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_utf8_chunks_preserves_multibyte_boundaries() {
        let text = "halo 😀 dunia — uji pemecahan teks!";
        let chunks = split_utf8_chunks(text, 7);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.len() <= 7));
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn truncate_and_tool_name_respect_limits() {
        let long_name = "é".repeat(MAX_TOOL_NAME_LEN);
        let bounded = bounded_tool_name(Some(&long_name), None);
        assert!(bounded.len() <= MAX_TOOL_NAME_LEN);
        assert_eq!(bounded_tool_name(Some("   "), Some("run_cmd")), "run_cmd");
        assert_eq!(bounded_tool_name(None, None), "tool");
    }

    #[test]
    fn permission_summary_includes_command_and_path_and_is_bounded() {
        assert_eq!(MAX_TOOL_SUMMARY_BYTES, 4096);
        let raw = serde_json::json!({ "command": "ls -la /tmp/demo" });
        let detail = extract_input_detail(Some(&raw));
        let locs = vec![PathBuf::from("/tmp/demo/file.txt")];
        let summary =
            build_permission_summary(Some("Run shell"), detail.as_deref(), &locs, "sh").unwrap();
        assert!(summary.contains("ls -la /tmp/demo"));
        assert!(summary.contains("/tmp/demo/file.txt"));
        assert!(summary.len() <= MAX_TOOL_SUMMARY_BYTES);

        let medium = "m".repeat(1000);
        assert_eq!(
            build_permission_summary(Some(&medium), None, &[], "tool").unwrap(),
            medium
        );

        let fallback = build_permission_summary(Some("   "), None, &[], "   ").unwrap();
        assert!(!fallback.trim().is_empty());

        let huge = "x".repeat(MAX_TOOL_SUMMARY_BYTES + 200);
        assert_eq!(
            build_permission_summary(Some(&huge), None, &[], "tool"),
            Err(MAX_TOOL_SUMMARY_BYTES + 200)
        );

        let logged = build_tool_activity_summary(Some(&huge), None, &[], "tool");
        assert!(logged.len() <= MAX_TOOL_SUMMARY_BYTES);
        assert!(logged.ends_with("[terpotong]"));
    }

    #[test]
    fn classify_acp_error_maps_variants_without_leaking_secrets() {
        let secret = "SECRET_API_KEY_SHOULD_NOT_APPEAR";
        let not_cfg = classify_acp_error(&format!(
            "Configuration value not found: GOOSE_PROVIDER {secret}"
        ));
        assert_eq!(
            not_cfg,
            AdapterError::NotConfigured {
                detail: "goose provider is not configured"
            }
        );
        assert!(!not_cfg.to_string().contains(secret));

        let exited = classify_acp_error(&format!("Process exited with exit status: 42: {secret}"));
        assert_eq!(
            exited,
            AdapterError::ProcessExited {
                code: Some(42),
                detail: "goose acp subprocess exited unexpectedly"
            }
        );
        assert!(!exited.to_string().contains(secret));

        assert!(matches!(
            classify_acp_error("request timed out waiting for agent"),
            AdapterError::Timeout { .. }
        ));
        assert!(matches!(
            classify_acp_error("unexpected json-rpc payload"),
            AdapterError::ProtocolError { .. }
        ));
    }
}
