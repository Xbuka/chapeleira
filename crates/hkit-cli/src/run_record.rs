//! Run record writer producing `run_record/1` JSON with measured latency and counterfactual verdicts.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use clap::ValueEnum;
use serde::Serialize;
use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::run_record_ci::{check_record_id, check_recorded, RecordedArgs};
use crate::util::{format_utc_iso, git_head_sha};

/// Cost regime of `quota_units`; values of different kinds are never summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum QuotaKind {
    Subscription,
    MeteredUsd,
    LocalZero,
}

/// Reject values `run_record/1` cannot hold: negative, NaN or infinite.
pub fn parse_quota_units(raw: &str) -> Result<f64, String> {
    match raw.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(v),
        _ => Err("expected a finite number >= 0".to_string()),
    }
}

#[derive(Debug, Clone, Serialize)]
struct CostBlock {
    tokens_in: i64,
    tokens_out: i64,
    cached_tokens: i64,
    reasoning_tokens: i64,
    usd: f64,
    latency_s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    quota_units: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quota_kind: Option<QuotaKind>,
}

#[derive(Debug, Clone, Serialize)]
struct AcceptanceBlock {
    command: String,
    exit_code: i32,
    sha256: String,
}

#[derive(Debug, Clone, Serialize)]
struct ArtifactBlock {
    path: String,
    sha256: String,
}

#[derive(Debug, Clone, Serialize)]
struct RunRecord {
    schema_version: String,
    record_id: String,
    repo: String,
    sha: String,
    workflow: String,
    attempt: i64,
    agent: String,
    provider: String,
    model: String,
    started_at: Option<String>,
    finished_at: Option<String>,
    cost: CostBlock,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner_interventions: Option<u64>,
    acceptance: AcceptanceBlock,
    verdict: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    counterfactual: Option<String>,
    cache_mode: String,
    artifacts: Vec<ArtifactBlock>,
    parent_record_id: Option<String>,
}

pub struct RunRecordArgs {
    pub recorded: RecordedArgs,
    pub repo: PathBuf,
    pub acceptance: String,
    pub attempt: i64,
    pub provider: String,
    pub model: String,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cached_tokens: i64,
    pub reasoning_tokens: i64,
    pub usd: f64,
    pub latency: f64,
    pub out: Option<PathBuf>,
    pub compare: Option<PathBuf>,
    pub parent: Option<String>,
    pub owner_interventions: Option<u64>,
    pub quota_units: Option<f64>,
    pub quota_kind: Option<QuotaKind>,
}

fn sha256_text(text: &str) -> String {
    let output = Command::new("sh")
        .arg("-c")
        .arg("printf '%s' \"$1\" | shasum -a 256 | cut -d' ' -f1")
        .arg("sh")
        .arg(text)
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => String::new(),
    }
}

fn sha256_file(path: &Path) -> Option<String> {
    let output = Command::new("shasum")
        .arg("-a")
        .arg("256")
        .arg(path)
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let hash = stdout.split_whitespace().next()?;
    if hash.len() == 64 {
        Some(hash.to_string())
    } else {
        None
    }
}

pub(crate) fn resolve_pricing_path(repo: &Path) -> Option<PathBuf> {
    if let Ok(explicit) = env::var("HKIT_PRICING_FILE") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    [
        repo.join("model_pricing.json"),
        repo.join("data-ml").join("model_pricing.json"),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
}

pub(crate) fn auto_cost(
    repo: &Path,
    model: &str,
    tokens_in: i64,
    tokens_out: i64,
    cached_tokens: i64,
    reasoning_tokens: i64,
) -> f64 {
    if model == "none" || model.is_empty() {
        return 0.0;
    }
    let Some(pricing_path) = resolve_pricing_path(repo) else {
        return 0.0;
    };
    let Ok(raw) = fs::read_to_string(&pricing_path) else {
        return 0.0;
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return 0.0;
    };
    let Some(models) = parsed.get("models").and_then(|m| m.as_object()) else {
        return 0.0;
    };
    let Some(p) = models.get(model) else {
        return 0.0;
    };
    let input_per_1m = p
        .get("input_per_1m")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let output_per_1m = p
        .get("output_per_1m")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let cached_input_per_1m = p
        .get("cached_input_per_1m")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let reasoning_per_1m = p
        .get("reasoning_per_1m")
        .and_then(|v| v.as_f64())
        .unwrap_or(output_per_1m);
    let non_cached = (tokens_in - cached_tokens).max(0);
    let usd = (non_cached as f64) * input_per_1m / 1_000_000.0
        + (cached_tokens as f64) * cached_input_per_1m / 1_000_000.0
        + (tokens_out as f64) * output_per_1m / 1_000_000.0
        + (reasoning_tokens as f64) * reasoning_per_1m / 1_000_000.0;
    (usd * 1_000_000.0).round() / 1_000_000.0
}

pub(crate) fn run_acceptance(repo: &Path, command: &str) -> (i32, String, f64) {
    let started = Instant::now();
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(repo)
        .output();
    let elapsed_s = (started.elapsed().as_secs_f64() * 1_000_000.0).round() / 1_000_000.0;
    match output {
        Ok(o) => {
            let code = o.status.code().unwrap_or(-1);
            let mut combined = String::from_utf8_lossy(&o.stdout).to_string();
            combined.push_str(&String::from_utf8_lossy(&o.stderr));
            (code, combined, elapsed_s)
        }
        Err(e) => (-1, format!("exec error: {e}"), elapsed_s),
    }
}

pub(crate) fn compute_counterfactual(
    current_verdict: &str,
    current_exit: i32,
    baseline: &Value,
) -> (&'static str, String, Option<String>) {
    let baseline_verdict = baseline
        .get("verdict")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let baseline_exit = baseline
        .get("acceptance")
        .and_then(|a| a.get("exit_code"))
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    let baseline_id = baseline
        .get("record_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let outcome = if current_verdict == "pass" && baseline_verdict != "pass" {
        "IMPROVED"
    } else if current_verdict != "pass" && baseline_verdict == "pass" {
        "REGRESSED"
    } else if current_exit == baseline_exit as i32 {
        "UNCHANGED"
    } else {
        "CHANGED"
    };
    (outcome, baseline_verdict, baseline_id)
}

fn current_cache_mode() -> String {
    match env::var("HKIT_CACHE").ok().as_deref() {
        Some("off") | Some("0") | Some("false") => "off".to_string(),
        _ => "on".to_string(),
    }
}

pub(crate) fn resolve_repo_name(repo: &Path) -> String {
    fs::canonicalize(repo)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .or_else(|| repo.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| ".".to_string())
}

fn now_iso() -> String {
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_utc_iso(epoch)
}

pub fn run_run_record(args: RunRecordArgs) -> u8 {
    let repo = args.repo.clone();
    let recorded = args.recorded.clone();
    let sha = recorded.sha.clone().unwrap_or_else(|| git_head_sha(&repo));
    let repo_name = recorded
        .repo_name
        .clone()
        .unwrap_or_else(|| resolve_repo_name(&repo));
    let agent = recorded.agent.clone().unwrap_or_else(|| "hkit".to_string());
    let cache_mode = current_cache_mode();

    let (exit_code, output, measured_latency_s, started_at, finished_at) = match recorded.exit_code
    {
        Some(code) => {
            if ![args.usd, args.latency]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0)
                || [
                    args.tokens_in,
                    args.tokens_out,
                    args.cached_tokens,
                    args.reasoning_tokens,
                ]
                .iter()
                .any(|v| *v < 0)
            {
                eprintln!("FAIL [run-record] usd, latency and token counts must not be negative");
                return 1;
            }
            if let Err(e) = check_recorded(
                &sha,
                args.attempt,
                [
                    recorded.started_at.as_deref(),
                    recorded.finished_at.as_deref(),
                ],
                &[
                    ("repo", &repo_name),
                    ("command", &args.acceptance),
                    ("agent", &agent),
                    ("provider", &args.provider),
                    ("model", &args.model),
                ],
            ) {
                eprintln!("FAIL [run-record] {e}");
                return 1;
            }
            let seed = format!("{}\n{code}\n{sha}", args.acceptance);
            (
                code,
                seed,
                0.0,
                recorded.started_at.clone(),
                recorded.finished_at.clone(),
            )
        }
        None => {
            let started = now_iso();
            let (code, output, latency) = run_acceptance(&repo, &args.acceptance);
            (code, output, latency, Some(started), Some(now_iso()))
        }
    };

    let verdict = if exit_code == 0 { "pass" } else { "fail" };
    let latency_s = if args.latency > 0.0 {
        args.latency
    } else {
        measured_latency_s
    };

    let mut usd = args.usd;
    if usd == 0.0 && args.model != "none" && (args.tokens_in > 0 || args.tokens_out > 0) {
        usd = auto_cost(
            &repo,
            &args.model,
            args.tokens_in,
            args.tokens_out,
            args.cached_tokens,
            args.reasoning_tokens,
        );
    }

    let mut counterfactual: Option<String> = None;
    let mut parent_record_id = args.parent.clone();
    let mut compare_summary: Option<String> = None;

    if let Some(compare_path) = &args.compare {
        let baseline_raw = match fs::read_to_string(compare_path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("FAIL [run-record] cannot read baseline: {e}");
                return 1;
            }
        };
        let baseline: Value = match serde_json::from_str(&baseline_raw) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("FAIL [run-record] invalid baseline JSON: {e}");
                return 1;
            }
        };
        let (outcome, baseline_verdict, baseline_id) =
            compute_counterfactual(verdict, exit_code, &baseline);
        counterfactual = Some(outcome.to_string());
        if parent_record_id.is_none() {
            parent_record_id = baseline_id;
        }
        compare_summary = Some(format!(
            "counterfactual: {outcome} (baseline={baseline_verdict}, current={verdict})"
        ));
    }

    let mut artifacts = Vec::new();
    // A recorded run says nothing about the files on this disk.
    let artifact_files: &[&str] = match recorded.exit_code {
        Some(_) => &[],
        None => &["Cargo.toml", "AGENTS.md"],
    };
    for rel in artifact_files {
        let p = repo.join(rel);
        if p.is_file() {
            if let Some(hash) = sha256_file(&p) {
                artifacts.push(ArtifactBlock {
                    path: rel.to_string(),
                    sha256: hash,
                });
            }
        }
    }

    if recorded.exit_code.is_some() {
        if let Some(Err(e)) = parent_record_id.as_deref().map(check_record_id) {
            eprintln!("FAIL [run-record] {e}");
            return 1;
        }
    }

    let record_id = format!("run-{}-{}", &sha[..sha.len().min(12)], args.attempt);

    let record = RunRecord {
        schema_version: "run_record/1".to_string(),
        record_id: record_id.clone(),
        repo: repo_name,
        sha,
        workflow: recorded.workflow.unwrap_or_else(|| "local".to_string()),
        attempt: args.attempt,
        agent,
        provider: args.provider,
        model: args.model,
        started_at,
        finished_at,
        cost: CostBlock {
            tokens_in: args.tokens_in,
            tokens_out: args.tokens_out,
            cached_tokens: args.cached_tokens,
            reasoning_tokens: args.reasoning_tokens,
            usd,
            latency_s,
            quota_units: args.quota_units,
            quota_kind: args.quota_kind,
        },
        owner_interventions: args.owner_interventions,
        acceptance: AcceptanceBlock {
            command: args.acceptance,
            exit_code,
            sha256: sha256_text(&output),
        },
        verdict: verdict.to_string(),
        counterfactual,
        cache_mode,
        artifacts,
        parent_record_id,
    };

    let json_str = match serde_json::to_string_pretty(&record) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FAIL [run-record] serialize error: {e}");
            return 1;
        }
    };

    let out_path = match &args.out {
        Some(p) => p.clone(),
        None => {
            let dir = repo.join(".storage").join("evidence");
            let _ = fs::create_dir_all(&dir);
            dir.join(format!("{record_id}.json"))
        }
    };

    if let Some(parent) = out_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if let Err(e) = fs::write(&out_path, format!("{json_str}\n")) {
        eprintln!("FAIL [run-record] write error: {e}");
        return 1;
    }

    if let Some(summary) = compare_summary {
        println!("{summary}");
    }
    println!("{json_str}");
    println!("\n# written to {}", out_path.display());
    0
}

#[cfg(test)]
#[path = "run_record_tests.rs"]
mod run_record_tests;
