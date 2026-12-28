use super::*;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static VINY_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn temp_repo(tag: &str) -> Result<PathBuf, String> {
    let id = VINY_TMP_SEQ.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("hkit-viny-test-{tag}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[test]
fn viny_symbols_body_and_callers_across_rust_and_python() -> Result<(), String> {
    let dir = temp_repo("slice")?;
    let res = (|| -> Result<(), String> {
        fs::write(
            dir.join("src/lib.rs"),
            "pub fn target(x: i32) -> i32 {\n    x + 1\n}\n\npub fn mid(x: i32) -> i32 {\n    target(x)\n}\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            dir.join("src/app.rs"),
            "pub fn caller_a() -> i32 {\n    // target mentioned in comment must be ignored\n    mid(41)\n}\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            dir.join("src/helper.py"),
            "def py_entry(val):\n    return val * 2\n",
        )
        .map_err(|e| e.to_string())?;

        let syms = query_symbols(&dir, Some(Path::new("src/lib.rs")), 10)?;
        let names: Vec<&str> = syms.iter().map(|s| s.symbol.as_str()).collect();
        assert_eq!(names, vec!["target", "mid"]);
        assert_eq!(syms[0].kind, "function");
        assert_eq!(syms[0].ast_hash.len(), 16);

        let py_syms = query_symbols(&dir, Some(Path::new("src/helper.py")), 10)?;
        assert_eq!(py_syms.len(), 1);
        assert_eq!(py_syms[0].symbol, "py_entry");

        let slice = query_body(&dir, Path::new("src/lib.rs"), "target")?;
        assert!(slice.body.contains("x + 1"));
        assert!(!slice.body.contains("fn mid"));

        let report = query_callers(&dir, "target", 2)?;
        assert!(report.direct_callers.iter().any(|c| c.symbol == "mid"));
        assert!(!report.direct_callers.iter().any(|c| c.symbol == "caller_a"));
        assert!(report
            .transitive_callers
            .iter()
            .any(|c| c.symbol == "caller_a"));
        assert_eq!(report.affected_files.len(), 2);
        assert_eq!(report.blast_radius_count, 2);

        let missing_args = VinyArgs {
            repo: dir.clone(),
            json: true,
            action: VinyAction::Body {
                file: PathBuf::from("src/lib.rs"),
                symbol: "does_not_exist".to_string(),
            },
        };
        assert_eq!(run_viny(missing_args, OutputMode::Json), 2);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    res
}
