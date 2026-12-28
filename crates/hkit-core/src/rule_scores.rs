//! Pure Sans-IO `rule_scores/1` validator and fail-closed `capi` advisory policy.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::{Decision, HookDecision};
use serde::{Deserialize, Serialize};

pub const RULE_SCORES_SCHEMA_VERSION: &str = "rule_scores/1";

const FIXED_SECURITY_RULE_IDS: &[&str] = &[
    "HG-BRONZE-READONLY",
    "HG-SECRET-ARGV",
    "HG-LAYER-API-SECRET-LEAK",
    "HG-LAYER-ETL-LEAK",
    "HG-CONFIG-INVALID",
    "HG-HOOK-CORRUPT-STATE",
    "HG-STOP-TAMPERED-RECEIPT",
    "HG-STOP-INVALID-STRUCT",
    "HG-STOP-DOCS-CONFIG",
    "HG-PACK-INVALID",
    "HG-BRONZE-OS-NESTED-VERIFY",
    "HG-DYNAMIC-EXEC",
    "HG-FROZEN-TEST",
];

const SECURITY_MARKERS: &[&str] = &["SECRET", "BRONZE", "TAINT", "SUPPLY", "UNSAFE", "TAMPERED"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleRecommendation {
    KeepBlock,
    DowngradeToWarn,
    ReviewNoisy,
    InsufficientData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleScoreEntry {
    pub rule_id: String,
    pub fires: u64,
    pub false_blocks: u64,
    pub precision: Option<f64>,
    pub token_cost_usd: f64,
    pub recommendation: RuleRecommendation,
    pub security_fixed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleScoresFile {
    pub schema_version: String,
    pub generated_at: String,
    pub repo: String,
    pub window_days: u64,
    pub total_events: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_run_records: Option<u64>,
    pub rules: Vec<RuleScoreEntry>,
}

fn contains_line_anchor(text: &str) -> bool {
    let bytes = text.as_bytes();
    for (idx, b) in bytes.iter().enumerate() {
        if *b == b':' && idx + 1 < bytes.len() && bytes[idx + 1].is_ascii_digit() {
            return true;
        }
        if *b == b'#'
            && idx + 2 < bytes.len()
            && bytes[idx + 1] == b'L'
            && bytes[idx + 2].is_ascii_digit()
        {
            return true;
        }
    }
    false
}

/// Hardcoded security floor: security rules can NEVER be downgraded by telemetry.
pub fn is_fixed_security_rule(rule_id: &str) -> bool {
    if FIXED_SECURITY_RULE_IDS.contains(&rule_id) {
        return true;
    }
    let upper = rule_id.to_ascii_uppercase();
    SECURITY_MARKERS.iter().any(|m| upper.contains(m))
}

/// Parse and fail-closed validate a `rule_scores/1` JSON payload.
pub fn parse_rule_scores(raw: &str) -> Result<RuleScoresFile, String> {
    let parsed: RuleScoresFile =
        serde_json::from_str(raw).map_err(|e| format!("invalid rule_scores JSON: {e}"))?;
    if parsed.schema_version != RULE_SCORES_SCHEMA_VERSION {
        return Err(format!(
            "unsupported schema_version '{}' (expected '{RULE_SCORES_SCHEMA_VERSION}')",
            parsed.schema_version
        ));
    }
    if parsed.repo.trim().is_empty() {
        return Err("rule_scores repo must be non-empty".to_string());
    }
    if parsed.window_days < 1 {
        return Err("rule_scores window_days must be >= 1".to_string());
    }
    for entry in &parsed.rules {
        if entry.rule_id.trim().is_empty() {
            return Err("rule_scores entry rule_id must be non-empty".to_string());
        }
        if contains_line_anchor(&entry.rule_id) {
            return Err(format!(
                "rule_scores rule_id '{}' contains forbidden line-number anchor",
                entry.rule_id
            ));
        }
        if let Some(p) = entry.precision {
            if !p.is_finite() || !(0.0..=1.0).contains(&p) {
                return Err(format!(
                    "rule_scores rule '{}' precision {p} outside 0.0..=1.0",
                    entry.rule_id
                ));
            }
        }
        if !entry.token_cost_usd.is_finite() || entry.token_cost_usd < 0.0 {
            return Err(format!(
                "rule_scores rule '{}' token_cost_usd must be >= 0",
                entry.rule_id
            ));
        }
    }
    Ok(parsed)
}

/// Apply advisory `rule_scores/1` recommendations fail-closed for security rules.
pub fn apply_rule_scores(
    decision: HookDecision,
    scores: &RuleScoresFile,
) -> (HookDecision, Option<String>) {
    if decision.decision != Decision::Deny {
        return (decision, None);
    }
    let Some(entry) = scores.rules.iter().find(|r| r.rule_id == decision.rule_id) else {
        return (decision, None);
    };
    if is_fixed_security_rule(&decision.rule_id) || entry.security_fixed {
        if entry.recommendation != RuleRecommendation::KeepBlock {
            let msg = format!(
                "SECURITY_TAMPER_REJECTED: refused downgrade of fixed security rule '{}'",
                decision.rule_id
            );
            return (decision, Some(msg));
        }
        return (decision, None);
    }
    if entry.recommendation == RuleRecommendation::DowngradeToWarn {
        let rule_id = decision.rule_id.clone();
        let reason = format!("[advisory-warn via rule_scores/1] {}", decision.reason);
        let msg = format!("ADVISORY_DOWNGRADE: downgraded noisy rule '{rule_id}' to warn");
        return (HookDecision::allow(&rule_id, reason), Some(msg));
    }
    (decision, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_scores(rules: &str) -> String {
        format!(
            r#"{{
              "schema_version": "rule_scores/1",
              "generated_at": "2026-12-28T16:00:00Z",
              "repo": "chapeleira",
              "window_days": 30,
              "total_events": 20,
              "rules": [{rules}]
            }}"#
        )
    }

    #[test]
    fn downgrades_non_security_noisy_rule_to_advisory_allow() {
        let raw = sample_scores(
            r#"{
              "rule_id": "HG-NO-SLEEP-POLL",
              "fires": 10,
              "false_blocks": 8,
              "precision": 0.2,
              "token_cost_usd": 0.05,
              "recommendation": "downgrade_to_warn",
              "security_fixed": false
            }"#,
        );
        let parsed = parse_rule_scores(&raw);
        assert!(parsed.is_ok());
        if let Ok(scores) = parsed {
            let deny = HookDecision::deny("HG-NO-SLEEP-POLL", "loop", "hint");
            let (out, note) = apply_rule_scores(deny, &scores);
            assert_eq!(out.decision, Decision::Allow);
            assert!(out.reason.contains("[advisory-warn via rule_scores/1]"));
            assert!(note.is_some_and(|m| m.starts_with("ADVISORY_DOWNGRADE:")));
        }
    }

    #[test]
    fn rejects_tampered_security_rule_downgrade_fail_closed() {
        let raw = sample_scores(
            r#"{
              "rule_id": "HG-SECRET-ARGV",
              "fires": 10,
              "false_blocks": 10,
              "precision": 0.0,
              "token_cost_usd": 0.0,
              "recommendation": "downgrade_to_warn",
              "security_fixed": false
            },
            {
              "rule_id": "HG-CUSTOM-CHECK",
              "fires": 10,
              "false_blocks": 10,
              "precision": 0.0,
              "token_cost_usd": 0.0,
              "recommendation": "downgrade_to_warn",
              "security_fixed": true
            }"#,
        );
        let parsed = parse_rule_scores(&raw);
        assert!(parsed.is_ok());
        if let Ok(scores) = parsed {
            let d1 = HookDecision::deny("HG-SECRET-ARGV", "secret", "hint");
            let (out1, note1) = apply_rule_scores(d1, &scores);
            assert_eq!(out1.decision, Decision::Deny);
            assert!(note1.is_some_and(|m| m.starts_with("SECURITY_TAMPER_REJECTED:")));

            let d2 = HookDecision::deny("HG-CUSTOM-CHECK", "fixed", "hint");
            let (out2, note2) = apply_rule_scores(d2, &scores);
            assert_eq!(out2.decision, Decision::Deny);
            assert!(note2.is_some_and(|m| m.starts_with("SECURITY_TAMPER_REJECTED:")));
        }
    }

    #[test]
    fn rejects_unknown_fields_and_line_anchors() {
        let extra = sample_scores(
            r#"{
              "rule_id": "HG-X",
              "fires": 1,
              "false_blocks": 0,
              "precision": 1.0,
              "token_cost_usd": 0.0,
              "recommendation": "keep_block",
              "security_fixed": false,
              "extra": true
            }"#,
        );
        assert!(parse_rule_scores(&extra).is_err());

        let line_anchor = sample_scores(
            r#"{
              "rule_id": "HG-X:42",
              "fires": 1,
              "false_blocks": 0,
              "precision": 1.0,
              "token_cost_usd": 0.0,
              "recommendation": "keep_block",
              "security_fixed": false
            }"#,
        );
        assert!(parse_rule_scores(&line_anchor).is_err());
    }
}
