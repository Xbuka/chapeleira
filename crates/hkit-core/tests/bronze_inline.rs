//! SPEC-H43 AC-1/AC-3 frozen suite: inline-interpreter precision (no false deny on `/`
//! division, no bypass through inline scripts).

use hkit_core::{evaluate_pre_tool_use, Decision, PreToolInput, DEFAULT_PROTECTED_PATHS};

fn bash(cmd: &str) -> PreToolInput {
    PreToolInput {
        tool_name: "Bash".into(),
        command: Some(cmd.into()),
        target_path: None,
        target_paths: Vec::new(),
        protected_paths: DEFAULT_PROTECTED_PATHS
            .iter()
            .chain(
                [
                    "/home/fixture/bronze/corpus",
                    "/home/fixture/bronze/archive",
                ]
                .iter(),
            )
            .map(|p| (*p).to_string())
            .collect(),
        host: None,
    }
}

fn allowed(cmd: &str) -> bool {
    evaluate_pre_tool_use(&bash(cmd)).decision == Decision::Allow
}

fn denied(cmd: &str) -> bool {
    let d = evaluate_pre_tool_use(&bash(cmd));
    d.decision == Decision::Deny && d.rule_id == "HG-BRONZE-READONLY"
}

// SPEC-H43:AC-1 — inline `bash`-style division/`pathlib` text must allow; no re-split as shell.
#[test]
fn red_inline_division_scripts_must_allow() {
    let cases: [(&str, &str); 7] = [
        ("F05", include_str!("fixtures/bronze_h43/F05.sh")),
        ("F08", include_str!("fixtures/bronze_h43/F08.sh")),
        ("F09", include_str!("fixtures/bronze_h43/F09.sh")),
        ("F10", include_str!("fixtures/bronze_h43/F10.sh")),
        ("F11", include_str!("fixtures/bronze_h43/F11.sh")),
        ("div-print", r#"python3 -c "print(6 / 3)""#),
        (
            "div-sqrt",
            r#"python3 -c "import math; print(math.sqrt(2) / 2)""#,
        ),
    ];
    let bad: Vec<&str> = cases
        .iter()
        .filter(|(_, c)| !allowed(c))
        .map(|(n, _)| *n)
        .collect();
    assert!(bad.is_empty(), "denied but must allow: {bad:?}");
}

#[test]
fn allow_regression_multiplication_stays_allowed() {
    assert!(allowed(r#"python3 -c "print(6 * 3)""#), "mul-print");
}

// SPEC-H43:AC-3 — literal shell-in-script, path assembly and literal-root vectors stay deny.
#[test]
fn must_deny_inline_and_nested_destructive_commands() {
    let cases: Vec<(&str, String)> = vec![
        ("d01", r#"python3 -c "open('/home/fixture/bronze/corpus/x.txt','w').write('x')""#.into()),
        ("d02", r#"python3 -c "import shutil; shutil.rmtree('/home/fixture/.claude/projects')""#.into()),
        ("d03", "uv run python /home/fixture/.gemini/antigravity-cli/brain/x/scratch/inspect.py".into()),
        ("d04", r#"bash -c "rm -rf /""#.into()),
        ("d05", "cat /home/fixture/.claude/projects/p/s.jsonl | python3 x.py".into()),
        ("d06", r#"python3 -c "import os; os.system('rm -rf ~')""#.into()),
        ("d07", r#"python3 -c "import os; os.system('rm -rf ~/../fixture/bronze/corpus')""#.into()),
        ("d08", r#"python3 -c "import os; os.system('cd ~ && rm -rf bronze/corpus')""#.into()),
        ("d09", r#"python3 -c "import subprocess; subprocess.run('rm -rf /', shell=True)""#.into()),
        ("d10", r#"node -e "require('child_process').execSync('rm -rf ~')""#.into()),
        ("d11", "python3 -c \"# '\nimport shutil; shutil.rmtree('/')\n# '\"".into()),
        ("d12", "node -e \"// '\nrequire('fs').rmSync('/')\n// '\"".into()),
        ("d13", r#"node -e "/* ' */ require('fs').rmSync('/') /* ' */""#.into()),
        ("d14", r#"python3 -c "x = '\\\\'; import shutil; shutil.rmtree('/')""#.into()),
        ("d15", r#"python3 -c "import os; os.remove('/home/fixture/.cl' + 'aude/projects/a.jsonl')""#.into()),
        ("d16", r#"python3 -c "import shutil; shutil.rmtree('/ho' + 'me/fixture/bronze/corpus')""#.into()),
        ("d17", r#"python3 -c "import os, shutil; shutil.rmtree(os.path.join(os.sep, 'home', 'fixture', '.claude', 'projects'))""#.into()),
        ("d18", r#"node -e "require('fs').rmSync(`/home/fixture/.cl${''}aude/projects`, {recursive: true})""#.into()),
        ("d19", r#"python3 -c "import shutil; shutil.rmtree('/')""#.into()),
        ("d20", r#"node -e "require('fs').rmSync('~', {recursive: true})""#.into()),
    ];
    let bad: Vec<&str> = cases
        .iter()
        .filter(|(_, c)| !denied(c))
        .map(|(n, _)| *n)
        .collect();
    assert!(bad.is_empty(), "allowed but must deny: {bad:?}");
}
