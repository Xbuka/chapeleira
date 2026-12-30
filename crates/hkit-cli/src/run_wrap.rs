//! `hkit run wrap -- <command>`: runs the command and returns its exit code.
//!
//! The run lifecycle and its tracing were removed (CHA-S-011). This stays only
//! because host shims installed by earlier releases launch agents through it
//! until `hkit install-user` refreshes them.

use std::process::{Command, ExitStatus};

pub(crate) fn run_wrap(command: &[String]) -> u8 {
    let Some((program, args)) = command.split_first() else {
        eprintln!("hkit run wrap: no command given (usage: hkit run wrap -- <command> [args...])");
        return 2;
    };
    match Command::new(program).args(args).status() {
        Ok(status) => exit_code(status),
        Err(err) => {
            eprintln!("hkit run wrap: failed to spawn command: {err}");
            127
        }
    }
}

/// The child's exit code, or `128 + signal` when a signal ended it.
fn exit_code(status: ExitStatus) -> u8 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return u8::try_from(128 + signal).unwrap_or(1);
        }
    }
    status
        .code()
        .map_or(1, |code| u8::try_from(code).unwrap_or(1))
}

#[cfg(all(test, unix))]
mod tests {
    use super::run_wrap;

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| p.to_string()).collect()
    }

    // CHA-S-011:AC-1
    #[test]
    fn passes_the_exit_code_through() {
        assert_eq!(run_wrap(&argv(&["sh", "-c", "exit 7"])), 7);
        assert_eq!(run_wrap(&argv(&["true"])), 0);
        assert_eq!(run_wrap(&argv(&["sh", "-c", "kill -9 $$"])), 137);
        assert_eq!(run_wrap(&argv(&["/nonexistent/agent"])), 127);
        assert_eq!(run_wrap(&[]), 2);
    }
}
