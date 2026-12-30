//! Fail-closed Plane 1 schema and cross-reference validator for `indio` (zero regex deps).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::indio::{
    ContractSource, ContractStore, GlossaryContract, MilestoneContract, MilestoneStatus,
    SpecContract, SpecDelivery, TaskContract,
};
pub use crate::indio_validate_rules::{
    validate_glossary, validate_milestone, validate_spec, validate_task,
};
use serde::Serialize;
use std::collections::BTreeMap;

pub(crate) const VALID_REPOS: &[&str] = &[
    "lago",
    "quilombo",
    "chapeleira",
    "escarlate",
    "tempo",
    "capoeira",
    "paje",
];
const VALID_PREFIXES: &[&str] = &["LAG", "QUI", "CHA", "ESC", "TEM", "CAP", "PAJ"];
pub(crate) const VALID_MILESTONE_VERSIONS: &[&str] =
    &["alpha", "beta", "v0.1", "v0.2", "v0.3", "v0.4", "v1.0"];
pub(crate) const VALID_RISK_CLASSES: &[&str] = &["low", "medium", "high", "critical"];
pub(crate) const VALID_ANCHOR_KINDS: &[&str] = &[
    "function",
    "method",
    "struct",
    "trait",
    "enum",
    "module",
    "class",
    "interface",
    "const",
    "test",
    "schema",
    "config_key",
    "section",
    "file_new",
];
pub(crate) const VALID_VERIFY_LAYERS: &[&str] = &[
    "unit",
    "integration",
    "contract",
    "property",
    "mutation",
    "perf",
    "security",
    "ux",
    "e2e",
    "smoke",
    "acceptance",
    "formal",
    "docs",
    "ci",
    "trace",
    "sandbox",
    "judge",
    "schema",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationIssue {
    pub file: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationReport {
    pub sources: Vec<ContractSource>,
    pub checked_files: usize,
    pub milestones: usize,
    pub specs: usize,
    pub tasks: usize,
    pub glossaries: usize,
    pub issues: Vec<ValidationIssue>,
}

pub(crate) fn push_issue(
    issues: &mut Vec<ValidationIssue>,
    file: &str,
    path: &str,
    message: impl Into<String>,
) {
    issues.push(ValidationIssue {
        file: file.to_string(),
        path: path.to_string(),
        message: message.into(),
    });
}

/// Detect `:<digit>` or `#L<digit>` line-number references prohibited by AST-anchor rules.
pub fn contains_line_number_ref(value: &str) -> bool {
    let bytes = value.as_bytes();
    for idx in 0..bytes.len() {
        if bytes[idx] == b':' && bytes.get(idx + 1).is_some_and(u8::is_ascii_digit) {
            return true;
        }
        if bytes[idx] == b'#'
            && bytes.get(idx + 1) == Some(&b'L')
            && bytes.get(idx + 2).is_some_and(u8::is_ascii_digit)
        {
            return true;
        }
    }
    false
}

/// Detect local home path prefixes (`/Users/` or `/home/`) prohibited in Plane 1 artifacts.
pub fn contains_home_path(value: &str) -> bool {
    value.contains("/Users/") || value.contains("/home/")
}

pub(crate) fn is_valid_iso_date(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && [0, 1, 2, 3, 5, 6, 8, 9]
            .iter()
            .all(|&i| b[i].is_ascii_digit())
}

pub(crate) fn is_valid_milestone_id(value: &str) -> bool {
    let Some((prefix, rest)) = value.split_once("-M-") else {
        return false;
    };
    if !VALID_PREFIXES.contains(&prefix) {
        return false;
    }
    if matches!(rest, "ALPHA" | "BETA") {
        return true;
    }
    let Some(ver) = rest.strip_prefix('V') else {
        return false;
    };
    if let Some((maj, min)) = ver.split_once('.') {
        !maj.is_empty()
            && !min.is_empty()
            && maj.bytes().all(|b| b.is_ascii_digit())
            && min.bytes().all(|b| b.is_ascii_digit())
    } else {
        !ver.is_empty() && ver.bytes().all(|b| b.is_ascii_digit())
    }
}

pub(crate) fn is_valid_spec_id(value: &str) -> bool {
    let Some((prefix, num)) = value.split_once("-S-") else {
        return false;
    };
    VALID_PREFIXES.contains(&prefix) && num.len() == 3 && num.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn is_valid_task_id(value: &str) -> bool {
    let Some((prefix, rest)) = value.split_once("-T-") else {
        return false;
    };
    let Some((spec_num, task_num)) = rest.split_once('-') else {
        return false;
    };
    VALID_PREFIXES.contains(&prefix)
        && spec_num.len() == 3
        && task_num.len() == 2
        && spec_num.bytes().all(|b| b.is_ascii_digit())
        && task_num.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn is_valid_ac_id(value: &str) -> bool {
    let rest = value
        .strip_prefix("AC-")
        .or_else(|| value.strip_prefix("BC-"));
    rest.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn is_valid_ast_hash(value: &str) -> bool {
    (16..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn check_no_line_anchor(
    issues: &mut Vec<ValidationIssue>,
    file: &str,
    path: &str,
    value: &str,
) {
    if value.trim().is_empty() {
        push_issue(issues, file, path, "must be non-empty");
        return;
    }
    if contains_line_number_ref(value) {
        push_issue(
            issues,
            file,
            path,
            format!("forbidden line-number reference in '{value}'"),
        );
    }
    if contains_home_path(value) {
        push_issue(issues, file, path, "forbidden local home path");
    }
}

pub(crate) fn check_repo_rel_path(
    issues: &mut Vec<ValidationIssue>,
    file: &str,
    path: &str,
    value: &str,
) {
    if value.trim().is_empty() {
        push_issue(issues, file, path, "repo-relative path must be non-empty");
        return;
    }
    let bytes = value.as_bytes();
    let is_win_drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    if value.starts_with('/') || is_win_drive || value.contains("..") {
        push_issue(
            issues,
            file,
            path,
            format!("invalid repo-relative path '{value}'"),
        );
    }
    if contains_line_number_ref(value) {
        push_issue(
            issues,
            file,
            path,
            format!("forbidden line-number reference in '{value}'"),
        );
    }
    if contains_home_path(value) {
        push_issue(issues, file, path, "forbidden local home path");
    }
}

/// Contracts listed in `rel_dir`; `docs` itself lists every file so the glossary is found.
/// A directory that cannot be listed is an issue, never an empty result.
fn list_or_report(
    store: &dyn ContractStore,
    rel_dir: &str,
    label: &str,
    issues: &mut Vec<ValidationIssue>,
) -> Vec<String> {
    list_yaml(store, rel_dir).unwrap_or_else(|e| {
        push_issue(issues, &format!("{label}::{rel_dir}"), "$", e);
        Vec::new()
    })
}

fn list_yaml(store: &dyn ContractStore, rel_dir: &str) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = store
        .list_dir(rel_dir)?
        .into_iter()
        .filter(|p| p.ends_with(".yaml") || p.ends_with(".yml"))
        .collect();
    files.sort();
    Ok(files)
}

/// A listed contract that cannot be read is an issue, never a silent skip.
fn read_listed(
    store: &dyn ContractStore,
    path: &str,
    file: &str,
    issues: &mut Vec<ValidationIssue>,
) -> Option<String> {
    let raw = store
        .read_file(path)
        .map_err(|e| push_issue(issues, file, "$", e))
        .ok()?;
    // A syntax error is reported by the typed parse that follows.
    if let Ok(value) = yaml_serde::from_str::<yaml_serde::Value>(&raw) {
        check_string_scalars(issues, file, "$", &value);
    }
    Some(raw)
}

/// The schemas type every scalar as a string except these; YAML would coerce the rest silently.
const NON_STRING_KEYS: &[&str] = &["owner_only", "max_diff_lines"];

fn check_string_scalars(
    issues: &mut Vec<ValidationIssue>,
    file: &str,
    path: &str,
    value: &yaml_serde::Value,
) {
    use yaml_serde::Value;
    match value {
        Value::Mapping(map) => {
            for (key, item) in map {
                let key = key.as_str().unwrap_or_default();
                if !NON_STRING_KEYS.contains(&key) {
                    check_string_scalars(issues, file, &format!("{path}.{key}"), item);
                }
            }
        }
        Value::Sequence(items) => {
            for (idx, item) in items.iter().enumerate() {
                check_string_scalars(issues, file, &format!("{path}[{idx}]"), item);
            }
        }
        Value::Number(_) | Value::Bool(_) => push_issue(issues, file, path, "must be a string"),
        Value::Null => push_issue(issues, file, path, "must not be null"),
        _ => {}
    }
}

/// Validate one or more `ContractStore`s (`main` or a worktree), including cross-references.
pub fn validate_store(stores: &[&dyn ContractStore]) -> ValidationReport {
    let mut report = ValidationReport {
        sources: Vec::new(),
        checked_files: 0,
        milestones: 0,
        specs: 0,
        tasks: 0,
        glossaries: 0,
        issues: Vec::new(),
    };
    let mut milestones: BTreeMap<String, (String, MilestoneContract)> = BTreeMap::new();
    let mut specs: BTreeMap<String, (String, SpecContract)> = BTreeMap::new();
    let mut tasks: BTreeMap<String, (String, TaskContract)> = BTreeMap::new();

    for store in stores {
        let source = store.source();
        if source.git_ref != "main" && source.git_ref != "worktree" {
            push_issue(
                &mut report.issues,
                &source.repo,
                "$.git_ref",
                format!("expected 'main', got '{}'", source.git_ref),
            );
        }
        let label = source.repo.clone();
        report.sources.push(source);
        let has_glossary = list_or_report(*store, "docs", &label, &mut report.issues)
            .iter()
            .any(|p| p == "docs/glossary.yaml");
        let glossary = has_glossary.then(|| {
            let file = format!("{label}::docs/glossary.yaml");
            read_listed(*store, "docs/glossary.yaml", &file, &mut report.issues)
        });
        if let Some(Some(raw)) = glossary {
            let file = format!("{label}::docs/glossary.yaml");
            report.checked_files += 1;
            report.glossaries += 1;
            match yaml_serde::from_str::<GlossaryContract>(&raw) {
                Ok(g) => report.issues.extend(validate_glossary(&file, &g)),
                Err(e) => push_issue(
                    &mut report.issues,
                    &file,
                    "$",
                    format!("YAML parse error: {e}"),
                ),
            }
        }
        for path in list_or_report(*store, "docs/milestones", &label, &mut report.issues) {
            let file = format!("{label}::{path}");
            report.checked_files += 1;
            let Some(raw) = read_listed(*store, &path, &file, &mut report.issues) else {
                continue;
            };
            match yaml_serde::from_str::<MilestoneContract>(&raw) {
                Ok(m) => {
                    report.issues.extend(validate_milestone(&file, &m));
                    if milestones.contains_key(&m.id) {
                        push_issue(
                            &mut report.issues,
                            &file,
                            "$.id",
                            format!("duplicate milestone id '{}'", m.id),
                        );
                    } else {
                        milestones.insert(m.id.clone(), (file, m));
                    }
                }
                Err(e) => push_issue(
                    &mut report.issues,
                    &file,
                    "$",
                    format!("YAML parse error: {e}"),
                ),
            }
        }
        for path in list_or_report(*store, "docs/specs", &label, &mut report.issues) {
            let file = format!("{label}::{path}");
            report.checked_files += 1;
            let Some(raw) = read_listed(*store, &path, &file, &mut report.issues) else {
                continue;
            };
            match yaml_serde::from_str::<SpecContract>(&raw) {
                Ok(s) => {
                    report.issues.extend(validate_spec(&file, &s));
                    if specs.contains_key(&s.id) {
                        push_issue(
                            &mut report.issues,
                            &file,
                            "$.id",
                            format!("duplicate spec id '{}'", s.id),
                        );
                    } else {
                        specs.insert(s.id.clone(), (file, s));
                    }
                }
                Err(e) => push_issue(
                    &mut report.issues,
                    &file,
                    "$",
                    format!("YAML parse error: {e}"),
                ),
            }
        }
        for path in list_or_report(*store, "docs/tasks", &label, &mut report.issues) {
            let file = format!("{label}::{path}");
            report.checked_files += 1;
            let Some(raw) = read_listed(*store, &path, &file, &mut report.issues) else {
                continue;
            };
            match yaml_serde::from_str::<TaskContract>(&raw) {
                Ok(t) => {
                    report.issues.extend(validate_task(&file, &t));
                    if tasks.contains_key(&t.id) {
                        push_issue(
                            &mut report.issues,
                            &file,
                            "$.id",
                            format!("duplicate task id '{}'", t.id),
                        );
                    } else {
                        tasks.insert(t.id.clone(), (file, t));
                    }
                }
                Err(e) => push_issue(
                    &mut report.issues,
                    &file,
                    "$",
                    format!("YAML parse error: {e}"),
                ),
            }
        }
    }

    report.milestones = milestones.len();
    report.specs = specs.len();
    report.tasks = tasks.len();
    check_cross_refs(&milestones, &specs, &tasks, &mut report.issues);
    report
}

fn check_cross_refs(
    milestones: &BTreeMap<String, (String, MilestoneContract)>,
    specs: &BTreeMap<String, (String, SpecContract)>,
    tasks: &BTreeMap<String, (String, TaskContract)>,
    issues: &mut Vec<ValidationIssue>,
) {
    for (mid, (file, m)) in milestones {
        for sid in &m.specs {
            match specs.get(sid) {
                None => push_issue(
                    issues,
                    file,
                    "$.specs",
                    format!("milestone '{mid}' references missing spec '{sid}'"),
                ),
                Some((_, s))
                    if m.status == MilestoneStatus::Done
                        && s.delivery != SpecDelivery::Verified =>
                {
                    push_issue(
                        issues,
                        file,
                        "$.status",
                        format!("done milestone '{mid}' references unverified spec '{sid}'"),
                    );
                }
                Some(_) => {}
            }
        }
    }
    for (sid, (file, s)) in specs {
        if !milestones.contains_key(&s.milestone) {
            push_issue(
                issues,
                file,
                "$.milestone",
                format!(
                    "spec '{sid}' references missing milestone '{}'",
                    s.milestone
                ),
            );
        }
        for tid in &s.tasks {
            if !tasks.contains_key(tid) {
                push_issue(
                    issues,
                    file,
                    "$.tasks",
                    format!("spec '{sid}' references missing task '{tid}'"),
                );
            }
        }
    }
    for (tid, (file, t)) in tasks {
        match specs.get(&t.spec) {
            None => push_issue(
                issues,
                file,
                "$.spec",
                format!("task '{tid}' references missing spec '{}'", t.spec),
            ),
            Some((_, s)) => {
                if !s.tasks.contains(tid) {
                    push_issue(
                        issues,
                        file,
                        "$.spec",
                        format!("spec '{}' does not list task '{tid}'", s.id),
                    );
                }
                for ac in &t.acs {
                    if !s.acs.iter().any(|item| &item.id == ac) {
                        push_issue(
                            issues,
                            file,
                            "$.acs",
                            format!("task '{tid}' references undeclared AC '{ac}' on '{}'", s.id),
                        );
                    }
                }
            }
        }
    }
}
