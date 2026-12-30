//! Legacy host shims for PATH agents (opencode, claude, codex, pi, dsh). Earlier
//! releases installed them; this finds them and puts the real binaries back.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::fs;
use std::path::{Path, PathBuf};

/// Homebrew bin dirs probed in order for agents installed outside `$HOME` (pi, dsh).
const BREW_BIN_CANDIDATES: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
/// Env override for the brew bin dir (custom prefixes / sandboxed smoke tests).
const BREW_BIN_DIR_ENV: &str = "HKIT_BREW_BIN_DIR";
/// One agent to shim: `name` is the PATH binary name; `bin_rel` is the dir under
/// `$HOME` holding the real binary, or `brew_bin` for a homebrew-managed name.
/// `legacy_markers` are older shim headers so refresh stays idempotent across upgrades.
struct AgentShim {
    name: &'static str,
    bin_rel: &'static str,
    brew_bin: Option<&'static str>,
    legacy_markers: &'static [&'static str],
}

const AGENTS: [AgentShim; 5] = [
    AgentShim {
        name: "opencode",
        bin_rel: ".opencode/bin",
        brew_bin: None,
        legacy_markers: &[
            // Versioned shim superseded by `agent_shim.sh`, plus the unversioned one.
            "HKIT_OPENCODE_SHIM=1",
            "Host-level trace wrapper (hkit fix)",
        ],
    },
    AgentShim {
        name: "claude",
        bin_rel: ".local/bin",
        brew_bin: None,
        legacy_markers: &[],
    },
    AgentShim {
        name: "codex",
        bin_rel: ".local/bin",
        brew_bin: None,
        legacy_markers: &[],
    },
    AgentShim {
        name: "pi",
        bin_rel: "",
        brew_bin: Some("pi"),
        legacy_markers: &[],
    },
    AgentShim {
        name: "dsh",
        bin_rel: "",
        brew_bin: Some("dsh"),
        legacy_markers: &[],
    },
];

fn is_our_shim(content: &str, agent: &AgentShim) -> bool {
    content.contains(&format!("HKIT_AGENT_SHIM={}", agent.name))
        || agent.legacy_markers.iter().any(|m| content.contains(m))
}

/// Doctor's `path_shims`: for each agent, is the first PATH hit our shim, and is
/// `HKIT_AGENT_REAL` set (a warning: the real binary is being launched directly)?
/// Tests pass a temp PATH and `HKIT_AGENT_REAL` state, never the real ones.
pub(crate) fn doctor_path_shims_with(
    path: &std::ffi::OsStr,
    agent_real_set: bool,
) -> serde_json::Map<String, serde_json::Value> {
    AGENTS
        .iter()
        .map(|agent| {
            let first = std::env::split_paths(&path)
                .map(|dir| dir.join(agent.name))
                .find(|p| p.is_file());
            let shim = first
                .and_then(|p| {
                    let mut file = fs::File::open(p).ok()?;
                    let mut buf = [0u8; 4096];
                    let n = std::io::Read::read(&mut file, &mut buf).ok()?;
                    std::str::from_utf8(&buf[..n])
                        .ok()
                        .map(|head| is_our_shim(head, agent))
                })
                .unwrap_or(false);
            (
                agent.name.to_string(),
                serde_json::json!({"is_our_shim": shim, "agent_real_set": agent_real_set}),
            )
        })
        .collect()
}

fn default_brew_bin_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var(BREW_BIN_DIR_ENV) {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    if cfg!(test) {
        return None;
    }
    BREW_BIN_CANDIDATES
        .iter()
        .map(PathBuf::from)
        .find(|dir| dir.is_dir())
}

/// Put back the real binary of every agent that still has one of our shims.
/// Never fails the caller: a restore that cannot happen is reported.
pub(crate) fn remove_agent_shims(home: &Path) {
    remove_agent_shims_in(home, default_brew_bin_dir().as_deref());
}

fn remove_agent_shims_in(home: &Path, brew_bin_dir: Option<&Path>) {
    for agent in &AGENTS {
        let dir = match (agent.brew_bin, brew_bin_dir) {
            (None, _) => home.join(agent.bin_rel),
            (Some(_), Some(dir)) => dir.to_path_buf(),
            (Some(_), None) => continue,
        };
        let shim_path = dir.join(agent.name);
        let real_path = dir.join(format!("{}.real", agent.name));
        let ours = fs::read(&shim_path)
            .is_ok_and(|bytes| is_our_shim(&String::from_utf8_lossy(&bytes), agent));
        if !ours || !real_path.exists() {
            continue;
        }
        match fs::rename(&real_path, &shim_path) {
            Ok(()) => println!("agent {}: removed the hkit shim", agent.name),
            Err(e) => eprintln!("agent {}: could not remove the hkit shim: {e}", agent.name),
        }
    }
}

/// Doctor probe: `(agent, status)` with status `ok` (shim + `.real`), `absent` (agent not
/// installed), `unshimmed` (real binary at the PATH name, never shimmed), `overwritten` (a
/// `brew upgrade`/`npm i -g` replaced our shim while a stale `.real` remains) or `broken`
/// (our shim without its `.real`, or `.real` without a shim).
pub(crate) fn check_shim_integrity(home: &Path) -> Vec<(&'static str, &'static str)> {
    check_shim_integrity_in(home, default_brew_bin_dir().as_deref())
}

fn check_shim_integrity_in(
    home: &Path,
    brew_bin_dir: Option<&Path>,
) -> Vec<(&'static str, &'static str)> {
    AGENTS
        .iter()
        .map(|agent| {
            let dir = match (agent.brew_bin, brew_bin_dir) {
                (None, _) => home.join(agent.bin_rel),
                (Some(_), Some(dir)) => dir.to_path_buf(),
                (Some(_), None) => return (agent.name, "absent"),
            };
            let real = dir.join(format!("{}.real", agent.name)).exists();
            let status = match fs::read(dir.join(agent.name)) {
                Err(_) if real => "broken",
                Err(_) => "absent",
                Ok(bytes) if is_our_shim(&String::from_utf8_lossy(&bytes), agent) => {
                    if real {
                        "ok"
                    } else {
                        "broken"
                    }
                }
                Ok(_) if real => "overwritten",
                Ok(_) => "unshimmed",
            };
            (agent.name, status)
        })
        .collect()
}

#[cfg(test)]
#[path = "agent_shim_tests.rs"]
mod tests;
