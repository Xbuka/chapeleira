# chapeleira — Agent Entrypoint (< 1 page)

- **Brain:** `Xbuka/lago` (`ref: main`) — read `AGENTS.md`, `STATUS.md`, `REVIEW.md`, `docs/glossary.yaml` (matched terms only), and `docs/adr/ADR-004-alpha-snapshot-and-beta-backlog.md`.
- **Role:** Deterministic engineering floor (`capi`, `viny`, `caimana`, `indio`) — Rust core (`hkit-core` Sans-IO + `hkit-cli`) + thin Bun/TS host adapters.

## Commands
- Rust format & lint: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings`
- Rust tests: `sh scripts/nextest.sh && cargo test --workspace --doc -q` (in an agent sandbox the autoresearch suites are not run; CI runs them on macOS)
- Adapters: `mise x bun@1.4.4 -- bun test adapters/`
- Dogfood record: `HKIT_CACHE=off ./target/debug/hkit run-record --repo . --acceptance "true" --attempt 1 --provider none --model none`
- Secret scan: `gitleaks detect --no-git --source . --config .gitleaks.toml --no-banner --redact`

## Conventions & Guardrails
- PR-only into `main` with Option A PR Artifacts (`Contract` + mandatory HEAD-pinned `Proof`, `Review`, `Decisions`).
- Never add unknown keys to `.harness/config.yaml` (`#[serde(deny_unknown_fields)]`).
- **AST anchors only** (zero line numbers in specs/tasks/reviews); zero secrets or local home paths.
- **2-mistake rule:** add a line here only after an agent repeats the same mistake twice.

## Things Agents Get Wrong
- Canonical Plane 1 & `run_record/1` schemas live in `Xbuka/lago/schemas/`; do not re-duplicate `run_record.schema.json` locally.
- Run `hkit run-record` with `HKIT_CACHE=off` for honest baselines; never fabricate cost/latency numbers.
