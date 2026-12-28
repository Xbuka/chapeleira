//! SPEC-H40 T04d frozen suite. RED first; never edit after `test(SPEC-H40 T04d): RED`.
use hkit_core::{evaluate_pre_tool_use, Decision, PreToolInput};
use serde_json::json;

fn decision(cmd: &str) -> Result<Decision, String> {
    let mut input: PreToolInput =
        serde_json::from_value(json!({"tool_name": "Bash", "command": cmd, "host": null}))
            .map_err(|e| e.to_string())?;
    input.protected_paths.extend(
        [
            "/home/fixture/bronze/corpus",
            "/home/fixture/bronze/archive",
        ]
        .into_iter()
        .map(str::to_string),
    );
    Ok(evaluate_pre_tool_use(&input).decision)
}

fn expect(cmds: &[&str], want: Decision) -> Result<(), String> {
    for cmd in cmds {
        assert_eq!(decision(cmd)?, want, "cmd={cmd}");
    }
    Ok(())
}

#[test]
fn git_writes_in_backticks_denied() -> Result<(), String> {
    expect(
        &[
            r#"echo "`cd ~ && git -C bronze/corpus reset --hard`""#,
            r#"echo "`cd ~; git -C bronze/corpus commit -m x`""#,
            r#"echo "`cd ~ && git -C bronze/corpus clean -fdx`""#,
            r#"printf %s "`cd ~ && git -C bronze/corpus checkout .`""#,
            r#"echo "`cd /home/fixture && git -C bronze/corpus add .`""#,
        ],
        Decision::Deny,
    )
}

#[test]
fn git_writes_in_compound_denied() -> Result<(), String> {
    expect(
        &[
            r#"echo "$(cd ~ && git -C bronze/corpus reset --hard)""#,
            r#"echo "$(cd ~ && git -C bronze/corpus commit -m x)""#,
            r#"echo "$(cd ~ && git -C bronze/corpus clean -fdx)""#,
            "(cd ~ && git -C bronze/corpus checkout .)",
            r#"echo "$(git -C ~/bronze/corpus add .)""#,
        ],
        Decision::Deny,
    )
}

#[test]
fn quoted_names_in_substitution_denied() -> Result<(), String> {
    expect(
        &[
            r#"echo "$(rm /home/fixture/bro'nze'/corpus/x)""#,
            r#"echo "$(rm ~/.cl'aude'/projects/x)""#,
            r#"echo "$(rm ~/.cl\aude/projects/x)""#,
            r#"echo "$(rm $'/home/fixture/bronze/corpus/x')""#,
            r#"echo "`rm ~/.cl'aude'/projects/x`""#,
            "(rm /home/fixture/bro'nze'/corpus/x)",
        ],
        Decision::Deny,
    )
}

#[test]
fn compound_reads_still_allowed() -> Result<(), String> {
    expect(
        &[
            r#"echo "$(git status --short)""#,
            r#"echo "`cd ~ && git -C bronze/corpus log --oneline | head -1`""#,
            "(cd /tmp && git commit -m x)",
            r#"echo "$(date)""#,
            r#"echo "it's $(date)""#,
            "cat '/home/fixture/bronze/corpus/README.md' | head",
            "grep -E '(a|b)' /home/fixture/bronze/corpus/x",
            "(cd /tmp && ls)",
            "cargo test -q 2>&1 | tail -5",
        ],
        Decision::Allow,
    )
}
