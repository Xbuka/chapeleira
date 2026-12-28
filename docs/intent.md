---
type: Intent
id: CHA-INT-001
title: "Repo Intent — chapeleira (Deterministic Engineering Floor)"
description: "Scope, non-goals, invariants, and distributed guardrail intent for chapeleira: capi, viny, caimana, indio, and thin host adapters."
repo: chapeleira
pause: false
rag_index: true
tags: [boiuna, chapeleira, intent, rust, guardrails, verify, indio]
related:
  - docs/vision/VISION.md
  - https://github.com/Xbuka/quilombo/blob/main/docs/intent.md
created: 2026-12-28
updated: 2026-12-28
---

# Repo Intent — `chapeleira`

> Local intent for **`chapeleira`**, governed by the global Boiuna direction in
> `Xbuka/quilombo` (`docs/intent.md`).

## 1. Purpose

Provide the fast, portable, **deterministic engineering floor** for every Boiuna repo and
any external repo attached during consulting or daily work — independent of which coding
agent is driving (Claude Code, Antigravity, Codex, OpenCode, Pi, or `escarlate/hugo`).

## 2. Core Outcomes

1. **Prevent slop without suffocating frontier agents:** distribute guardrails across native
   agent configs, native linters, AST diff ratchets, git hooks, OS sandboxes, CI, and
   lightweight boundary hooks (`capi`).
2. **Shrink agent context via AST:** serve minimal AST slices (symbol index, signatures,
   exact symbol body, callers/blast radius) and design-pattern hints deterministically
   (`viny`), and read/write contracts strictly via `indio` (target: read only from `main`,
   enforcing `{ path, symbol, kind, ast_hash }` anchors with zero line numbers).
3. **Prove changes honestly:** orchestrate bounded test/verify recipes across artifact types
   and emit real `run_record/1` + counterfactual verdicts + `blake3` receipts (`caimana`).

## 3. Non-Goals

- Never an agent runtime, model loop, or LLM caller (that belongs to `escarlate`).
- Never runs Medallion ETL, ML training, or qualitative LLM judging (that belongs to `tempo`).
- Never imposes one rigid preset on all repos; per-repo/per-app overrides live in
  `.harness/config.yaml` and `.harness/<app>/config.yaml`.
- Never blocks agents with uncalibrated academic rules without `mefisto` false-block tracking.
- Never uses in-process plugins/WASM/NIFs; extend via data and CLI/JSON.

## 4. Non-Negotiable Invariants

1. **Sans-IO pure core:** deterministic decision logic forbids `unsafe`, `.unwrap()`,
   `.expect()`, `panic!`, network calls, and filesystem/subprocess I/O.
2. **Fail-closed verification:** invalid config, schema drift, `0 tests run`, tampered
   receipts, or stale tree hashes exit non-zero (`1`/`2`; structured JSON deny for host APIs).
3. **Fixed security floor (non-configurable):** Bronze RO, taint checks, supply-chain audit,
   secret entropy / `gitleaks`, and `unsafe`/`eval`/CORS gates cannot be disabled.
4. **Honest `run_record/1`:** real latency, real cost when tokens/model are provided, real
   counterfactual verdict against baseline — never fabricated placeholders or unchecked `verified` claims.
5. **Budget & hygiene:** max file size ceiling `<= 750` lines formatted (`cargo fmt`,
   `clippy -D warnings`); zero secrets, IPs, hostnames, or local home paths in git or logs.
6. **Kill switch:** respect `pause: true` in `quilombo` global intent or local override.
7. **Zero line numbers in ADLC contracts:** `indio` and JSON Schema reject `file:line` /
   `#L123` references fail-closed in `Milestones`, `Specs`, `Tasks`, `ACs`, and `Reviews`,
   requiring `{ path, symbol, kind, ast_hash }` anchors.
