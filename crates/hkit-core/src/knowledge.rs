//! Sans-IO, fail-closed reader for `knowledge_pack/1` (CHA-S-008).
//!
//! Every entry is rebuilt from its source file and compared, mirroring the
//! producer (`tempo-palavras`), so an edited pack or a changed source is refused.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::indio_validate::contains_home_path;
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SCHEMA_VERSION: &str = "knowledge_pack/1";
const TIME_FORMAT: &str = "%Y-%m-%dT%H:%M:%SZ";
const CLOCK_SKEW_MINUTES: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackScope {
    Global,
    Repo,
    Slice,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeEntry {
    pub id: String,
    pub title: String,
    pub content: String,
    pub tokens_est: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeSource {
    pub path: String,
    pub sha256: String,
    pub anchor_symbol: String,
    pub kind: String,
    pub entries: Vec<KnowledgeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackProvenance {
    pub commit_sha: String,
    pub generator: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedactionReport {
    pub scanner: String,
    pub scanner_version: String,
    pub findings: u64,
    pub report_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgePack {
    pub schema_version: String,
    pub pack_id: String,
    pub version: String,
    pub repo: String,
    pub scope: PackScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice_id: Option<String>,
    pub generated_at: String,
    pub ttl_days: u32,
    pub redacted: bool,
    pub redaction_report: RedactionReport,
    pub provenance: PackProvenance,
    pub sources: Vec<KnowledgeSource>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn is_hex(value: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&value.len())
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_contract(path: &str) -> bool {
    ["docs/milestones/", "docs/specs/", "docs/tasks/"]
        .iter()
        .filter_map(|dir| path.strip_prefix(dir))
        .any(|name| !name.contains('/') && (name.ends_with(".yaml") || name.ends_with(".yml")))
}

fn is_markdown(path: &str) -> bool {
    path == "AGENTS.md"
        || path == "docs/intent.md"
        || ["docs/vision/", "docs/adr/"]
            .iter()
            .filter_map(|dir| path.strip_prefix(dir))
            .any(|name| !name.contains('/') && name.ends_with(".md"))
}

fn yaml_str(doc: &yaml_serde::Value, key: &str) -> Option<String> {
    doc.get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn entry(number: usize, title: String, content: &str) -> KnowledgeEntry {
    KnowledgeEntry {
        id: number.to_string(),
        title,
        content: content.to_string(),
        tokens_est: (content.chars().count() as u64 / 4).max(1),
    }
}

fn split_sections(body: &str) -> Vec<&str> {
    let mut starts = vec![0];
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        if offset > 0 && line.starts_with("## ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    starts.push(body.len());
    starts
        .windows(2)
        .filter_map(|w| body.get(w[0]..w[1]))
        .collect()
}

/// Rebuild one `sources[]` item from the file text, as the producer does.
fn build_source(path: &str, text: &str) -> Result<KnowledgeSource, String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (symbol, kind, entries) = if is_contract(path) {
        let doc: yaml_serde::Value = yaml_serde::from_str(text)
            .map_err(|e| format!("source is not valid YAML: {path}: {e}"))?;
        let symbol = yaml_str(&doc, "id").unwrap_or_else(|| name.to_string());
        let title = yaml_str(&doc, "title").unwrap_or_else(|| symbol.clone());
        (symbol, "schema", vec![entry(1, title, text.trim())])
    } else {
        let (front, body) = text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
            .map_or((None, text), |(front, body)| (Some(front), body));
        let front_id = front
            .and_then(|f| yaml_serde::from_str::<yaml_serde::Value>(f).ok())
            .and_then(|doc| yaml_str(&doc, "id"));
        let heading = body
            .lines()
            .find_map(|l| l.strip_prefix("# ").filter(|h| !h.is_empty()))
            .map(|h| h.trim().to_string());
        let symbol = front_id.or(heading).unwrap_or_else(|| name.to_string());
        let mut entries = Vec::new();
        for chunk in split_sections(body) {
            let chunk = chunk.trim();
            let Some(first) = chunk.lines().next() else {
                continue;
            };
            let title = first.trim_start_matches(['#', ' ']).trim();
            let title = if title.is_empty() { &symbol } else { title };
            entries.push(entry(entries.len() + 1, title.to_string(), chunk));
        }
        (symbol, "section", entries)
    };
    Ok(KnowledgeSource {
        path: path.to_string(),
        sha256: sha256_hex(text.as_bytes()),
        anchor_symbol: symbol,
        kind: kind.to_string(),
        entries,
    })
}

fn pack_version(sources: &[KnowledgeSource]) -> String {
    let joined: String = sources
        .iter()
        .map(|s| format!("{}\0{}\n", s.path, s.sha256))
        .collect();
    sha256_hex(joined.as_bytes())
}

/// Parse a pack and check its envelope: schema, redaction, TTL and requested scope.
/// The caller must still pass the result to [`verify_sources`].
pub fn parse_pack(
    json: &str,
    now: DateTime<Utc>,
    slice_id: Option<&str>,
) -> Result<KnowledgePack, String> {
    let pack: KnowledgePack =
        serde_json::from_str(json).map_err(|e| format!("invalid knowledge pack: {e}"))?;
    if pack.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported schema_version '{}'",
            pack.schema_version
        ));
    }
    let report = &pack.redaction_report;
    if !pack.redacted
        || report.findings != 0
        || report.scanner != "gitleaks"
        || report.scanner_version.is_empty()
        || !is_hex(&report.report_sha256, 64, 64)
    {
        return Err("knowledge pack is not proven redacted".to_string());
    }
    if pack.pack_id.is_empty()
        || pack.repo.is_empty()
        || pack.provenance.generator.is_empty()
        || !is_hex(&pack.provenance.commit_sha, 7, 40)
        || !(1..=365).contains(&pack.ttl_days)
        || pack.sources.is_empty()
    {
        return Err("knowledge pack violates knowledge_pack/1".to_string());
    }
    if (pack.scope == PackScope::Slice) != pack.slice_id.is_some() {
        return Err("slice_id is required for scope slice and only for it".to_string());
    }
    if pack.slice_id.is_some() && pack.slice_id.as_deref() != slice_id {
        return Err("slice pack does not match the requested --slice-id".to_string());
    }
    let generated = NaiveDateTime::parse_from_str(&pack.generated_at, TIME_FORMAT)
        .map_err(|e| format!("invalid generated_at: {e}"))?
        .and_utc();
    if generated > now + Duration::minutes(CLOCK_SKEW_MINUTES) {
        return Err("knowledge pack is dated in the future".to_string());
    }
    if now > generated + Duration::days(i64::from(pack.ttl_days)) {
        return Err("knowledge pack expired".to_string());
    }
    Ok(pack)
}

/// Rebuild every source through `read_source` and require an exact match.
pub fn verify_sources(
    pack: &KnowledgePack,
    read_source: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    for source in &pack.sources {
        let path = source.path.as_str();
        if path.contains("..") || !(is_contract(path) || is_markdown(path)) {
            return Err(format!("source outside the allowed set: {path}"));
        }
        let text = read_source(path)?;
        if source.entries.is_empty() || build_source(path, &text)? != *source {
            return Err(format!("source changed or pack edited: {path}"));
        }
        if source
            .entries
            .iter()
            .any(|e| contains_home_path(&e.content))
        {
            return Err(format!("local home path in source: {path}"));
        }
    }
    if pack.version != pack_version(&pack.sources) {
        return Err("pack version does not match its sources".to_string());
    }
    Ok(())
}

#[cfg(test)]
#[path = "knowledge_tests.rs"]
mod tests;
