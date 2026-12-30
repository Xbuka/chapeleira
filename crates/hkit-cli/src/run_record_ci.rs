//! `run-record --exit-code`: record a command that already ran (CI), without running it.
//! Refuses home paths, Bronze markers and secret prefixes before anything is written.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

/// Flags that describe the finished run. All of them need `--exit-code`.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct RecordedArgs {
    /// Exit code of a command that already ran; `--acceptance` is recorded, not executed
    #[arg(long, allow_negative_numbers = true)]
    pub exit_code: Option<i32>,
    /// Commit the command ran on (default: HEAD of `--repo`)
    #[arg(long, requires = "exit_code")]
    pub sha: Option<String>,
    /// Repository name (default: directory name of `--repo`)
    #[arg(long, requires = "exit_code")]
    pub repo_name: Option<String>,
    #[arg(long, requires = "exit_code", value_parser = ["local", "ci", "mac"])]
    pub workflow: Option<String>,
    #[arg(long, requires = "exit_code")]
    pub agent: Option<String>,
    #[arg(long, requires = "exit_code")]
    pub started_at: Option<String>,
    #[arg(long, requires = "exit_code")]
    pub finished_at: Option<String>,
}

const BRONZE_MARKERS: [&str; 10] = [
    "opencode.db",
    ".claude",
    ".gemini",
    ".pi/agent",
    "bronze/",
    ".storage/",
    "feedback_ledger.jsonl",
    "sessions/",
    "transcript_full.jsonl",
    "transcript.jsonl",
];

/// Token prefix and the shortest tail that makes it look like a real token.
const SECRET_PREFIXES: [(&str, usize); 6] = [
    ("ghp_", 20),
    ("ghs_", 20),
    ("github_pat_", 20),
    ("AIza", 20),
    ("sk-", 20),
    ("dp.st.", 1),
];

fn has_home_path(text: &str) -> bool {
    ["/Users/", "/home/", ":\\Users\\"].iter().any(|root| {
        text.match_indices(root).any(|(i, _)| {
            text[i + root.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        })
    })
}

fn has_secret(text: &str) -> bool {
    let tail = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    (text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----"))
        || SECRET_PREFIXES.iter().any(|(prefix, min)| {
            text.match_indices(prefix)
                .any(|(i, _)| text[i + prefix.len()..].chars().take_while(tail).count() >= *min)
        })
}

/// Why `text` may not enter a receipt, if it may not.
pub(crate) fn sensitive_reason(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    if BRONZE_MARKERS.iter().any(|m| lower.contains(m)) {
        Some("Bronze marker")
    } else if has_home_path(text) {
        Some("local home path")
    } else if has_secret(text) {
        Some("secret token")
    } else {
        None
    }
}

fn is_sha(value: &str) -> bool {
    (7..=40).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Fail-closed checks for a recorded run; `fields` are every free-text value of the receipt.
pub(crate) fn check_recorded(
    sha: &str,
    attempt: i64,
    times: [Option<&str>; 2],
    fields: &[(&str, &str)],
) -> Result<(), String> {
    if !is_sha(sha) {
        return Err("sha must be 7 to 40 lowercase hex characters".into());
    }
    if attempt < 1 {
        return Err("attempt must be at least 1".into());
    }
    for time in times.into_iter().flatten() {
        if !time.contains('T') || chrono::DateTime::parse_from_rfc3339(time).is_err() {
            return Err("started-at and finished-at must be ISO date-times".into());
        }
    }
    for (name, value) in fields {
        if value.trim().is_empty() {
            return Err(format!("{name} must be non-empty"));
        }
        if let Some(reason) = sensitive_reason(value) {
            return Err(format!("refused sensitive content in '{name}': {reason}"));
        }
    }
    Ok(())
}

/// A parent id must have the shape `run-<sha>-<attempt>`, so it can carry nothing else.
pub(crate) fn check_record_id(id: &str) -> Result<(), String> {
    let valid = id
        .strip_prefix("run-")
        .and_then(|rest| rest.rsplit_once('-'))
        .is_some_and(|(sha, n)| {
            is_sha(sha) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
        });
    if valid {
        Ok(())
    } else {
        Err("parent record id must look like run-<sha>-<attempt>".into())
    }
}
