//! Per-document Plane 1 schema validators for `indio` (kept separate to stay well under file budget).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::indio::{AstAnchor, GlossaryContract, MilestoneContract, SpecContract, TaskContract};
use crate::indio_validate::{
    check_no_line_anchor, check_repo_rel_path, is_valid_ac_id, is_valid_ast_hash,
    is_valid_iso_date, is_valid_milestone_id, is_valid_spec_id, is_valid_task_id, push_issue,
    ValidationIssue, VALID_ANCHOR_KINDS, VALID_MILESTONE_VERSIONS, VALID_REPOS, VALID_RISK_CLASSES,
    VALID_VERIFY_LAYERS,
};
use std::collections::BTreeSet;

fn check_anchor(issues: &mut Vec<ValidationIssue>, file: &str, path: &str, anchor: &AstAnchor) {
    if let Some(repo) = &anchor.repo {
        if !VALID_REPOS.contains(&repo.as_str()) {
            push_issue(
                issues,
                file,
                &format!("{path}.repo"),
                format!("unknown repo '{repo}'"),
            );
        }
    }
    check_repo_rel_path(issues, file, &format!("{path}.path"), &anchor.path);
    check_no_line_anchor(issues, file, &format!("{path}.symbol"), &anchor.symbol);
    if !VALID_ANCHOR_KINDS.contains(&anchor.kind.as_str()) {
        push_issue(
            issues,
            file,
            &format!("{path}.kind"),
            format!("invalid anchor kind '{}'", anchor.kind),
        );
    }
    if let Some(hash) = &anchor.ast_hash {
        if !is_valid_ast_hash(hash) {
            push_issue(
                issues,
                file,
                &format!("{path}.ast_hash"),
                "ast_hash must be 16..=64 lowercase hex chars",
            );
        }
    }
}

pub fn validate_milestone(file: &str, m: &MilestoneContract) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if m.schema_version != "milestone/1" {
        push_issue(
            &mut issues,
            file,
            "$.schema_version",
            "expected 'milestone/1'",
        );
    }
    if !is_valid_milestone_id(&m.id) {
        push_issue(
            &mut issues,
            file,
            "$.id",
            format!("invalid milestone id '{}'", m.id),
        );
    }
    if !VALID_MILESTONE_VERSIONS.contains(&m.version.as_str()) {
        push_issue(
            &mut issues,
            file,
            "$.version",
            format!("invalid milestone version '{}'", m.version),
        );
    }
    if !matches!(m.kind.as_str(), "capacity" | "improvement") {
        push_issue(
            &mut issues,
            file,
            "$.kind",
            format!("invalid kind '{}'", m.kind),
        );
    }
    if !VALID_REPOS.contains(&m.repo.as_str()) {
        push_issue(
            &mut issues,
            file,
            "$.repo",
            format!("unknown repo '{}'", m.repo),
        );
    }
    if !matches!(m.scope.as_str(), "global" | "repo") {
        push_issue(
            &mut issues,
            file,
            "$.scope",
            format!("invalid scope '{}'", m.scope),
        );
    }
    if let Some(parent) = &m.parent_milestone {
        if !is_valid_milestone_id(parent) {
            push_issue(
                &mut issues,
                file,
                "$.parent_milestone",
                format!("invalid milestone id '{parent}'"),
            );
        }
    }
    check_no_line_anchor(&mut issues, file, "$.title", &m.title);
    check_no_line_anchor(&mut issues, file, "$.objective", &m.objective);
    if m.in_scope.is_empty() || m.out_of_scope.is_empty() || m.exit_criteria.is_empty() {
        push_issue(
            &mut issues,
            file,
            "$",
            "in_scope, out_of_scope, and exit_criteria must be non-empty",
        );
    }
    for (idx, item) in m.in_scope.iter().enumerate() {
        check_no_line_anchor(&mut issues, file, &format!("$.in_scope[{idx}]"), item);
    }
    for (idx, item) in m.out_of_scope.iter().enumerate() {
        check_no_line_anchor(&mut issues, file, &format!("$.out_of_scope[{idx}]"), item);
    }
    for (idx, ec) in m.exit_criteria.iter().enumerate() {
        if !ec
            .id
            .strip_prefix("EC-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            push_issue(
                &mut issues,
                file,
                &format!("$.exit_criteria[{idx}].id"),
                format!("invalid EC id '{}'", ec.id),
            );
        }
        check_no_line_anchor(
            &mut issues,
            file,
            &format!("$.exit_criteria[{idx}].statement"),
            &ec.statement,
        );
        check_no_line_anchor(
            &mut issues,
            file,
            &format!("$.exit_criteria[{idx}].metric"),
            &ec.metric,
        );
        check_no_line_anchor(
            &mut issues,
            file,
            &format!("$.exit_criteria[{idx}].threshold"),
            &ec.threshold,
        );
        check_no_line_anchor(
            &mut issues,
            file,
            &format!("$.exit_criteria[{idx}].proof"),
            &ec.proof,
        );
    }
    check_no_line_anchor(
        &mut issues,
        file,
        "$.nfr_tradeoffs.mitigation",
        &m.nfr_tradeoffs.mitigation,
    );
    for (idx, id) in m.depends_on.iter().enumerate() {
        if !is_valid_milestone_id(id) {
            let p = format!("$.depends_on[{idx}]");
            push_issue(
                &mut issues,
                file,
                &p,
                format!("invalid milestone id '{id}'"),
            );
        }
    }
    let mut seen_repos = BTreeSet::new();
    for (idx, repo) in m.active_repos.iter().flatten().enumerate() {
        if !VALID_REPOS.contains(&repo.as_str()) || !seen_repos.insert(repo) {
            let p = format!("$.active_repos[{idx}]");
            push_issue(
                &mut issues,
                file,
                &p,
                format!("unknown or repeated repo '{repo}'"),
            );
        }
    }
    if m.nfr_tradeoffs.improves.is_empty() {
        push_issue(
            &mut issues,
            file,
            "$.nfr_tradeoffs.improves",
            "must be non-empty",
        );
    }
    for (name, items) in [
        ("nfr_tradeoffs.improves", Some(&m.nfr_tradeoffs.improves)),
        ("nfr_tradeoffs.degrades", Some(&m.nfr_tradeoffs.degrades)),
        ("related", m.related.as_ref()),
    ] {
        for (idx, item) in items.into_iter().flatten().enumerate() {
            check_no_line_anchor(&mut issues, file, &format!("$.{name}[{idx}]"), item);
        }
    }
    if !is_valid_iso_date(&m.updated) {
        push_issue(
            &mut issues,
            file,
            "$.updated",
            format!("invalid ISO date '{}'", m.updated),
        );
    }
    issues
}

pub fn validate_spec(file: &str, s: &SpecContract) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if s.schema_version != "spec/1" {
        push_issue(&mut issues, file, "$.schema_version", "expected 'spec/1'");
    }
    if !is_valid_spec_id(&s.id) {
        push_issue(
            &mut issues,
            file,
            "$.id",
            format!("invalid spec id '{}'", s.id),
        );
    }
    if !VALID_REPOS.contains(&s.repo.as_str()) {
        push_issue(
            &mut issues,
            file,
            "$.repo",
            format!("unknown repo '{}'", s.repo),
        );
    }
    if s.app.as_deref().is_some_and(|app| app.is_empty()) {
        push_issue(&mut issues, file, "$.app", "must be non-empty");
    }
    if !is_valid_milestone_id(&s.milestone) {
        push_issue(
            &mut issues,
            file,
            "$.milestone",
            format!("invalid milestone id '{}'", s.milestone),
        );
    }
    if !VALID_RISK_CLASSES.contains(&s.risk_class.as_str()) {
        push_issue(
            &mut issues,
            file,
            "$.risk_class",
            format!("invalid risk_class '{}'", s.risk_class),
        );
    }
    check_no_line_anchor(&mut issues, file, "$.title", &s.title);
    check_no_line_anchor(&mut issues, file, "$.why", &s.why);
    if s.in_scope.is_empty()
        || s.out_of_scope.is_empty()
        || s.anchors.is_empty()
        || s.acs.is_empty()
    {
        push_issue(
            &mut issues,
            file,
            "$",
            "in_scope, out_of_scope, anchors, and acs must be non-empty",
        );
    }
    for (idx, item) in s.in_scope.iter().enumerate() {
        check_no_line_anchor(&mut issues, file, &format!("$.in_scope[{idx}]"), item);
    }
    for (idx, item) in s.out_of_scope.iter().enumerate() {
        check_no_line_anchor(&mut issues, file, &format!("$.out_of_scope[{idx}]"), item);
    }
    for (idx, anchor) in s.anchors.iter().enumerate() {
        check_anchor(&mut issues, file, &format!("$.anchors[{idx}]"), anchor);
    }
    for (idx, id) in s.depends_on.iter().enumerate() {
        if !is_valid_spec_id(id) {
            let p = format!("$.depends_on[{idx}]");
            push_issue(&mut issues, file, &p, format!("invalid spec id '{id}'"));
        }
    }
    for (idx, diagram) in s.diagrams.iter().flatten().enumerate() {
        let p = format!("$.diagrams[{idx}]");
        check_no_line_anchor(&mut issues, file, &format!("{p}.title"), &diagram.title);
        if diagram.mermaid.is_empty() {
            push_issue(
                &mut issues,
                file,
                &format!("{p}.mermaid"),
                "must be non-empty",
            );
        }
    }
    let mut seen_layers = BTreeSet::new();
    if s.verify_layers.is_empty() {
        push_issue(&mut issues, file, "$.verify_layers", "must be non-empty");
    }
    for (idx, layer) in s.verify_layers.iter().enumerate() {
        if !VALID_VERIFY_LAYERS.contains(&layer.as_str()) {
            push_issue(
                &mut issues,
                file,
                &format!("$.verify_layers[{idx}]"),
                format!("invalid verify layer '{layer}'"),
            );
        }
        if !seen_layers.insert(layer.as_str()) {
            push_issue(
                &mut issues,
                file,
                &format!("$.verify_layers[{idx}]"),
                format!("duplicate verify layer '{layer}'"),
            );
        }
    }
    for (idx, ac) in s.acs.iter().enumerate() {
        let p = format!("$.acs[{idx}]");
        if !is_valid_ac_id(&ac.id) {
            push_issue(
                &mut issues,
                file,
                &format!("{p}.id"),
                format!("invalid AC id '{}'", ac.id),
            );
        }
        if !VALID_VERIFY_LAYERS.contains(&ac.layer.as_str()) {
            push_issue(
                &mut issues,
                file,
                &format!("{p}.layer"),
                format!("invalid AC layer '{}'", ac.layer),
            );
        }
        check_no_line_anchor(&mut issues, file, &format!("{p}.statement"), &ac.statement);
        check_no_line_anchor(&mut issues, file, &format!("{p}.oracle"), &ac.oracle);
        check_no_line_anchor(&mut issues, file, &format!("{p}.recipe"), &ac.recipe);
        check_no_line_anchor(&mut issues, file, &format!("{p}.threshold"), &ac.threshold);
    }
    if !is_valid_iso_date(&s.updated) {
        push_issue(
            &mut issues,
            file,
            "$.updated",
            format!("invalid ISO date '{}'", s.updated),
        );
    }
    issues
}

pub fn validate_task(file: &str, t: &TaskContract) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if t.schema_version != "task/1" {
        push_issue(&mut issues, file, "$.schema_version", "expected 'task/1'");
    }
    if !is_valid_task_id(&t.id) {
        push_issue(
            &mut issues,
            file,
            "$.id",
            format!("invalid task id '{}'", t.id),
        );
    }
    if !is_valid_spec_id(&t.spec) {
        push_issue(
            &mut issues,
            file,
            "$.spec",
            format!("invalid spec id '{}'", t.spec),
        );
    }
    if !is_valid_milestone_id(&t.milestone) {
        push_issue(
            &mut issues,
            file,
            "$.milestone",
            format!("invalid milestone id '{}'", t.milestone),
        );
    }
    if !VALID_REPOS.contains(&t.repo.as_str()) {
        push_issue(
            &mut issues,
            file,
            "$.repo",
            format!("unknown repo '{}'", t.repo),
        );
    }
    check_no_line_anchor(&mut issues, file, "$.title", &t.title);
    check_no_line_anchor(&mut issues, file, "$.objective", &t.objective);
    check_no_line_anchor(&mut issues, file, "$.done_when", &t.done_when);
    if t.acs.is_empty()
        || t.anchors.is_empty()
        || t.touch.is_empty()
        || t.verify_commands.is_empty()
    {
        push_issue(
            &mut issues,
            file,
            "$",
            "acs, anchors, touch, and verify_commands must be non-empty",
        );
    }
    for (idx, ac) in t.acs.iter().enumerate() {
        if !is_valid_ac_id(ac) {
            push_issue(
                &mut issues,
                file,
                &format!("$.acs[{idx}]"),
                format!("invalid AC id '{ac}'"),
            );
        }
    }
    for (idx, anchor) in t.anchors.iter().enumerate() {
        check_anchor(&mut issues, file, &format!("$.anchors[{idx}]"), anchor);
    }
    for (idx, rel) in t.touch.iter().chain(t.tests_frozen.iter()).enumerate() {
        check_repo_rel_path(&mut issues, file, &format!("$.paths[{idx}]"), rel);
    }
    for (idx, cmd) in t.verify_commands.iter().enumerate() {
        check_no_line_anchor(&mut issues, file, &format!("$.verify_commands[{idx}]"), cmd);
    }
    if !(1..=750).contains(&t.max_diff_lines) {
        push_issue(
            &mut issues,
            file,
            "$.max_diff_lines",
            "max_diff_lines must be in 1..=750",
        );
    }
    if !is_valid_iso_date(&t.updated) {
        push_issue(
            &mut issues,
            file,
            "$.updated",
            format!("invalid ISO date '{}'", t.updated),
        );
    }
    issues
}

pub fn validate_glossary(file: &str, g: &GlossaryContract) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if g.schema_version != "glossary/1" {
        push_issue(
            &mut issues,
            file,
            "$.schema_version",
            "expected 'glossary/1'",
        );
    }
    if g.repo != "lago" {
        push_issue(
            &mut issues,
            file,
            "$.repo",
            format!("expected 'lago', got '{}'", g.repo),
        );
    }
    if !is_valid_iso_date(&g.updated) {
        push_issue(
            &mut issues,
            file,
            "$.updated",
            format!("invalid ISO date '{}'", g.updated),
        );
    }
    if g.terms.is_empty() {
        push_issue(
            &mut issues,
            file,
            "$.terms",
            "must contain at least one term",
        );
    }
    let mut seen = BTreeSet::new();
    for (idx, entry) in g.terms.iter().enumerate() {
        let p = format!("$.terms[{idx}]");
        check_no_line_anchor(&mut issues, file, &format!("{p}.term"), &entry.term);
        check_no_line_anchor(
            &mut issues,
            file,
            &format!("{p}.definition"),
            &entry.definition,
        );
        if !VALID_REPOS.contains(&entry.owner_repo.as_str()) {
            push_issue(
                &mut issues,
                file,
                &format!("{p}.owner_repo"),
                format!("unknown repo '{}'", entry.owner_repo),
            );
        }
        if let Some(ex) = &entry.example {
            check_no_line_anchor(&mut issues, file, &format!("{p}.example"), ex);
        }
        let mut seen_aliases = BTreeSet::new();
        for (a, alias) in entry.aliases_forbidden.iter().flatten().enumerate() {
            let path = format!("{p}.aliases_forbidden[{a}]");
            check_no_line_anchor(&mut issues, file, &path, alias);
            if !seen_aliases.insert(alias) {
                push_issue(
                    &mut issues,
                    file,
                    &path,
                    format!("duplicate alias '{alias}'"),
                );
            }
        }
        let norm = entry.term.trim().to_ascii_lowercase();
        if !seen.insert(norm) {
            push_issue(
                &mut issues,
                file,
                &format!("{p}.term"),
                format!("duplicate glossary term '{}'", entry.term),
            );
        }
    }
    issues
}
