//! Pure Sans-IO `capi` RED-first `tests_frozen` enforcement rules.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::HookDecision;

fn norm_rel_path(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_string()
}

/// True when a git commit subject marks a RED-first reproduction commit.
pub fn is_red_commit_subject(subject: &str) -> bool {
    let lower = subject.trim().to_ascii_lowercase();
    lower.starts_with("red:")
        || lower.starts_with("test(red")
        || lower.starts_with("fix(red")
        || lower.contains("): red")
}

/// Deny edits to any declared `tests_frozen` path once a RED commit exists.
pub fn evaluate_frozen_test_edit(
    target_paths: &[String],
    frozen_paths: &[String],
    red_commit_present: bool,
) -> Option<HookDecision> {
    if !red_commit_present || frozen_paths.is_empty() || target_paths.is_empty() {
        return None;
    }
    let normalized_frozen: Vec<String> = frozen_paths
        .iter()
        .map(|p| norm_rel_path(p))
        .filter(|p| !p.is_empty())
        .collect();
    for raw_target in target_paths {
        let target = norm_rel_path(raw_target);
        if target.is_empty() {
            continue;
        }
        let matched = normalized_frozen
            .iter()
            .any(|frozen| target == *frozen || target.ends_with(&format!("/{frozen}")));
        if matched {
            return Some(HookDecision::deny(
                "HG-FROZEN-TEST",
                format!("cannot modify frozen RED test '{target}' after reproduction commit"),
                "Keep tests_frozen locked and fix production code instead.",
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Decision;

    #[test]
    fn red_subject_detection_handles_conventional_prefixes() {
        for subject in [
            "RED: reproduce bug",
            "test(red): fail on empty input",
            "fix(red-first): capture regression",
            "test(SPEC-H06): RED failing reproduction",
        ] {
            assert!(is_red_commit_subject(subject), "expected RED: {subject}");
        }
        for subject in [
            "feat: add indio",
            "test: update fixture",
            "chore: reduce boilerplate",
        ] {
            assert!(!is_red_commit_subject(subject), "unexpected RED: {subject}");
        }
    }

    #[test]
    fn frozen_test_edit_allows_before_red_and_denies_after_red() {
        let frozen = vec!["tests/regression.rs".to_string()];
        let target = vec!["./tests/regression.rs".to_string()];
        let prod = vec!["src/lib.rs".to_string()];

        assert!(evaluate_frozen_test_edit(&target, &frozen, false).is_none());
        assert!(evaluate_frozen_test_edit(&prod, &frozen, true).is_none());

        let denied = evaluate_frozen_test_edit(&target, &frozen, true);
        assert_eq!(
            denied
                .as_ref()
                .map(|d| (d.decision, d.exit_code, d.rule_id.as_str())),
            Some((Decision::Deny, 2, "HG-FROZEN-TEST"))
        );

        let abs_target = vec!["/workspace/repo/tests/regression.rs".to_string()];
        assert!(evaluate_frozen_test_edit(&abs_target, &frozen, true).is_some());
    }
}
