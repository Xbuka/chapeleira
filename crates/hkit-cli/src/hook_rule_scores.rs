//! Imperative shell loader applying advisory `rule_scores/1` recommendations fail-closed.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use hkit_core::rule_scores::{apply_rule_scores, parse_rule_scores};
use hkit_core::{Decision, HookDecision};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn scores_path(root: &Path) -> PathBuf {
    if let Ok(raw) = std::env::var("HKIT_RULE_SCORES_PATH") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    root.join(".storage").join("capi").join("rule_scores.json")
}

/// Apply advisory `rule_scores/1` to a `Deny` decision, failing closed on any error
/// or attempted security-rule downgrade.
pub(crate) fn apply_advisory_scores(
    root: &Path,
    decision: HookDecision,
) -> (HookDecision, Option<Value>) {
    if decision.decision != Decision::Deny {
        return (decision, None);
    }
    let path = scores_path(root);
    if !path.exists() {
        return (decision, None);
    }
    let raw = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) => {
            let msg = format!(
                "rule_scores/1 load failed at '{}': {err} (fail-closed keep deny)",
                path.display()
            );
            eprintln!("[hkit rule_scores] {msg}");
            return (
                decision,
                Some(json!({"id": "rule_scores", "kind": "load_error", "message": msg})),
            );
        }
    };
    let scores = match parse_rule_scores(&raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            let msg = format!("rule_scores/1 invalid: {err} (fail-closed keep deny)");
            eprintln!("[hkit rule_scores] {msg}");
            return (
                decision,
                Some(json!({"id": "rule_scores", "kind": "parse_error", "message": msg})),
            );
        }
    };
    let (updated, note) = apply_rule_scores(decision, &scores);
    if let Some(message) = note {
        let kind = if message.starts_with("SECURITY_TAMPER_REJECTED:") {
            "security_tamper_rejected"
        } else {
            "advisory_downgrade"
        };
        eprintln!("[hkit rule_scores] {message}");
        return (
            updated,
            Some(json!({"id": "rule_scores", "kind": kind, "message": message})),
        );
    }
    (updated, None)
}
