use super::*;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn temp_repo(label: &str) -> Result<PathBuf, String> {
    let id = TMP_SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = env::temp_dir().join(format!(
        "hkit-indio-test-{label}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn git_ok(dir: &Path, args: &[&str]) -> Result<(), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git spawn failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

fn write_rel(dir: &Path, rel: &str, body: &str) -> Result<(), String> {
    let full = dir.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(full, body).map_err(|e| e.to_string())
}

fn valid_spec(title: &str, delivery: &str) -> String {
    format!(
        r#"schema_version: spec/1
id: LAG-S-001
repo: lago
milestone: LAG-M-BETA
title: "{title}"
why: Verify indio reads strictly from main of lago.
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
    path: docs/glossary.yaml
    symbol: terms
    kind: schema
verify_layers:
  - unit
  - contract
acs:
  - id: AC-1
    layer: contract
    statement: indio validates schemas fail-closed
    oracle: exit code 0 on clean main
    recipe: cargo nextest run -p hkit-cli indio
    threshold: "100% pass"
tasks:
  - LAG-T-001-01
updated: "2026-12-28"
"#
    )
}

fn seed_main_repo(dir: &Path, spec_doc: &str) -> Result<(), String> {
    git_ok(dir, &["init", "-b", "main"])?;
    write_rel(
        dir,
        "docs/glossary.yaml",
        r#"schema_version: glossary/1
repo: lago
updated: "2026-12-28"
terms:
  - term: indio
    definition: Deterministic query CLI reading strictly from main.
    owner_repo: chapeleira
  - term: lago
    definition: Boiuna Platform Brain.
    owner_repo: lago
"#,
    )?;
    write_rel(
        dir,
        "docs/milestones/beta.yaml",
        r#"schema_version: milestone/1
id: LAG-M-BETA
version: beta
kind: capacity
repo: lago
scope: global
title: Beta Harden
objective: Ship indio reading main.
depends_on: []
in_scope:
  - indio
out_of_scope:
  - mcp
exit_criteria:
  - id: EC-1
    statement: Reads main only
    metric: pass
    threshold: "100%"
    proof: test
nfr_tradeoffs:
  improves:
    - Honesty
  degrades:
    - None
  mitigation: Keep thin.
specs:
  - LAG-S-001
status: active
updated: "2026-12-28"
"#,
    )?;
    write_rel(dir, "docs/specs/LAG-S-001.yaml", spec_doc)?;
    write_rel(
        dir,
        "docs/tasks/LAG-T-001-01.yaml",
        r#"schema_version: task/1
id: LAG-T-001-01
spec: LAG-S-001
milestone: LAG-M-BETA
repo: lago
title: Test task
objective: Verify indio task query against lago.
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
  - cargo nextest run -p hkit-cli indio
done_when: Task passes.
max_diff_lines: 100
updated: "2026-12-28"
"#,
    )?;
    write_rel(dir, "REVIEW.md", "# Canonical Main Review\n")?;
    write_rel(dir, "STATUS.md", "# Canonical Main Status\n")?;
    git_ok(dir, &["add", "."])?;
    git_ok(
        dir,
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-m",
            "seed main",
        ],
    )?;
    Ok(())
}

#[test]
fn git_main_store_ignores_branch_and_dirty_working_tree() -> Result<(), String> {
    let dir = temp_repo("main-isolation")?;
    let res = (|| -> Result<(), String> {
        seed_main_repo(&dir, &valid_spec("Main Spec Title", "approved"))?;
        git_ok(&dir, &["checkout", "-b", "feat/dirty"])?;
        write_rel(&dir, "REVIEW.md", "# Branch Review SHOULD NOT APPEAR\n")?;
        write_rel(
            &dir,
            "docs/specs/LAG-S-001.yaml",
            &valid_spec("Branch Spec Title", "approved"),
        )?;
        git_ok(&dir, &["add", "."])?;
        git_ok(
            &dir,
            &[
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-m",
                "branch change",
            ],
        )?;
        write_rel(&dir, "STATUS.md", "# Dirty Working Tree\n")?;
        write_rel(
            &dir,
            "docs/specs/LAG-S-999.yaml",
            &valid_spec("Untracked Spec", "approved"),
        )?;

        let store = GitMainContractStore::open(&dir, "Xbuka/lago")?;
        assert_eq!(store.source().git_ref, "main");
        assert_eq!(store.source().adapter, "git-main");

        let spec = query_spec(&store, None, "LAG-S-001")?;
        assert_eq!(spec.spec.title, "Main Spec Title");
        let all_specs = list_specs(&store, None)?;
        assert_eq!(all_specs.len(), 1);
        assert_eq!(
            query_review(&store)?.policy_markdown,
            "# Canonical Main Review\n"
        );
        assert_eq!(
            query_status(&store)?.status_markdown,
            "# Canonical Main Status\n"
        );
        let report = validate_store(&[&store]);
        assert!(report.issues.is_empty(), "issues: {:?}", report.issues);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    res
}

#[test]
fn indio_validate_fails_closed_on_line_numbers_and_running_state() -> Result<(), String> {
    let dir = temp_repo("validate-fail")?;
    let res = (|| -> Result<(), String> {
        seed_main_repo(&dir, &valid_spec("Bad src/lib.rs:42", "running"))?;
        let args = IndioArgs {
            repo: dir.clone(),
            brain: Some(dir.to_string_lossy().to_string()),
            brain_only: true,
            json: true,
            action: IndioAction::Validate {
                worktree: Vec::new(),
            },
        };
        assert_eq!(run_indio(args, OutputMode::Json), 2);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    res
}

#[test]
fn indio_reads_real_sibling_lago_main_when_present() -> Result<(), String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let Some(lago_dir) = manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|p| p.join("lago"))
    else {
        return Ok(());
    };
    if !lago_dir.join(".git").exists() {
        return Ok(());
    }
    let store = GitMainContractStore::open(&lago_dir, "Xbuka/lago")?;
    assert_eq!(store.source().git_ref, "main");
    let spec = query_spec(&store, None, "LAG-S-001")?;
    assert!(!spec.matched_glossary.is_empty());
    assert_eq!(
        query_task(&store, None, "LAG-T-001-01")?.task.id,
        "LAG-T-001-01"
    );
    assert!(query_review(&store)?.policy_markdown.contains("Review"));
    assert!(query_status(&store)?.status_markdown.contains("Boiuna"));
    let report = validate_store(&[&store]);
    assert!(report.issues.is_empty(), "lago issues: {:?}", report.issues);
    let schema = store.read_file("schemas/run_record.schema.json")?;
    assert!(schema.contains("run_record"));
    Ok(())
}

#[test]
fn knowledge_refuses_a_pack_scoped_to_another_repo() {
    let dir = std::env::temp_dir().join(format!("hkit-knowledge-{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok();
    let path = dir.join("pack.json");
    let pack = serde_json::json!({
        "schema_version": "knowledge_pack/1", "pack_id": "p", "version": "v",
        "repo": "Xbuka/elsewhere", "scope": "repo",
        "generated_at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        "ttl_days": 1, "redacted": true,
        "redaction_report": {"scanner": "gitleaks", "scanner_version": "8",
            "findings": 0, "report_sha256": "a".repeat(64)},
        "provenance": {"commit_sha": "abcdef1", "generator": "tempo-palavras"},
        "sources": [{"path": "AGENTS.md", "sha256": "b".repeat(64),
            "anchor_symbol": "A", "kind": "section", "entries": []}],
    });
    std::fs::write(&path, pack.to_string()).ok();
    let refused = super::load_knowledge(&dir, &path, None);
    std::fs::remove_dir_all(&dir).ok();
    assert!(refused
        .err()
        .is_some_and(|e| e.contains("not to this repo")));
}

#[test]
fn worktree_validation_reads_the_files_on_disk_and_fails_closed() -> Result<(), String> {
    let dir = temp_repo("worktree")?;
    assert!(
        WorktreeContractStore::open(&dir).is_err(),
        "no docs/ directory"
    );
    let specs = dir.join("docs/specs");
    fs::create_dir_all(&specs).map_err(|e| e.to_string())?;
    fs::write(
        specs.join("bad.yaml"),
        "schema_version: spec/1\ntitle: 42\n",
    )
    .map_err(|e| e.to_string())?;
    let store = WorktreeContractStore::open(&dir)?;
    let report = hkit_core::indio_validate::validate_store(&[&store]);
    assert_eq!(report.checked_files, 1);
    assert!(report.issues.iter().any(|i| i.path == "$.title"));
    assert!(store.read_file("../outside.yaml").is_err());
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn worktree_validation_never_passes_over_contracts_it_could_not_read() -> Result<(), String> {
    let dir = temp_repo("unreadable")?;
    fs::create_dir_all(dir.join("docs")).map_err(|e| e.to_string())?;
    fs::write(dir.join("docs/specs"), "not a directory").map_err(|e| e.to_string())?;
    fs::write(dir.join("docs/glossary.yaml"), [0xff, 0xfe]).map_err(|e| e.to_string())?;
    let store = WorktreeContractStore::open(&dir)?;
    let report = hkit_core::indio_validate::validate_store(&[&store]);
    let files: Vec<&str> = report.issues.iter().map(|i| i.file.as_str()).collect();
    assert!(files.iter().any(|f| f.ends_with("docs/specs")), "{files:?}");
    assert!(
        files.iter().any(|f| f.ends_with("docs/glossary.yaml")),
        "{files:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
