//! Deterministic `indio` CLI reading strictly from `main` behind `ContractStore`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::cli::{IndioAction, IndioArgs};
use hkit_core::indio::{
    list_specs, list_tasks, query_glossary, query_review, query_spec, query_status, query_task,
    ContractSource, ContractStore,
};
use hkit_core::indio_validate::validate_store;
use hkit_core::knowledge::{parse_pack, verify_sources, KnowledgePack, PackScope};
use hkit_core::{is_valid_brain_repo, OutputMode};
use serde_json::Value;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn check_rel_path(rel_path: &str) -> Result<String, String> {
    let trimmed = rel_path.trim().trim_start_matches("./");
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.contains("..") {
        return Err(format!("refusing unsafe contract path: {rel_path}"));
    }
    Ok(trimmed.to_string())
}

fn run_git(repo_dir: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .output()
        .map_err(|e| format!("failed to execute git: {e}"))
}

fn resolve_main_sha(repo_dir: &Path) -> Result<String, String> {
    for candidate in ["refs/heads/main", "refs/remotes/origin/main"] {
        let out = run_git(repo_dir, &["rev-parse", "--verify", "--quiet", candidate])?;
        if out.status.success() {
            let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if sha.len() >= 7 {
                return Ok(sha);
            }
        }
    }
    Err(format!(
        "cannot resolve 'main' branch in {} (indio never reads HEAD or working tree)",
        repo_dir.display()
    ))
}

/// Read-only `ContractStore` adapter bound strictly to a git repo's `main` commit.
#[derive(Debug, Clone)]
pub(crate) struct GitMainContractStore {
    repo_dir: PathBuf,
    source: ContractSource,
}

impl GitMainContractStore {
    pub(crate) fn open(repo_dir: &Path, repo_label: &str) -> Result<Self, String> {
        let commit_sha = resolve_main_sha(repo_dir)?;
        Ok(Self {
            repo_dir: repo_dir.to_path_buf(),
            source: ContractSource {
                repo: repo_label.to_string(),
                git_ref: "main".to_string(),
                commit_sha,
                adapter: "git-main".to_string(),
            },
        })
    }
}

impl ContractStore for GitMainContractStore {
    fn source(&self) -> ContractSource {
        self.source.clone()
    }

    fn read_file(&self, rel_path: &str) -> Result<String, String> {
        let safe = check_rel_path(rel_path)?;
        let spec = format!("{}:{safe}", self.source.commit_sha);
        let out = run_git(&self.repo_dir, &["show", &spec])?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("{}@main missing '{safe}': {err}", self.source.repo));
        }
        String::from_utf8(out.stdout).map_err(|e| format!("non-UTF8 file '{safe}': {e}"))
    }

    fn list_dir(&self, rel_dir: &str) -> Result<Vec<String>, String> {
        let safe = check_rel_path(rel_dir)?;
        let out = run_git(
            &self.repo_dir,
            &[
                "ls-tree",
                "-r",
                "--name-only",
                &self.source.commit_sha,
                "--",
                &safe,
            ],
        )?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("git ls-tree failed for '{safe}': {err}"));
        }
        let mut entries: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        entries.sort();
        Ok(entries)
    }
}

/// Read-only `ContractStore` over the files of a checkout, for CI on the code under review.
/// Lists a directory's own files only and refuses anything that resolves outside the checkout.
#[derive(Debug, Clone)]
pub(crate) struct WorktreeContractStore {
    root: PathBuf,
    source: ContractSource,
}

impl WorktreeContractStore {
    pub(crate) fn open(dir: &Path) -> Result<Self, String> {
        let root = dir
            .canonicalize()
            .map_err(|e| format!("cannot open {}: {e}", dir.display()))?;
        if !root.join("docs").is_dir() {
            return Err(format!("{} has no docs/ directory", dir.display()));
        }
        Ok(Self {
            source: ContractSource {
                repo: crate::run_record::resolve_repo_name(&root),
                git_ref: "worktree".to_string(),
                commit_sha: String::new(),
                adapter: "worktree".to_string(),
            },
            root,
        })
    }

    fn resolve(&self, rel_path: &str) -> Result<PathBuf, String> {
        let safe = check_rel_path(rel_path)?;
        let full = self
            .root
            .join(&safe)
            .canonicalize()
            .map_err(|e| format!("cannot read '{safe}': {e}"))?;
        if !full.starts_with(&self.root) {
            return Err(format!("'{safe}' resolves outside the checkout"));
        }
        Ok(full)
    }
}

impl ContractStore for WorktreeContractStore {
    fn source(&self) -> ContractSource {
        self.source.clone()
    }

    fn read_file(&self, rel_path: &str) -> Result<String, String> {
        std::fs::read_to_string(self.resolve(rel_path)?)
            .map_err(|e| format!("cannot read '{rel_path}': {e}"))
    }

    fn list_dir(&self, rel_dir: &str) -> Result<Vec<String>, String> {
        let safe = check_rel_path(rel_dir)?;
        // Absent is empty; anything else that is not a readable directory is an error.
        if self.root.join(&safe).symlink_metadata().is_err() {
            return Ok(Vec::new());
        }
        let entries = std::fs::read_dir(self.resolve(&safe)?)
            .map_err(|e| format!("cannot list '{safe}': {e}"))?;
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot list '{safe}': {e}"))?;
            names.push(format!("{safe}/{}", entry.file_name().to_string_lossy()));
        }
        names.sort();
        Ok(names)
    }
}

/// Read-only `ContractStore` fallback using `gh api` against GitHub `main`.
#[derive(Debug, Clone)]
pub(crate) struct GitHubMainContractStore {
    repo_slug: String,
    source: ContractSource,
}

impl GitHubMainContractStore {
    pub(crate) fn open(repo_slug: &str) -> Result<Self, String> {
        if !is_valid_brain_repo(repo_slug) {
            return Err(format!("invalid GitHub brain repo slug: {repo_slug}"));
        }
        let endpoint = format!("repos/{repo_slug}/commits/main");
        let out = Command::new("gh")
            .args(["api", &endpoint, "--jq", ".sha"])
            .output()
            .map_err(|e| format!("failed to execute gh api: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("gh api failed resolving {repo_slug}@main: {err}"));
        }
        let commit_sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if commit_sha.len() < 7 {
            return Err(format!(
                "unexpected commit SHA from {endpoint}: {commit_sha}"
            ));
        }
        Ok(Self {
            repo_slug: repo_slug.to_string(),
            source: ContractSource {
                repo: repo_slug.to_string(),
                git_ref: "main".to_string(),
                commit_sha,
                adapter: "github-main".to_string(),
            },
        })
    }
}

impl ContractStore for GitHubMainContractStore {
    fn source(&self) -> ContractSource {
        self.source.clone()
    }

    fn read_file(&self, rel_path: &str) -> Result<String, String> {
        let safe = check_rel_path(rel_path)?;
        let endpoint = format!(
            "repos/{}/contents/{safe}?ref={}",
            self.repo_slug, self.source.commit_sha
        );
        let out = Command::new("gh")
            .args([
                "api",
                "--header",
                "Accept: application/vnd.github.raw+json",
                &endpoint,
            ])
            .output()
            .map_err(|e| format!("failed to execute gh api: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("{}@main missing '{safe}': {err}", self.repo_slug));
        }
        String::from_utf8(out.stdout).map_err(|e| format!("non-UTF8 response for '{safe}': {e}"))
    }

    fn list_dir(&self, rel_dir: &str) -> Result<Vec<String>, String> {
        let safe = check_rel_path(rel_dir)?;
        let prefix = format!("{safe}/");
        let endpoint = format!(
            "repos/{}/git/trees/{}?recursive=1",
            self.repo_slug, self.source.commit_sha
        );
        let out = Command::new("gh")
            .args(["api", &endpoint])
            .output()
            .map_err(|e| format!("failed to execute gh api: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("gh api tree failed for {}: {err}", self.repo_slug));
        }
        let parsed: Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("invalid JSON tree response: {e}"))?;
        let mut entries = Vec::new();
        if let Some(items) = parsed.get("tree").and_then(Value::as_array) {
            for item in items {
                let kind = item.get("type").and_then(Value::as_str);
                let path = item.get("path").and_then(Value::as_str);
                if let (Some("blob"), Some(p)) = (kind, path) {
                    if p.starts_with(&prefix) {
                        entries.push(p.to_string());
                    }
                }
            }
        }
        entries.sort();
        Ok(entries)
    }
}

fn dir_label(dir: &Path) -> String {
    dir.canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "local".to_string())
}

fn sibling_brain_dir(repo_root: &Path, slug: &str) -> Option<PathBuf> {
    let name = slug.split('/').nth(1)?;
    let candidate = repo_root.parent()?.join(name);
    candidate.join(".git").exists().then_some(candidate)
}

fn open_slug_store(
    repo_root: &Path,
    slug: &str,
) -> Result<(Box<dyn ContractStore>, Option<PathBuf>), String> {
    if !is_valid_brain_repo(slug) {
        return Err(format!(
            "invalid brain repo slug '{slug}' (expected owner/repo)"
        ));
    }
    if let Some(sibling) = sibling_brain_dir(repo_root, slug) {
        let store = GitMainContractStore::open(&sibling, slug)?;
        return Ok((Box::new(store), Some(sibling)));
    }
    let store = GitHubMainContractStore::open(slug)?;
    Ok((Box::new(store), None))
}

fn resolve_brain_store(
    args: &IndioArgs,
    repo_root: &Path,
) -> Result<(Box<dyn ContractStore>, Option<PathBuf>), String> {
    if let Some(arg) = &args.brain {
        let path = Path::new(arg);
        if path.is_dir() {
            let store = GitMainContractStore::open(path, &dir_label(path))?;
            return Ok((Box::new(store), path.canonicalize().ok()));
        }
        return open_slug_store(repo_root, arg);
    }
    if let Ok(env_dir) = env::var("HKIT_BRAIN_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            let store = GitMainContractStore::open(&path, &dir_label(&path))?;
            return Ok((Box::new(store), path.canonicalize().ok()));
        }
    }
    if let Some(cfg) = crate::config::load_harness_config(repo_root)? {
        if let Some(brain) = cfg.brain {
            if brain.git_ref != "main" {
                return Err(format!("brain.ref '{}' must be 'main'", brain.git_ref));
            }
            return open_slug_store(repo_root, &brain.repo);
        }
    }
    Err("no brain repo configured; add brain.repo to .harness/config.yaml or pass --brain".into())
}

fn resolve_repo_store(
    args: &IndioArgs,
    repo_root: &Path,
    brain_dir: Option<&Path>,
) -> Option<GitMainContractStore> {
    if args.brain_only {
        return None;
    }
    let canon_repo = repo_root.canonicalize().ok()?;
    if let Some(bd) = brain_dir {
        if bd.canonicalize().ok().as_deref() == Some(canon_repo.as_path()) {
            return None;
        }
    }
    GitMainContractStore::open(&canon_repo, &dir_label(&canon_repo)).ok()
}

fn short_sha(sha: &str) -> &str {
    if sha.len() > 7 {
        &sha[..7]
    } else {
        sha
    }
}

fn emit_json<T: serde::Serialize>(value: &T) -> u8 {
    match serde_json::to_string_pretty(value) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("FAIL [HG-INDIO] JSON serialization error: {e}");
            2
        }
    }
}

fn print_source(source: &ContractSource) {
    println!(
        "source: {}@{} ({}, {})",
        source.repo,
        source.git_ref,
        short_sha(&source.commit_sha),
        source.adapter
    );
}

fn dispatch(
    action: IndioAction,
    brain: &dyn ContractStore,
    repo_store: Option<&dyn ContractStore>,
    as_json: bool,
) -> Result<u8, String> {
    match action {
        IndioAction::Spec { id: None } => {
            let items = list_specs(brain, repo_store)?;
            if as_json {
                return Ok(emit_json(&items));
            }
            for item in items {
                println!(
                    "{} [{}] ({:?}) {}",
                    item.id, item.milestone, item.delivery, item.title
                );
            }
            Ok(0)
        }
        IndioAction::Spec { id: Some(id) } => {
            let res = query_spec(brain, repo_store, &id)?;
            if as_json {
                return Ok(emit_json(&res));
            }
            print_source(&res.source);
            println!("{} — {}", res.spec.id, res.spec.title);
            println!("why: {}", res.spec.why);
            if !res.matched_glossary.is_empty() {
                let terms: Vec<&str> = res
                    .matched_glossary
                    .iter()
                    .map(|t| t.term.as_str())
                    .collect();
                println!("glossary: {}", terms.join(", "));
            }
            Ok(0)
        }
        IndioAction::Task { id: None } => {
            let items = list_tasks(brain, repo_store)?;
            if as_json {
                return Ok(emit_json(&items));
            }
            for item in items {
                println!("{} ({}) {}", item.id, item.spec, item.title);
            }
            Ok(0)
        }
        IndioAction::Task { id: Some(id) } => {
            let res = query_task(brain, repo_store, &id)?;
            if as_json {
                return Ok(emit_json(&res));
            }
            print_source(&res.source);
            println!("{} ({}) — {}", res.task.id, res.task.spec, res.task.title);
            println!("done_when: {}", res.task.done_when);
            Ok(0)
        }
        IndioAction::Glossary { term, match_text } => {
            let res = query_glossary(brain, term.as_deref(), match_text.as_deref())?;
            if as_json {
                return Ok(emit_json(&res));
            }
            print_source(&res.source);
            for entry in res.terms {
                println!("- {}: {}", entry.term, entry.definition);
            }
            Ok(0)
        }
        IndioAction::Review => {
            let res = query_review(brain)?;
            if as_json {
                return Ok(emit_json(&res));
            }
            print_source(&res.source);
            print!("{}", res.policy_markdown);
            Ok(0)
        }
        IndioAction::Status => {
            let res = query_status(brain)?;
            if as_json {
                return Ok(emit_json(&res));
            }
            print_source(&res.source);
            print!("{}", res.status_markdown);
            Ok(0)
        }
        IndioAction::Validate { .. } => {
            let mut stores: Vec<&dyn ContractStore> = vec![brain];
            if let Some(rs) = repo_store {
                stores.push(rs);
            }
            report_validation(&stores, as_json)
        }
        IndioAction::Knowledge { .. } => Err("knowledge packs do not use the brain".into()),
    }
}

fn report_validation(stores: &[&dyn ContractStore], as_json: bool) -> Result<u8, String> {
    let report = validate_store(stores);
    if as_json {
        let code = emit_json(&report);
        return Ok(if report.issues.is_empty() { code } else { 2 });
    }
    for issue in &report.issues {
        eprintln!("FAIL {} [{}]: {}", issue.file, issue.path, issue.message);
    }
    if !report.issues.is_empty() {
        eprintln!(
            "indio validate FAILED: {} issue(s) across {} file(s)",
            report.issues.len(),
            report.checked_files
        );
        return Ok(2);
    }
    println!(
        "OK indio validate: {} file(s) ({} milestones, {} specs, {} tasks, {} glossaries) passed.",
        report.checked_files, report.milestones, report.specs, report.tasks, report.glossaries
    );
    Ok(0)
}

fn run_worktree_validate(dirs: &[PathBuf], as_json: bool) -> u8 {
    let result = dirs
        .iter()
        .map(|dir| WorktreeContractStore::open(dir))
        .collect::<Result<Vec<_>, _>>()
        .and_then(|stores| {
            let refs: Vec<&dyn ContractStore> =
                stores.iter().map(|s| s as &dyn ContractStore).collect();
            report_validation(&refs, as_json)
        });
    result.unwrap_or_else(|err| {
        eprintln!("FAIL [HG-INDIO] {err}");
        2
    })
}

/// Read a pack and verify its sources against `main` of the repo it was built from.
/// The pack file itself is never written.
fn load_knowledge(
    repo_root: &Path,
    pack_path: &Path,
    slice_id: Option<&str>,
) -> Result<KnowledgePack, String> {
    let json = std::fs::read_to_string(pack_path)
        .map_err(|e| format!("cannot read knowledge pack: {e}"))?;
    let pack = parse_pack(&json, chrono::Utc::now(), slice_id)?;
    let local = crate::config::load_harness_config(repo_root)?
        .map_or_else(|| dir_label(repo_root), |cfg| cfg.project_name);
    let name = pack.repo.rsplit('/').next().unwrap_or_default();
    let source_dir = if name == local {
        repo_root.to_path_buf()
    } else if pack.scope == PackScope::Global {
        sibling_brain_dir(repo_root, &format!("Xbuka/{name}"))
            .ok_or_else(|| format!("no sibling checkout for pack repo '{}'", pack.repo))?
    } else {
        return Err(format!(
            "pack is scoped to '{}', not to this repo '{local}'",
            pack.repo
        ));
    };
    let store = GitMainContractStore::open(&source_dir, name)?;
    verify_sources(&pack, |path| store.read_file(path))?;
    Ok(pack)
}

fn run_knowledge(repo_root: &Path, pack_path: &Path, slice_id: Option<&str>, as_json: bool) -> u8 {
    match load_knowledge(repo_root, pack_path, slice_id) {
        Ok(pack) if as_json => emit_json(&pack),
        Ok(pack) => {
            println!("pack: {} ({})", pack.pack_id, pack.generated_at);
            for source in &pack.sources {
                for entry in &source.entries {
                    println!("\n--- {} [{}]\n{}", source.path, entry.title, entry.content);
                }
            }
            0
        }
        Err(err) => {
            eprintln!("FAIL [HG-INDIO] {err}");
            2
        }
    }
}

/// Entrypoint for `hkit indio ...`.
pub(crate) fn run_indio(args: IndioArgs, mode: OutputMode) -> u8 {
    let repo_root = crate::cli::repo_root(&args.repo);
    let as_json = args.json || mode == OutputMode::Json;
    if let IndioAction::Knowledge { pack, slice_id } = &args.action {
        return run_knowledge(&repo_root, pack, slice_id.as_deref(), as_json);
    }
    if let IndioAction::Validate { worktree } = &args.action {
        if !worktree.is_empty() {
            return run_worktree_validate(worktree, as_json);
        }
    }
    let (brain, brain_dir) = match resolve_brain_store(&args, &repo_root) {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("FAIL [HG-INDIO] {err}");
            return 2;
        }
    };
    let repo_store = resolve_repo_store(&args, &repo_root, brain_dir.as_deref());
    let repo_ref = repo_store.as_ref().map(|s| s as &dyn ContractStore);
    match dispatch(args.action, brain.as_ref(), repo_ref, as_json) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("FAIL [HG-INDIO] {err}");
            2
        }
    }
}

#[cfg(test)]
#[path = "indio_tests.rs"]
mod tests;
