//! Agent shims export `HKIT_COMPACT=1`; every command must accept it.
#![cfg(unix)]

use std::process::Command;

fn status_with(value: &str) -> Option<i32> {
    Command::new(env!("CARGO_BIN_EXE_pixies"))
        .args(["run", "wrap", "--", "true"])
        .env("HKIT_COMPACT", value)
        .status()
        .ok()
        .and_then(|s| s.code())
}

// CHA-S-011:AC-1
#[test]
fn compact_variable_accepts_one_and_zero() {
    for value in ["1", "0", "true", "false"] {
        assert_eq!(status_with(value), Some(0), "HKIT_COMPACT={value}");
    }
}
