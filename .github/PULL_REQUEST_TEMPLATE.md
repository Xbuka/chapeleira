<!-- chapeleira PR template: deterministic floor (capi, viny, caimana, indio) + Rust core + thin Bun/TS adapters. Keep concise; full audit detail lives in PR Artifacts (`Contract` + mandatory `Proof`). -->

## Intent & Spec Traceability
- **Milestone / Spec / Task:** `<CHA-M-... / CHA-S-... / CHA-T-...>` (Issue/Link)
- **Why:** <1–2 sentences on the deterministic floor problem solved and ecosystem impact>

## Execution & Routing Summary
- **Agent / Model:** <e.g., Claude / Codex / Antigravity / grio>
- **Cost / Run Record:** <`record_id`, `cache_mode`, `counterfactual`, USD or `N/A — deterministic/local`>
- **Scope:** <Affected `crates/`, `adapters/`, `.harness/`, or AST symbols — no line numbers>
- **Key Decisions:** <Non-obvious design, ratchet, or Sans-IO boundary choices>

## Risk & Review Focus (Where to Look)
- **Blast Radius:** <Low / Medium / High — downstream hooks, verify gates, or host adapters>
- **Security & Auth Impact:** <Fixed security floor, `unsafe`/`eval` = 0, secret scan, Bronze RO probes>
- **Uncertainties / Trade-offs:** <Rule `false_block` trade-offs, local schema migration notes, or deferred items>

## Verification & Gates

### Core (Required)
- [ ] Rust checks passed (`cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo nextest run --workspace`)
- [ ] Adapter tests passed (`bun test adapters/`)
- [ ] Spec ACs, ADLC contracts & `gitleaks` passed (`validate_adlc.ts && gitleaks detect`)
- [ ] PR Artifacts published: `Contract` + **mandatory `Proof`** (HEAD SHA)

### Extended Layers (Required only when declared in Spec `verify_layers` — else `N/A`)
| Layer | Status | Command / Proof Artifact |
| --- | --- | --- |
| Contract / Schema (`run_record/1`, CLI black-box) | `PASS` / `N/A` | |
| Counterfactual Dogfood (`hkit run-record`, `HKIT_CACHE=off`) | `PASS` / `N/A` | |
| Property / Fuzz (`proptest`) | `PASS` / `N/A` | |
| Mutation (`cargo-mutants`) | `PASS` / `N/A` | |
| Performance (`hyperfine`) | `PASS` / `N/A` | |
| Security / Sandbox (Seatbelt, taint, `cargo-deny`) | `PASS` / `N/A` | |
| Formal Verification (`Kani` / `Verus` / `Creusot`) | `PASS` / `N/A` | |
| Release Dry-Run (`milestone_release.ts --dry-run` + `SHA256SUMS`) | `PASS` / `N/A` | |
