#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::{
    auto_cost, compute_counterfactual, resolve_repo_name, run_run_record, QuotaKind, RunRecordArgs,
};
use crate::cli::Cli;
use clap::Parser;
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = env::temp_dir().join(format!("hkit-run-record-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn base_args(repo: PathBuf, acceptance: &str, out: PathBuf) -> RunRecordArgs {
    RunRecordArgs {
        repo,
        acceptance: acceptance.to_string(),
        attempt: 1,
        provider: "none".to_string(),
        model: "none".to_string(),
        tokens_in: 0,
        tokens_out: 0,
        cached_tokens: 0,
        reasoning_tokens: 0,
        usd: 0.0,
        latency: 0.0,
        out: Some(out),
        compare: None,
        parent: None,
        owner_interventions: None,
        quota_units: None,
        quota_kind: None,
        recorded: Default::default(),
    }
}

#[test]
fn writes_valid_run_record_with_measured_latency() {
    let dir = temp_dir("valid");
    let out = dir.join("rec.json");
    let code = run_run_record(base_args(dir.clone(), "true", out.clone()));
    assert_eq!(code, 0);

    let data: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(data["schema_version"], "run_record/1");
    assert_eq!(data["verdict"], "pass");
    assert!(data["cost"]["latency_s"].as_f64().unwrap() > 0.0);
    assert!(data["counterfactual"].is_null());
    assert_eq!(data["acceptance"]["exit_code"], 0);
    assert_eq!(data["acceptance"]["sha256"].as_str().unwrap().len(), 64);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn auto_cost_reads_repo_root_pricing_json() {
    let dir = temp_dir("cost");
    fs::write(
        dir.join("model_pricing.json"),
        json!({
            "models": {
                "test/model": {
                    "input_per_1m": 2.0,
                    "output_per_1m": 8.0,
                    "cached_input_per_1m": 0.5,
                    "reasoning_per_1m": 10.0
                }
            }
        })
        .to_string(),
    )
    .unwrap();

    let usd = auto_cost(&dir, "test/model", 1000, 500, 200, 100);
    // (800*2 + 200*0.5 + 500*8 + 100*10) / 1e6 = 0.0067
    assert!((usd - 0.0067).abs() < 1e-6, "unexpected usd: {usd}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn counterfactual_verdicts_and_parent_link() {
    let fail_base = json!({
        "record_id": "run-0123456789ab-1",
        "verdict": "fail",
        "acceptance": { "exit_code": 1 }
    });
    let pass_base = json!({
        "record_id": "run-0123456789ab-2",
        "verdict": "pass",
        "acceptance": { "exit_code": 0 }
    });

    assert_eq!(compute_counterfactual("pass", 0, &fail_base).0, "IMPROVED");
    assert_eq!(compute_counterfactual("fail", 1, &pass_base).0, "REGRESSED");
    assert_eq!(compute_counterfactual("pass", 0, &pass_base).0, "UNCHANGED");
    assert_eq!(compute_counterfactual("fail", 1, &fail_base).0, "UNCHANGED");

    let dir = temp_dir("cf");
    let baseline_path = dir.join("baseline.json");
    let after_path = dir.join("after.json");
    assert_eq!(
        run_run_record(base_args(dir.clone(), "exit 1", baseline_path.clone())),
        0
    );
    let mut after_args = base_args(dir.clone(), "true", after_path.clone());
    after_args.attempt = 2;
    after_args.compare = Some(baseline_path);
    assert_eq!(run_run_record(after_args), 0);

    let after_data: Value =
        serde_json::from_str(&fs::read_to_string(&after_path).unwrap()).unwrap();
    let base_data: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("baseline.json")).unwrap()).unwrap();
    assert_eq!(after_data["counterfactual"], "IMPROVED");
    assert_eq!(after_data["parent_record_id"], base_data["record_id"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn respects_cache_off_env() {
    let dir = temp_dir("cacheoff");
    let out = dir.join("rec.json");
    env::set_var("HKIT_CACHE", "off");
    let code = run_run_record(base_args(dir.clone(), "true", out.clone()));
    env::remove_var("HKIT_CACHE");
    assert_eq!(code, 0);

    let data: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(data["cache_mode"], "off");
    assert_eq!(data["verdict"], "pass");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn canonicalizes_dot_repo_name() {
    let resolved = resolve_repo_name(std::path::Path::new("."));
    assert_ne!(resolved, ".");
    assert!(!resolved.is_empty());

    let dir = temp_dir("dotrepo");
    let dot_child = dir.join(".");
    let expected = dir.file_name().unwrap().to_string_lossy().to_string();
    assert_eq!(resolve_repo_name(&dot_child), expected);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn omits_unmeasured_intent_metrics_and_writes_given_ones() {
    let dir = temp_dir("metrics");
    let out = dir.join("rec.json");
    let read = || -> Value { serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap() };

    assert_eq!(
        run_run_record(base_args(dir.clone(), "true", out.clone())),
        0
    );
    let data = read();
    assert!(data.get("owner_interventions").is_none());
    assert!(data["cost"].get("quota_units").is_none());
    assert!(data["cost"].get("quota_kind").is_none());

    let mut args = base_args(dir.clone(), "true", out.clone());
    args.owner_interventions = Some(0);
    args.quota_units = Some(1.5);
    args.quota_kind = Some(QuotaKind::MeteredUsd);
    assert_eq!(run_run_record(args), 0);
    let data = read();
    assert_eq!(data["owner_interventions"], 0);
    assert_eq!(data["cost"]["quota_units"], 1.5);
    assert_eq!(data["cost"]["quota_kind"], "metered_usd");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_rejects_invalid_quota_flags() {
    let parse =
        |extra: &[&str]| Cli::try_parse_from(["hkit", "run-record"].iter().chain(extra)).is_ok();
    assert!(parse(&["--quota-units", "2", "--quota-kind", "local_zero"]));
    assert!(parse(&["--quota-kind", "subscription"]));
    assert!(!parse(&["--quota-units", "2"]));
    assert!(!parse(&[
        "--quota-units=-1",
        "--quota-kind",
        "subscription"
    ]));
    assert!(!parse(&[
        "--quota-units",
        "NaN",
        "--quota-kind",
        "subscription"
    ]));
}

#[test]
fn records_a_finished_run_without_executing_it() {
    let dir = temp_dir("recorded");
    let out = dir.join("rec.json");
    let mut args = base_args(dir.clone(), "touch ran", out.clone());
    args.recorded.exit_code = Some(3);
    args.recorded.sha = Some("0123456789abcdef0123456789abcdef01234567".into());
    args.recorded.repo_name = Some("paje".into());
    args.recorded.workflow = Some("ci".into());
    args.recorded.agent = Some("github-actions".into());
    args.recorded.started_at = Some("2026-12-30T01:02:03Z".into());
    assert_eq!(run_run_record(args), 0);
    assert!(!dir.join("ran").exists(), "the command must not run");

    let data: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(data["record_id"], "run-0123456789ab-1");
    assert_eq!(data["repo"], "paje");
    assert_eq!(data["workflow"], "ci");
    assert_eq!(data["agent"], "github-actions");
    assert_eq!(data["verdict"], "fail");
    assert_eq!(data["started_at"], "2026-12-30T01:02:03Z");
    assert!(data["finished_at"].is_null());
    assert_eq!(data["artifacts"], json!([]));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_recorded_run_with_sensitive_or_malformed_input_writes_nothing() {
    let dir = temp_dir("recorded-refused");
    let out = dir.join("rec.json");
    let token = format!("echo ghp_{}", "a".repeat(30));
    for (command, sha) in [
        ("cat /home/someone/x", "0123456"),
        ("cat ~/.claude/x", "0123456"),
        (token.as_str(), "0123456"),
        ("mise run check", "not-a-sha"),
    ] {
        let mut args = base_args(dir.clone(), command, out.clone());
        args.recorded.exit_code = Some(0);
        args.recorded.sha = Some(sha.to_string());
        assert_eq!(run_run_record(args), 1, "{command} {sha}");
        assert!(!out.exists());
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_recorded_run_refuses_a_free_text_parent_and_negative_cost() {
    let dir = temp_dir("recorded-parent");
    let out = dir.join("rec.json");
    let recorded = |args: &mut RunRecordArgs| {
        args.recorded.exit_code = Some(0);
        args.recorded.sha = Some("0123456".into());
    };
    let mut args = base_args(dir.clone(), "true", out.clone());
    recorded(&mut args);
    args.parent = Some("/home/someone/x".into());
    assert_eq!(run_run_record(args), 1);
    let mut args = base_args(dir.clone(), "true", out.clone());
    recorded(&mut args);
    args.usd = -1.0;
    assert_eq!(run_run_record(args), 1);
    assert!(!out.exists());
    let _ = fs::remove_dir_all(&dir);
}
