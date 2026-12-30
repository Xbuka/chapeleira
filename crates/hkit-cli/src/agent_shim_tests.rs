use super::*;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hkit-agshim-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn put(dir: &Path, name: &str, body: &str) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(dir.join(name), body);
}

fn read(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_default()
}

// CHA-S-011:AC-1
#[test]
fn removes_our_shim_and_leaves_foreign_binaries_alone() {
    let home = temp_dir("remove");
    let local = home.join(".local/bin");
    put(
        &local,
        "claude",
        "#!/usr/bin/env bun\n// HKIT_AGENT_SHIM=claude\n",
    );
    put(&local, "claude.real", "REAL");
    put(&local, "codex", "upgraded binary");
    put(&local, "codex.real", "stale");
    let brew = temp_dir("remove-brew");
    put(&brew, "pi", "// HKIT_AGENT_SHIM=pi\n");
    put(&brew, "pi.real", "PI");

    remove_agent_shims_in(&home, Some(&brew));

    assert_eq!(read(&local, "claude"), "REAL");
    assert!(!local.join("claude.real").exists());
    assert_eq!(read(&local, "codex"), "upgraded binary");
    assert_eq!(read(&local, "codex.real"), "stale");
    assert_eq!(read(&brew, "pi"), "PI");
}

// CHA-S-011:AC-1
#[test]
fn integrity_check_reports_a_leftover_shim() {
    let home = temp_dir("check");
    let local = home.join(".local/bin");
    put(&local, "claude", "// HKIT_AGENT_SHIM=claude\n");
    put(&local, "claude.real", "REAL");
    let status = check_shim_integrity_in(&home, None);
    assert!(status.contains(&("claude", "ok")), "{status:?}");
}
