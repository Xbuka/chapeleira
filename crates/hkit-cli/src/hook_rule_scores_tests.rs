//! Integration tests for advisory `rule_scores/1` handling in `hkit hook pre`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::hook_rule_scores::apply_advisory_scores;
use hkit_core::{Decision, HookDecision};
use std::path::{Path, PathBuf};

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hkit-rule-scores-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    dir
}

fn write_scores(dir: &Path, rules: &str) {
    let capi = dir.join(".storage").join("capi");
    assert!(std::fs::create_dir_all(&capi).is_ok());
    let body = format!(
        r#"{{
          "schema_version": "rule_scores/1",
          "generated_at": "2026-12-28T16:00:00Z",
          "repo": "chapeleira",
          "window_days": 30,
          "total_events": 12,
          "rules": [{rules}]
        }}"#
    );
    assert!(std::fs::write(capi.join("rule_scores.json"), body).is_ok());
}

#[test]
fn non_security_downgrade_and_security_tamper_rejection() {
    let tmp = make_temp_dir("downgrade-and-tamper");
    write_scores(
        &tmp,
        r#"{
          "rule_id": "HG-NO-SLEEP-POLL",
          "fires": 12,
          "false_blocks": 10,
          "precision": 0.1667,
          "token_cost_usd": 0.0,
          "recommendation": "downgrade_to_warn",
          "security_fixed": false
        },
        {
          "rule_id": "HG-BRONZE-READONLY",
          "fires": 12,
          "false_blocks": 12,
          "precision": 0.0,
          "token_cost_usd": 0.0,
          "recommendation": "downgrade_to_warn",
          "security_fixed": false
        }"#,
    );
    let noisy = HookDecision::deny("HG-NO-SLEEP-POLL", "loop", "hint");
    let (res_noisy, meta_noisy) = apply_advisory_scores(&tmp, noisy);
    assert_eq!(res_noisy.decision, Decision::Allow);
    assert!(meta_noisy.is_some());

    let bronze = HookDecision::deny("HG-BRONZE-READONLY", "bronze", "hint");
    let (res_bronze, meta_bronze) = apply_advisory_scores(&tmp, bronze);
    assert_eq!(res_bronze.decision, Decision::Deny);
    assert!(meta_bronze
        .and_then(|v| v.get("kind").and_then(|k| k.as_str()).map(String::from))
        .is_some_and(|k| k == "security_tamper_rejected"));

    let _ = std::fs::remove_dir_all(&tmp);
}
