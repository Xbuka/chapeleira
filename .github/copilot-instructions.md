# Copilot Code Review Instructions — `chapeleira`

Follow the shared policy in `Xbuka/lago/REVIEW.md` (`ref: main`). Humans remain accountable for merge approval; automated findings are advisory.

## Repository Role & Invariants
- **`chapeleira`** is the deterministic engineering floor (Rust Sans-IO `hkit-core` + `hkit-cli` + thin Bun/TS adapters) housing `capi`, `viny`, `caimana`, and `indio`.
- **Rust strictness:** `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` — zero `.unwrap()`, `.expect()`, or `panic!()` including in tests.
- **Slop budget:** keep `.rs` files within `slop_budget.max_file_lines` (`750`) and workspace crates at `max_crates` (`2`).
- **AST anchors only:** zero line numbers in Plane 1 YAML contracts, PR descriptions, or PR artifacts.
- **Register every new `HG-*` code** in `crates/hkit-core/src/feature_catalog.json`.
- **Zero secrets or personal local home paths** in committed code, fixtures, or PR artifacts.

## Passes (Tag Every Finding)
- **Bugs:** logic errors, broken edge cases, non-`main` `indio` reads, AST slicing regressions, missing fail-closed exits.
- **Security:** path traversal, sandbox escapes, leaked `GITHUB_TOKEN`/`GH_TOKEN`, Bronze RO bypasses, `unsafe`/`eval`/CORS, workflow permission widening.
- **Compliance:** diff matches `Contract` (Intent, Spec, ACs, AST anchors, `verify_layers`), `lago/REVIEW.md`, and `lago/docs/glossary.yaml` terminology.

## Severity & Noise Cap
- Distinguish **Important** (breaks behavior, weakens tests/Bronze RO/sandbox, leaks data/paths, violates invariants) vs **Nit** (minor polish).
- Report at most **5 nits** per pull request; summarize extras as a count.
- Do **not** report formatting/lint issues already enforced by `cargo fmt`, `clippy`, `gitleaks`, generated files, `target/`, `.storage/`, or legacy debt listed in `ADR-004` unless touched by the diff.
