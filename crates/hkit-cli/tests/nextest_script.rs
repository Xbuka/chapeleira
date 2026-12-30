//! `scripts/nextest.sh` must detect a sandbox exactly as hkit does (CHA-S-010):
//! when the two disagree, the suites that need their own Seatbelt run anyway
//! and fail. A stand-in `sandbox-exec` and `cargo` let this run on every OS.
#![cfg(unix)]
// Test setup: a failed stand-in step must abort the test loudly.
#![allow(clippy::expect_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = include_str!("../../../scripts/nextest.sh");
const BRONZE_OS: &str = include_str!("../src/bronze_os.rs");

/// The value of hkit's `NESTED_PROBE_PROFILE`, read from its source.
fn hkit_probe_profile() -> String {
    let (_, rest) = BRONZE_OS
        .split_once("const NESTED_PROBE_PROFILE: &str =")
        .expect("NESTED_PROBE_PROFILE in bronze_os.rs");
    let (_, rest) = rest.split_once('"').expect("opening quote");
    let (literal, _) = rest.split_once("\";").expect("closing quote");
    literal.replace("\\\"", "\"")
}

fn executable(path: &Path, body: &str) {
    fs::write(path, body).expect("write stand-in");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
}

/// Run the script with `sandbox-exec` replaced by `probe`; returns the
/// arguments it handed to `cargo`.
fn cargo_args(name: &str, probe: &str) -> String {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("hkit-nextest-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    let sandbox = dir.join("sandbox-exec");
    executable(&sandbox, probe);
    executable(&dir.join("cargo"), "#!/bin/sh\necho \"$@\"\n");
    let script = dir.join("nextest.sh");
    let sandbox = sandbox.display().to_string();
    fs::write(&script, SCRIPT.replace("/usr/bin/sandbox-exec", &sandbox)).expect("write script");
    let path = std::env::var("PATH").unwrap_or_default();
    let out = Command::new("sh")
        .arg(&script)
        .env("PATH", format!("{}:{path}", dir.display()))
        .output()
        .expect("run script");
    assert!(out.status.success(), "{out:?}");
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// CHA-S-010:AC-1
#[test]
fn script_probes_with_the_same_profile_as_hkit() {
    let profile = hkit_probe_profile();
    assert!(profile.contains("(deny "), "{profile}");
    assert!(SCRIPT.contains(&format!("-p '{profile}'")), "{profile}");
}

// CHA-S-010:AC-1
#[test]
fn suites_are_left_out_when_only_a_deny_profile_is_refused() {
    // An agent sandbox as seen on macOS: allow-default applies, a deny rule exits 71.
    let nested = "#!/bin/sh\ncase \"$2\" in *'(deny '*) exit 71 ;; esac\nexit 0\n";
    let args = cargo_args("nested", nested);
    assert!(args.contains("binary(autoresearch_frozen)"), "{args}");
    assert!(args.contains("binary(autoresearch_isolation)"), "{args}");
}

// CHA-S-010:AC-1
#[test]
fn nothing_is_left_out_outside_a_sandbox_or_on_an_odd_probe_exit() {
    for (name, probe) in [
        ("free", "#!/bin/sh\nexit 0\n"),
        ("odd", "#!/bin/sh\nexit 1\n"),
    ] {
        let args = cargo_args(name, probe);
        assert_eq!(args.trim(), "nextest run --workspace", "{name}");
    }
}
