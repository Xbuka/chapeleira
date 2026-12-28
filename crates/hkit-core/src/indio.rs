//! Sans-IO `ContractStore` Port, Plane 1 domain types, and deterministic query engine (`indio`).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::indio_validate::{
    contains_home_path, validate_glossary, validate_milestone, validate_spec, validate_task,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Provenance metadata proving which repository, ref, and commit served a query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractSource {
    pub repo: String,
    pub git_ref: String,
    pub commit_sha: String,
    pub adapter: String,
}

/// Read-only Port for Plane 1 contracts (`main` branch only by CQRS invariant).
pub trait ContractStore {
    fn source(&self) -> ContractSource;
    fn read_file(&self, rel_path: &str) -> Result<String, String>;
    fn list_dir(&self, rel_dir: &str) -> Result<Vec<String>, String>;
}

/// Deterministic in-memory `ContractStore` adapter for unit and contract tests.
#[derive(Debug, Clone)]
pub struct MemoryContractStore {
    source: ContractSource,
    files: BTreeMap<String, String>,
}

impl MemoryContractStore {
    pub fn new(source: ContractSource) -> Self {
        Self {
            source,
            files: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, rel_path: impl Into<String>, content: impl Into<String>) {
        let normalized = rel_path.into().trim_start_matches("./").to_string();
        self.files.insert(normalized, content.into());
    }
}

impl ContractStore for MemoryContractStore {
    fn source(&self) -> ContractSource {
        self.source.clone()
    }

    fn read_file(&self, rel_path: &str) -> Result<String, String> {
        let normalized = rel_path.trim_start_matches("./");
        self.files
            .get(normalized)
            .cloned()
            .ok_or_else(|| format!("file not found in contract store: {normalized}"))
    }

    fn list_dir(&self, rel_dir: &str) -> Result<Vec<String>, String> {
        let prefix = format!("{}/", rel_dir.trim_matches('/'));
        Ok(self
            .files
            .keys()
            .filter(|k| k.starts_with(&prefix))
            .cloned()
            .collect())
    }
}

/// Line-number-free AST anchor matching `ast_anchor.schema.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AstAnchor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub path: String,
    pub symbol: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ast_hash: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MilestoneStatus {
    Planned,
    Active,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExitCriterion {
    pub id: String,
    pub statement: String,
    pub metric: String,
    pub threshold: String,
    pub proof: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NfrTradeoffs {
    pub improves: Vec<String>,
    pub degrades: Vec<String>,
    pub mitigation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MilestoneContract {
    pub schema_version: String,
    pub id: String,
    pub version: String,
    pub kind: String,
    pub repo: String,
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_milestone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_repos: Option<Vec<String>>,
    pub title: String,
    pub objective: String,
    pub depends_on: Vec<String>,
    pub in_scope: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub exit_criteria: Vec<ExitCriterion>,
    pub nfr_tradeoffs: NfrTradeoffs,
    pub specs: Vec<String>,
    pub status: MilestoneStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related: Option<Vec<String>>,
    pub updated: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpecDelivery {
    Draft,
    Approved,
    Partial,
    ImplementedUnverified,
    Verified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcItem {
    pub id: String,
    pub layer: String,
    pub statement: String,
    pub oracle: String,
    pub recipe: String,
    pub threshold: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramItem {
    pub title: String,
    pub mermaid: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecContract {
    pub schema_version: String,
    pub id: String,
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    pub milestone: String,
    pub title: String,
    pub why: String,
    pub delivery: SpecDelivery,
    pub risk_class: String,
    pub owner_only: bool,
    pub depends_on: Vec<String>,
    pub in_scope: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub anchors: Vec<AstAnchor>,
    pub verify_layers: Vec<String>,
    pub acs: Vec<AcItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagrams: Option<Vec<DiagramItem>>,
    pub tasks: Vec<String>,
    pub updated: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutorHint {
    Any,
    Frontier,
    Local,
    Copilot,
    Claude,
    Grio,
    Owner,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskContract {
    pub schema_version: String,
    pub id: String,
    pub spec: String,
    pub milestone: String,
    pub repo: String,
    pub title: String,
    pub objective: String,
    pub executor_hint: ExecutorHint,
    pub acs: Vec<String>,
    pub anchors: Vec<AstAnchor>,
    pub touch: Vec<String>,
    pub tests_frozen: Vec<String>,
    pub verify_commands: Vec<String>,
    pub done_when: String,
    pub max_diff_lines: u32,
    pub updated: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlossaryTerm {
    pub term: String,
    pub definition: String,
    pub owner_repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases_forbidden: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlossaryContract {
    pub schema_version: String,
    pub repo: String,
    pub updated: String,
    pub terms: Vec<GlossaryTerm>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecSummary {
    pub id: String,
    pub repo: String,
    pub milestone: String,
    pub delivery: SpecDelivery,
    pub title: String,
    pub source: ContractSource,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskSummary {
    pub id: String,
    pub repo: String,
    pub spec: String,
    pub milestone: String,
    pub executor_hint: ExecutorHint,
    pub title: String,
    pub source: ContractSource,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecQueryResult {
    pub source: ContractSource,
    pub spec: SpecContract,
    pub matched_glossary: Vec<GlossaryTerm>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskQueryResult {
    pub source: ContractSource,
    pub task: TaskContract,
    pub matched_glossary: Vec<GlossaryTerm>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GlossaryQueryResult {
    pub source: ContractSource,
    pub terms: Vec<GlossaryTerm>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewQueryResult {
    pub source: ContractSource,
    pub policy_markdown: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusQueryResult {
    pub source: ContractSource,
    pub status_markdown: String,
    pub milestones: Vec<MilestoneContract>,
}

fn ensure_main_source(store: &dyn ContractStore) -> Result<ContractSource, String> {
    let source = store.source();
    if source.git_ref != "main" {
        return Err(format!(
            "refusing non-main contract source {}@{} (indio reads strictly from main)",
            source.repo, source.git_ref
        ));
    }
    Ok(source)
}

fn yaml_entries(store: &dyn ContractStore, rel_dir: &str) -> Result<Vec<String>, String> {
    let mut paths: Vec<String> = store
        .list_dir(rel_dir)?
        .into_iter()
        .filter(|p| p.ends_with(".yaml") || p.ends_with(".yml"))
        .collect();
    paths.sort();
    Ok(paths)
}

fn parse_and_check<T>(
    raw: &str,
    file: &str,
    validator: impl Fn(&str, &T) -> Vec<crate::indio_validate::ValidationIssue>,
) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    let doc: T = yaml_serde::from_str(raw).map_err(|e| format!("{file}: YAML parse error: {e}"))?;
    let issues = validator(file, &doc);
    if !issues.is_empty() {
        let summary = issues
            .iter()
            .take(5)
            .map(|i| format!("{} [{}]: {}", i.file, i.path, i.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("validation failed ({}): {summary}", issues.len()));
    }
    Ok(doc)
}

pub fn load_glossary(store: &dyn ContractStore) -> Result<GlossaryContract, String> {
    ensure_main_source(store)?;
    let raw = store.read_file("docs/glossary.yaml")?;
    parse_and_check(&raw, "docs/glossary.yaml", validate_glossary)
}

pub fn load_milestones(store: &dyn ContractStore) -> Result<Vec<MilestoneContract>, String> {
    ensure_main_source(store)?;
    let mut items = Vec::new();
    for path in yaml_entries(store, "docs/milestones")? {
        let raw = store.read_file(&path)?;
        items.push(parse_and_check(&raw, &path, validate_milestone)?);
    }
    Ok(items)
}

pub fn load_specs(store: &dyn ContractStore) -> Result<Vec<SpecContract>, String> {
    ensure_main_source(store)?;
    let mut items = Vec::new();
    for path in yaml_entries(store, "docs/specs")? {
        let raw = store.read_file(&path)?;
        items.push(parse_and_check(&raw, &path, validate_spec)?);
    }
    Ok(items)
}

pub fn load_tasks(store: &dyn ContractStore) -> Result<Vec<TaskContract>, String> {
    ensure_main_source(store)?;
    let mut items = Vec::new();
    for path in yaml_entries(store, "docs/tasks")? {
        let raw = store.read_file(&path)?;
        items.push(parse_and_check(&raw, &path, validate_task)?);
    }
    Ok(items)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_term_boundary(haystack_lower: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return false;
    }
    let bytes = haystack_lower.as_bytes();
    let mut offset = 0;
    while let Some(pos) = haystack_lower[offset..].find(needle_lower) {
        let start = offset + pos;
        let end = start + needle_lower.len();
        let before_ok = start == 0 || !is_word_byte(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_word_byte(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

/// Match glossary terms strictly on non-identifier word boundaries (case-insensitive).
pub fn match_glossary_terms(glossary: &GlossaryContract, text: &str) -> Vec<GlossaryTerm> {
    let hay = text.to_ascii_lowercase();
    glossary
        .terms
        .iter()
        .filter(|entry| contains_term_boundary(&hay, &entry.term.trim().to_ascii_lowercase()))
        .cloned()
        .collect()
}

fn spec_search_text(spec: &SpecContract) -> String {
    let mut parts = vec![
        spec.id.clone(),
        spec.repo.clone(),
        spec.title.clone(),
        spec.why.clone(),
    ];
    parts.extend(spec.in_scope.iter().cloned());
    for ac in &spec.acs {
        parts.push(ac.statement.clone());
        parts.push(ac.oracle.clone());
    }
    parts.join(" ")
}

fn task_search_text(task: &TaskContract) -> String {
    let mut parts = vec![
        task.id.clone(),
        task.repo.clone(),
        task.title.clone(),
        task.objective.clone(),
        task.done_when.clone(),
    ];
    parts.extend(task.touch.iter().cloned());
    parts.join(" ")
}

pub fn list_specs(
    brain: &dyn ContractStore,
    repo_store: Option<&dyn ContractStore>,
) -> Result<Vec<SpecSummary>, String> {
    let mut out = Vec::new();
    for store in repo_store.into_iter().chain(std::iter::once(brain)) {
        let source = ensure_main_source(store)?;
        for spec in load_specs(store)? {
            out.push(SpecSummary {
                id: spec.id,
                repo: spec.repo,
                milestone: spec.milestone,
                delivery: spec.delivery,
                title: spec.title,
                source: source.clone(),
            });
        }
    }
    Ok(out)
}

pub fn list_tasks(
    brain: &dyn ContractStore,
    repo_store: Option<&dyn ContractStore>,
) -> Result<Vec<TaskSummary>, String> {
    let mut out = Vec::new();
    for store in repo_store.into_iter().chain(std::iter::once(brain)) {
        let source = ensure_main_source(store)?;
        for task in load_tasks(store)? {
            out.push(TaskSummary {
                id: task.id,
                repo: task.repo,
                spec: task.spec,
                milestone: task.milestone,
                executor_hint: task.executor_hint,
                title: task.title,
                source: source.clone(),
            });
        }
    }
    Ok(out)
}

pub fn query_spec(
    brain: &dyn ContractStore,
    repo_store: Option<&dyn ContractStore>,
    id: &str,
) -> Result<SpecQueryResult, String> {
    let glossary = load_glossary(brain)?;
    for store in repo_store.into_iter().chain(std::iter::once(brain)) {
        let source = ensure_main_source(store)?;
        if let Some(spec) = load_specs(store)?.into_iter().find(|s| s.id == id) {
            let matched_glossary = match_glossary_terms(&glossary, &spec_search_text(&spec));
            return Ok(SpecQueryResult {
                source,
                spec,
                matched_glossary,
            });
        }
    }
    Err(format!("spec not found on main: {id}"))
}

pub fn query_task(
    brain: &dyn ContractStore,
    repo_store: Option<&dyn ContractStore>,
    id: &str,
) -> Result<TaskQueryResult, String> {
    let glossary = load_glossary(brain)?;
    for store in repo_store.into_iter().chain(std::iter::once(brain)) {
        let source = ensure_main_source(store)?;
        if let Some(task) = load_tasks(store)?.into_iter().find(|t| t.id == id) {
            let matched_glossary = match_glossary_terms(&glossary, &task_search_text(&task));
            return Ok(TaskQueryResult {
                source,
                task,
                matched_glossary,
            });
        }
    }
    Err(format!("task not found on main: {id}"))
}

pub fn query_glossary(
    brain: &dyn ContractStore,
    term: Option<&str>,
    match_text: Option<&str>,
) -> Result<GlossaryQueryResult, String> {
    let source = ensure_main_source(brain)?;
    let glossary = load_glossary(brain)?;
    let terms = match (term, match_text) {
        (Some(wanted), _) => {
            let norm = wanted.trim().to_ascii_lowercase();
            let found: Vec<GlossaryTerm> = glossary
                .terms
                .into_iter()
                .filter(|t| t.term.trim().to_ascii_lowercase() == norm)
                .collect();
            if found.is_empty() {
                return Err(format!("glossary term not found on main: {wanted}"));
            }
            found
        }
        (None, Some(text)) => match_glossary_terms(&glossary, text),
        (None, None) => glossary.terms,
    };
    Ok(GlossaryQueryResult { source, terms })
}

pub fn query_review(brain: &dyn ContractStore) -> Result<ReviewQueryResult, String> {
    let source = ensure_main_source(brain)?;
    let policy_markdown = brain.read_file("REVIEW.md")?;
    if contains_home_path(&policy_markdown) {
        return Err("REVIEW.md on main contains a forbidden local home path".to_string());
    }
    Ok(ReviewQueryResult {
        source,
        policy_markdown,
    })
}

pub fn query_status(brain: &dyn ContractStore) -> Result<StatusQueryResult, String> {
    let source = ensure_main_source(brain)?;
    let status_markdown = brain.read_file("STATUS.md")?;
    if contains_home_path(&status_markdown) {
        return Err("STATUS.md on main contains a forbidden local home path".to_string());
    }
    let milestones = load_milestones(brain)?;
    Ok(StatusQueryResult {
        source,
        status_markdown,
        milestones,
    })
}

#[cfg(test)]
#[path = "indio_tests.rs"]
mod tests;
