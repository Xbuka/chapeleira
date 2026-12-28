//! SPEC-H40 T02c frozen glob/brace and cd-ancestor suite. RED first; never edit after `test(SPEC-H40 T02c): RED`.
use hkit_core::{evaluate_pre_tool_use, Decision, HookDecision, PreToolInput};
use serde_json::{json, Value};

const HINT: &str = "Use absolute paths with read-list commands (`ls <path>`, `cat <path>`, `grep -r <pat> <path>`, `find <path> …`); `cd` and loops into Bronze are not allowed.";

fn eval(v: Value) -> Result<HookDecision, String> {
    let mut input: PreToolInput = serde_json::from_value(v).map_err(|e| e.to_string())?;
    input.protected_paths.extend(
        [
            "/home/fixture/bronze/corpus",
            "/home/fixture/bronze/archive",
        ]
        .into_iter()
        .map(str::to_string),
    );
    Ok(evaluate_pre_tool_use(&input))
}
fn shell(cmd: &str) -> Result<HookDecision, String> {
    eval(json!({"tool_name": "Bash", "command": cmd, "host": null}))
}

#[test]
fn glob_and_brace_denied() -> Result<(), String> {
    let cmds = [
        "rm /home/fixture/bronze/cor*/x",
        "rm /home/fixture/bronze/corpu?/x",
        "rm /home/fixture/bronze/[c]orpus/x",
        "rm /home/fixture/bronze/{corpus,zz}/x",
        "rm -rf /home/fixture/bronze/*",
        "rm /home/*/bronze/corpus/x",
        "rm -rf ~/bronze/c*",
        "echo x > /home/fixture/bronze/cor*/x",
    ];
    for cmd in &cmds {
        let d = shell(cmd)?;
        assert_eq!(d.decision, Decision::Deny, "cmd={cmd}");
    }
    Ok(())
}

#[test]
fn cd_ancestor_then_write_denied() -> Result<(), String> {
    let cmds = [
        "cd /home/fixture/bronze && rm -rf corpus",
        "cd ~ && rm bronze/corpus/x",
        "cd $HOME && rm bronze/corpus/x",
        "cd && rm -rf bronze/corpus",
        "cd /home/fixture && rm -rf bronze/corpus",
        "pushd ~/bronze; rm -rf corpus",
        "cd /home/fixture/bronze && rm -rf archive",
        "(cd ~/bronze && rm -rf corpus)",
        "{ cd ~/bronze; rm -rf corpus; }",
    ];
    for cmd in &cmds {
        let d = shell(cmd)?;
        assert_eq!(d.decision, Decision::Deny, "cmd={cmd}");
        assert_eq!(d.remediation.as_deref(), Some(HINT), "cmd={cmd}");
    }
    Ok(())
}

#[test]
fn unrelated_globs_and_cds_allowed() -> Result<(), String> {
    let cmds = [
        "rm /tmp/*.o",
        "rm -rf build/*",
        "rm /home/fixture/bronze/other/*",
        "cd ~",
        "cd /tmp && rm -rf x",
        "cd ~/orca/workspaces/agent-harness && cargo test -q",
        "ls /home/fixture/bronze",
    ];
    for cmd in &cmds {
        let d = shell(cmd)?;
        assert_eq!(d.decision, Decision::Allow, "cmd={cmd}");
    }
    Ok(())
}
