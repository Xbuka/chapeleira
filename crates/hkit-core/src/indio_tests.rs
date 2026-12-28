use super::*;
use crate::indio_validate::validate_store;

fn main_source(repo: &str) -> ContractSource {
    ContractSource {
        repo: repo.to_string(),
        git_ref: "main".to_string(),
        commit_sha: "0123456789abcdef0123456789abcdef01234567".to_string(),
        adapter: "memory".to_string(),
    }
}

fn sample_glossary() -> &'static str {
    r#"schema_version: glossary/1
repo: lago
updated: "2026-12-28"
terms:
  - term: indio
    definition: Deterministic docs and specs query CLI reading strictly from main.
    owner_repo: chapeleira
    aliases_forbidden:
      - direct raw doc reader
  - term: AST Anchor
    definition: Line-number-free structural reference enforced fail-closed by schema.
    owner_repo: lago
  - term: lago
    definition: Boiuna Platform Brain holding canonical Plane 1 contracts.
    owner_repo: lago
"#
}

fn sample_milestone(status: &str) -> String {
    format!(
        r#"schema_version: milestone/1
id: LAG-M-BETA
version: beta
kind: capacity
repo: lago
scope: global
title: Harden Dogfood Learnings
objective: Ship indio reading strictly from main.
depends_on: []
in_scope:
  - indio CLI
out_of_scope:
  - MCP server
exit_criteria:
  - id: EC-1
    statement: indio validates contracts fail-closed
    metric: pass_rate
    threshold: "100%"
    proof: automated contract test suite
nfr_tradeoffs:
  improves:
    - Honest verification
  degrades:
    - None
  mitigation: Keep adapters minimal.
specs:
  - LAG-S-001
status: {status}
updated: "2026-12-28"
"#
    )
}

fn sample_spec(delivery: &str, title: &str, anchor_path: &str) -> String {
    format!(
        r#"schema_version: spec/1
id: LAG-S-001
repo: lago
milestone: LAG-M-BETA
title: "{title}"
why: Verify indio reads AST Anchor definitions from lago strictly on main.
delivery: {delivery}
risk_class: low
owner_only: false
depends_on: []
in_scope:
  - ContractStore Port
out_of_scope:
  - Write path
anchors:
  - repo: lago
    path: "{anchor_path}"
    symbol: terms
    kind: schema
verify_layers:
  - unit
  - contract
acs:
  - id: AC-1
    layer: contract
    statement: indio rejects invalid schemas fail-closed
    oracle: exit code 2
    recipe: cargo nextest run -p hkit-core indio
    threshold: "100% pass"
tasks:
  - LAG-T-001-01
updated: "2026-12-28"
"#
    )
}

fn sample_task() -> &'static str {
    r#"schema_version: task/1
id: LAG-T-001-01
spec: LAG-S-001
milestone: LAG-M-BETA
repo: lago
title: Add indio ContractStore tests
objective: Exercise positive and negative AST Anchor validation via lago.
executor_hint: claude
acs:
  - AC-1
anchors:
  - path: docs/glossary.yaml
    symbol: terms
    kind: schema
touch:
  - docs/glossary.yaml
tests_frozen: []
verify_commands:
  - cargo nextest run -p hkit-core indio
done_when: All indio tests pass.
max_diff_lines: 200
updated: "2026-12-28"
"#
}

fn seeded_brain() -> MemoryContractStore {
    let mut store = MemoryContractStore::new(main_source("Xbuka/lago"));
    store.insert("docs/glossary.yaml", sample_glossary());
    store.insert("docs/milestones/beta.yaml", sample_milestone("active"));
    store.insert(
        "docs/specs/LAG-S-001.yaml",
        sample_spec("approved", "Indio Contract Query", "docs/glossary.yaml"),
    );
    store.insert("docs/tasks/LAG-T-001-01.yaml", sample_task());
    store.insert("REVIEW.md", "# Review Policy\nThree passes only.\n");
    store.insert("STATUS.md", "# Live Status\nAll green.\n");
    store
}

#[test]
fn indio_queries_spec_task_glossary_review_and_status() -> Result<(), String> {
    let brain = seeded_brain();

    let spec = query_spec(&brain, None, "LAG-S-001")?;
    assert_eq!(spec.spec.id, "LAG-S-001");
    assert_eq!(spec.matched_glossary.len(), 3);

    let task = query_task(&brain, None, "LAG-T-001-01")?;
    assert_eq!(task.task.id, "LAG-T-001-01");
    assert!(task.matched_glossary.iter().any(|t| t.term == "AST Anchor"));

    let single = query_glossary(&brain, Some("ast anchor"), None)?;
    assert_eq!(single.terms.len(), 1);
    assert_eq!(single.terms[0].owner_repo, "lago");

    let matched = query_glossary(&brain, None, Some("indio checks lago"))?;
    let names: Vec<&str> = matched.terms.iter().map(|t| t.term.as_str()).collect();
    assert_eq!(names, vec!["indio", "lago"]);

    let review = query_review(&brain)?;
    assert!(review.policy_markdown.contains("Three passes"));

    let status = query_status(&brain)?;
    assert!(status.status_markdown.contains("All green"));
    assert_eq!(status.milestones.len(), 1);

    let report = validate_store(&[&brain]);
    assert!(
        report.issues.is_empty(),
        "unexpected issues: {:?}",
        report.issues
    );
    assert_eq!(report.checked_files, 4);
    Ok(())
}

#[test]
fn indio_rejects_line_numbers_running_state_home_paths_and_traversal() {
    let mut line_store = seeded_brain();
    line_store.insert(
        "docs/specs/LAG-S-001.yaml",
        sample_spec("approved", "Bad ref src/lib.rs:42", "docs/glossary.yaml"),
    );
    assert!(query_spec(&line_store, None, "LAG-S-001").is_err());
    assert!(!validate_store(&[&line_store]).issues.is_empty());

    let mut hash_line_store = seeded_brain();
    hash_line_store.insert(
        "docs/specs/LAG-S-001.yaml",
        sample_spec("approved", "Bad ref #L12", "docs/glossary.yaml"),
    );
    assert!(query_spec(&hash_line_store, None, "LAG-S-001").is_err());

    let mut running_spec = seeded_brain();
    running_spec.insert(
        "docs/specs/LAG-S-001.yaml",
        sample_spec("running", "Live state", "docs/glossary.yaml"),
    );
    assert!(query_spec(&running_spec, None, "LAG-S-001").is_err());
    assert!(!validate_store(&[&running_spec]).issues.is_empty());

    let mut running_ms = seeded_brain();
    running_ms.insert("docs/milestones/beta.yaml", sample_milestone("running"));
    assert!(query_status(&running_ms).is_err());

    let mut home_store = seeded_brain();
    let synthetic_home = format!("/{}/alice/proj", "Users");
    home_store.insert(
        "docs/specs/LAG-S-001.yaml",
        sample_spec(
            "approved",
            &format!("Path {synthetic_home}"),
            "docs/glossary.yaml",
        ),
    );
    assert!(query_spec(&home_store, None, "LAG-S-001").is_err());

    let mut traversal_store = seeded_brain();
    traversal_store.insert(
        "docs/specs/LAG-S-001.yaml",
        sample_spec("approved", "Traversal", "../secret.yaml"),
    );
    assert!(query_spec(&traversal_store, None, "LAG-S-001").is_err());

    let mut done_unverified = seeded_brain();
    done_unverified.insert("docs/milestones/beta.yaml", sample_milestone("done"));
    let report = validate_store(&[&done_unverified]);
    assert!(report
        .issues
        .iter()
        .any(|i| i.message.contains("unverified spec")));

    let mut non_main = MemoryContractStore::new(ContractSource {
        repo: "Xbuka/lago".to_string(),
        git_ref: "feat/branch".to_string(),
        commit_sha: "abcdef0123456789abcdef0123456789abcdef01".to_string(),
        adapter: "memory".to_string(),
    });
    non_main.insert("docs/glossary.yaml", sample_glossary());
    assert!(query_glossary(&non_main, None, None).is_err());
    assert!(!validate_store(&[&non_main]).issues.is_empty());
}
