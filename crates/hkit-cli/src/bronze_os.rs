//! OS-level Bronze guard (SPEC-H42 T02b): generates a macOS Seatbelt profile that denies
//! writes under the absolute protected roots. Lexical + real paths are both emitted because
//! SBPL does not canonicalize; ancestors are pinned against unlink/rename (T02a probes: the
//! children of each ancestor stay free, `/System/Volumes/Data` aliases need no extra lines).
//! Relative `protected_paths` entries (agent stores) stay lexical-only: not part of the profile.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
const WALK_LIMIT: usize = 12;
/// Unique nested probe profile: macOS accepts a nested profile identical to the outer one, so
/// a plain `(version 1)(allow default)` probe wrongly reports "not nested" under that outer
/// profile. The deny rule makes every *different* outer profile yield exit 71.
pub(crate) const NESTED_PROBE_PROFILE: &str =
    "(version 1)(allow default)(deny file-write* (literal \"/private/var/empty/hkit-nested-probe\"))";

/// Absolute protected roots: `.harness/config.yaml` / `harness.yaml` entries (first one
/// within 12 dirs upward of `cwd`; absent or invalid means none), `HKIT_PROTECTED_PATHS`,
/// plus any absolute built-ins. Relative entries drop.
pub(crate) fn roots(cwd: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for dir in cwd.ancestors().take(WALK_LIMIT) {
        if dir.join(".harness").join("config.yaml").exists() || dir.join("harness.yaml").exists() {
            if let Ok(Some(cfg)) = crate::config::load_harness_config(dir) {
                out.extend(cfg.protected_paths);
            }
            break;
        }
    }
    if let Ok(raw) = std::env::var("HKIT_PROTECTED_PATHS") {
        out.extend(hkit_core::parse_env_protected_paths(&raw));
    }
    out.extend(
        hkit_core::DEFAULT_PROTECTED_PATHS
            .iter()
            .map(|p| (*p).to_string()),
    );
    out.retain(|p| p.starts_with('/'));
    out.iter_mut().for_each(|p| {
        while p.len() > 1 && p.ends_with('/') {
            p.pop();
        }
    });
    out.sort();
    out.dedup();
    out
}

/// Canonicalize `p`; a missing tail is re-appended to the deepest existing ancestor's realpath.
fn real_path(p: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(p) {
        return real;
    }
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    let mut cur = p;
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            tail.push(name);
        }
        if let Ok(mut real) = std::fs::canonicalize(parent) {
            real.extend(tail.iter().rev());
            return real;
        }
        cur = parent;
    }
    p.to_path_buf()
}

fn checked(p: &Path) -> Result<String, String> {
    let s = p
        .to_str()
        .ok_or_else(|| format!("non-UTF-8 path {}", p.display()))?;
    if s.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return Err(format!("path with quote, backslash or control char: {s:?}"));
    }
    Ok(s.to_string())
}

/// Seatbelt profile denying writes under each root (lexical and real) and unlink of every
/// ancestor (excluding `/`).
pub(crate) fn profile_for(roots: &[String]) -> Result<String, String> {
    let mut paths: BTreeSet<String> = BTreeSet::new();
    let mut ancestors: BTreeSet<String> = BTreeSet::new();
    for root in roots {
        let lexical = PathBuf::from(root);
        for p in [real_path(&lexical), lexical] {
            for a in p.ancestors().skip(1) {
                if a != Path::new("/") && !a.as_os_str().is_empty() {
                    ancestors.insert(checked(a)?);
                }
            }
            paths.insert(checked(&p)?);
        }
    }
    let mut out = String::from("(version 1)\n(allow default)\n");
    for p in &paths {
        out.push_str(&format!("(deny file-write* (subpath \"{p}\"))\n"));
    }
    for a in &ancestors {
        out.push_str(&format!("(deny file-write-unlink (literal \"{a}\"))\n"));
    }
    Ok(out)
}

/// Profile for the protected roots that apply at `cwd`.
pub(crate) fn profile(cwd: &Path) -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("Seatbelt is macOS-only".to_string());
    }
    if !Path::new(SANDBOX_EXEC).exists() {
        return Err(format!("{SANDBOX_EXEC} not found"));
    }
    profile_for(&roots(cwd))
}

/// Whether this process already runs under a Seatbelt profile: applying a second one exits 71.
pub(crate) fn nested_sandbox() -> Option<bool> {
    let status = Command::new(SANDBOX_EXEC)
        .args(["-p", NESTED_PROBE_PROFILE, "/usr/bin/true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    match status.code() {
        Some(0) => Some(false),
        Some(71) => Some(true),
        _ => None,
    }
}

/// Doctor: whether `sandbox-exec` is present (a macOS-only binary).
pub(crate) fn sandbox_exec_available() -> bool {
    Path::new(SANDBOX_EXEC).exists()
}

/// Doctor: protected roots resolved to realpaths (read-only canonicalization).
pub(crate) fn real_roots(cwd: &Path) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for root in roots(cwd) {
        match checked(&real_path(Path::new(&root))) {
            Ok(real) => {
                out.insert(real);
            }
            Err(_) => {
                out.insert(root);
            }
        }
    }
    out.into_iter().collect()
}

/// Doctor's `bronze_os` object. `home` is the HOME passed to doctor (tests pass a temp dir;
/// the owner's real Claude settings are never read here).
pub(crate) fn doctor_object(repo: &Path, home: Option<&Path>) -> serde_json::Value {
    doctor_object_with(
        repo,
        home,
        std::env::var("HKIT_OS_BRONZE").as_deref() == Ok("off"),
        &std::env::var_os("PATH").unwrap_or_default(),
        std::env::var_os("HKIT_AGENT_REAL").is_some(),
    )
}

/// Injectable variant: tests pass the env state explicitly (no process-wide mutation).
pub(crate) fn doctor_object_with(
    repo: &Path,
    home: Option<&Path>,
    os_bronze_off: bool,
    path: &std::ffi::OsStr,
    agent_real_set: bool,
) -> serde_json::Value {
    let available = sandbox_exec_available();
    let layer = if os_bronze_off {
        "off"
    } else if !cfg!(target_os = "macos") || !available || profile(repo).is_err() {
        "unavailable"
    } else {
        "on"
    };
    let nested = match nested_sandbox() {
        Some(true) => "true",
        Some(false) => "false",
        None => "unknown",
    };
    let conflict = home
        .and_then(|h| std::fs::read_to_string(h.join(".claude/settings.json")).ok())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .is_some_and(|v| v["sandbox"]["enabled"].as_bool() == Some(true));
    let foreign = if layer == "on" {
        "os-profile"
    } else {
        "lexical-only"
    };
    let host = |f: &str| serde_json::json!({ "foreign_repos": f, "stores": "lexical-only" });
    let mut codex = host(foreign);
    if layer == "on" {
        codex["native_sandbox"] = serde_json::json!("off-under-profile");
    }
    let hosts = serde_json::json!({
        "claude": host(foreign),
        "opencode": host(foreign),
        "pi": host(foreign),
        "dsh": host(foreign),
        "codex": codex,
        "antigravity": host("lexical-only"),
    });
    serde_json::json!({
        "sandbox_exec": if available { "available" } else { "missing" },
        "layer": layer,
        "nested": nested,
        "roots": real_roots(repo),
        "hosts": hosts,
        "path_shims": crate::agent_shim::doctor_path_shims_with(path, agent_real_set),
        "claude_sandbox_conflict": conflict,
    })
}

/// Secret environment variables always stripped from sandboxed subprocesses.
#[allow(dead_code)]
pub(crate) const DEFAULT_STRIPPED_ENV_VARS: &[&str] = &["GITHUB_TOKEN", "GH_TOKEN"];

/// Strip sensitive GitHub tokens plus any configured `stripEnv` keys unconditionally.
#[allow(dead_code)]
pub(crate) fn sanitized_sandbox_env(
    env: &[(String, String)],
    extra_strip: &[String],
) -> Vec<(String, String)> {
    env.iter()
        .filter(|(k, _)| {
            !DEFAULT_STRIPPED_ENV_VARS.contains(&k.as_str())
                && !extra_strip.iter().any(|extra| extra == k)
        })
        .cloned()
        .collect()
}

/// Hardened Seatbelt profile adding `~/.ssh`, `~/.aws/credentials` denials and optional
/// outbound network restrictions when `allowed_domains` is non-empty.
pub(crate) fn hardened_profile_for(
    roots: &[String],
    home: Option<&Path>,
    allowed_domains: &[String],
) -> Result<String, String> {
    let mut out = profile_for(roots)?;
    if let Some(h) = home {
        let lex_ssh = h.join(".ssh");
        let real_ssh = real_path(&lex_ssh);
        let lex_aws = h.join(".aws").join("credentials");
        let real_aws = real_path(&lex_aws);
        out.push_str(&format!(
            "(deny file-read* file-write* (subpath \"{}\") (subpath \"{}\"))\n",
            checked(&real_ssh)?,
            checked(&lex_ssh)?
        ));
        out.push_str(&format!(
            "(deny file-read* file-write* (literal \"{}\") (literal \"{}\"))\n",
            checked(&real_aws)?,
            checked(&lex_aws)?
        ));
    }
    if !allowed_domains.is_empty() {
        for domain in allowed_domains {
            if !hkit_core::is_valid_allowed_domain(domain) {
                return Err(format!("invalid allowed domain: {domain}"));
            }
        }
        out.push_str(&format!(
            "; allowedDomains: {}\n",
            allowed_domains.join(",")
        ));
        out.push_str("(deny network-outbound)\n");
        out.push_str("(allow network-outbound (remote ip \"localhost:*\"))\n");
    }
    Ok(out)
}

/// Resolve exit code when Seatbelt is unavailable (fail-closed code 2 if required).
pub(crate) fn unavailable_exit_code(fail_if_unavailable: bool) -> u8 {
    if fail_if_unavailable {
        2
    } else {
        1
    }
}

/// `hkit bronze-profile [--cwd <dir>] [--hardened] [--fail-if-unavailable] [--allowed-domain <d>]`.
pub(crate) fn run_bronze_profile_opts(
    cwd: &Path,
    hardened: bool,
    fail_if_unavailable: bool,
    allowed_domains: &[String],
) -> u8 {
    let cfg = crate::config::load_harness_config(cwd).ok().flatten();
    let cfg_sandbox = cfg.as_ref().and_then(|c| c.sandbox.as_ref());
    let must_fail = fail_if_unavailable || cfg_sandbox.is_some_and(|s| s.fail_if_unavailable);
    let domains: Vec<String> = if allowed_domains.is_empty() {
        cfg_sandbox
            .map(|s| s.allowed_domains.clone())
            .unwrap_or_default()
    } else {
        allowed_domains.to_vec()
    };
    let use_hardened = hardened || cfg_sandbox.is_some() || !domains.is_empty();
    let home = std::env::var_os("HOME").map(PathBuf::from);

    if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
        let reason = if !cfg!(target_os = "macos") {
            "Seatbelt is macOS-only".to_string()
        } else {
            format!("{SANDBOX_EXEC} not found")
        };
        eprintln!("HG-BRONZE-OS-UNAVAILABLE: {reason}");
        return unavailable_exit_code(must_fail);
    }

    let built = if use_hardened {
        hardened_profile_for(&roots(cwd), home.as_deref(), &domains)
    } else {
        profile_for(&roots(cwd))
    };
    match built {
        Ok(p) => {
            print!("{p}");
            0
        }
        Err(reason) => {
            eprintln!("HG-BRONZE-OS-UNAVAILABLE: {reason}");
            unavailable_exit_code(must_fail)
        }
    }
}

/// `hkit bronze-profile [--cwd <dir>]`.
#[allow(dead_code)]
pub(crate) fn run_bronze_profile(cwd: &Path) -> u8 {
    run_bronze_profile_opts(cwd, false, false, &[])
}

#[cfg(test)]
#[path = "bronze_os_tests.rs"]
mod tests;
