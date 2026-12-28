//! Pre-tool `capi` hook helper enforcing `tests_frozen` after a RED commit.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use hkit_core::capi::{evaluate_frozen_test_edit, is_red_commit_subject};
use hkit_core::HookDecision;
use serde_json::Value;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

fn collect_frozen_from_dir(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_frozen_from_dir(&path, out);
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(ext, "yaml" | "yml") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(doc) = yaml_serde::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(items) = doc.get("tests_frozen").and_then(Value::as_array) {
            for item in items {
                if let Some(s) = item.as_str() {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() && !out.iter().any(|e| e == trimmed) {
                        out.push(trimmed.to_string());
                    }
                }
            }
        }
    }
}

pub(crate) fn collect_frozen_paths(root: &Path) -> Vec<String> {
    let mut frozen = Vec::new();
    collect_frozen_from_dir(&root.join("docs/tasks"), &mut frozen);
    collect_frozen_from_dir(&root.join(".harness"), &mut frozen);
    frozen
}

fn git_stdout(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

pub(crate) fn red_commit_present(root: &Path) -> bool {
    if env::var("HKIT_RED_COMMIT_PRESENT").as_deref() == Ok("1") {
        return true;
    }
    let subjects = git_stdout(root, &["log", "--format=%s", "main..HEAD"])
        .filter(|s| !s.trim().is_empty())
        .or_else(|| git_stdout(root, &["log", "-n", "5", "--format=%s"]))
        .unwrap_or_default();
    subjects.lines().any(is_red_commit_subject)
}

pub(crate) fn gate_frozen_test_edit(root: &Path, target_paths: &[String]) -> Option<HookDecision> {
    if target_paths.is_empty() {
        return None;
    }
    let frozen = collect_frozen_paths(root);
    if frozen.is_empty() {
        return None;
    }
    evaluate_frozen_test_edit(target_paths, &frozen, red_commit_present(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hkit_core::Decision;

    fn git_ok(dir: &Path, args: &[&str]) -> Result<(), String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }
        Ok(())
    }

    #[test]
    fn hook_frozen_allows_before_red_and_denies_after_red_commit() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("hkit-frozen-hook-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("docs/tasks")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("tests")).map_err(|e| e.to_string())?;
        let res = (|| -> Result<(), String> {
            fs::write(
                dir.join("docs/tasks/CHA-T-099-01.yaml"),
                "tests_frozen:\n  - tests/bug_repro.rs\n",
            )
            .map_err(|e| e.to_string())?;
            fs::write(dir.join("src/lib.rs"), "pub fn f() {}\n").map_err(|e| e.to_string())?;
            fs::write(dir.join("tests/bug_repro.rs"), "#[test] fn r() {}\n")
                .map_err(|e| e.to_string())?;

            git_ok(&dir, &["init", "-b", "main"])?;
            git_ok(&dir, &["add", "."])?;
            git_ok(
                &dir,
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.com",
                    "commit",
                    "-m",
                    "chore: baseline",
                ],
            )?;

            assert!(gate_frozen_test_edit(&dir, &["tests/bug_repro.rs".into()]).is_none());

            git_ok(&dir, &["checkout", "-b", "fix/bug"])?;
            fs::write(
                dir.join("tests/bug_repro.rs"),
                "#[test] fn r() { assert!(false); }\n",
            )
            .map_err(|e| e.to_string())?;
            git_ok(&dir, &["add", "tests/bug_repro.rs"])?;
            git_ok(
                &dir,
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.com",
                    "commit",
                    "-m",
                    "test(red): reproduce bug",
                ],
            )?;

            let denied = gate_frozen_test_edit(&dir, &["tests/bug_repro.rs".into()]);
            assert_eq!(
                denied.as_ref().map(|d| (d.decision, d.rule_id.as_str())),
                Some((Decision::Deny, "HG-FROZEN-TEST"))
            );
            assert!(gate_frozen_test_edit(&dir, &["src/lib.rs".into()]).is_none());
            Ok(())
        })();
        let _ = fs::remove_dir_all(&dir);
        res
    }
}
