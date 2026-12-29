---
type: Vision
id: CHA-VIS-001
title: "Repo Vision — chapeleira (The Four Pixies)"
description: "Architecture and data flows for capi, viny, caimana, indio, thin Bun/TS host adapters, anti-slop ratchet, and the indio read-from-main contract."
repo: chapeleira
rag_index: true
tags: [boiuna, chapeleira, vision, capi, viny, caimana, indio, rust]
related:
  - docs/intent.md
  - https://github.com/Xbuka/quilombo/blob/main/docs/vision/VISION.md
created: 2026-12-28
updated: 2026-12-28
---

# Repo Vision — `chapeleira`

> *A Comissão Chapeleira* (Book 2): the four **Pixies** resist forced uniformity and slop
> with deterministic ethics, crisp intelligence, adaptive verification, and structured knowledge.

## 1. Internal Architecture & Modules

| App (Pixie) | Responsibility | Key Contracts / Outputs |
| --- | --- | --- |
| **`capi`** | Distributed guardrails: generates/syncs native agent configs, git hooks, fixed security floor, configurable diff ratchet (`.harness/<app>/config.yaml`), and lightweight boundary hooks + 3x circuit breaker | PASS/FAIL + rule-fire events for `tempo/mefisto` |
| **`viny`** | `intel`: `tree-sitter` (SCIP/LSP when available) AST-driven token economy — serves minimal AST slices (symbol index, signatures, exact symbol body, callers/blast radius), co-change hotspots, JIT session context from Gold, and deterministic design-pattern hints (metric + value + threshold + pattern) | Minimal AST slices + actionable hints (never whole-file dumps) |
| **`caimana`** | `verify` gate across test layers (not only E2E): runs bounded recipes per artifact type, emits real `run_record/1`, computes counterfactual verdict (`IMPROVED/REGRESSED/UNCHANGED`), binds `blake3` receipts | `run_record/1` + `evidence_receipt` + OTLP JSONL |
| **`indio`** | Deterministic contracts/docs CLI: validates pure-YAML ADLC files (`Milestones`, `Specs`, `Tasks`, `ACs`) requiring `{ path, symbol, kind, ast_hash }` anchors and rejecting line numbers (`file:line` / `#L123`) fail-closed; updates views in CI post-merge on `main`; reads **strictly from `main`** behind a Port/Adapter | Compact JSON queries + generated review views |
| **`adapters/`** | Thin Bun/TS lifecycle glue for Claude Code, Antigravity, Codex, OpenCode, and Pi; zero gate policy duplicated outside Rust | Hook payloads / tool hints / trace propagation |

## 2. Guardrail & Feedback Architecture

```mermaid
flowchart LR
    subgraph CFG["Config and Packs"]
        H["Repo .harness/config.yaml + .harness/app override"]
        P["Language packs (rust, python, ts, elixir)"]
    end

    subgraph PIX["chapeleira (Rust Sans-IO + CLI + Bun/TS adapters)"]
        CAPI["capi (agent configs, native linters, githooks, AST ratchet, security)"]
        VINY["viny (AST intel + design-pattern hints)"]
        CAIM["caimana (multi-layer verify + real run_record/1 + blake3)"]
        INDI["indio (YAML contract CLI, reads main only)"]
    end

    subgraph MEF["tempo/mefisto (Gold feedback)"]
        SCORE["Rule score (fire, false_block, cost)"]
        JIT["Session JIT index"]
    end

    H --> CAPI
    P --> CAPI
    CAPI -->|"fire events"| SCORE
    SCORE -.->|"tune or prune thresholds"| H
    JIT -->|"compact facts"| VINY
    CAPI --> VINY
    CAIM -->|"run_record/1 + OTLP"| SCORE
```

### Anti-Slop Scope (Ratchet on Diff)
- **Architecture & coupling:** `LCOM4`, `Ce`, `Instability`, `DIT`, `Demeter`, cycles (pack-scoped, project-configurable).
- **Structural readability (6 metrics):** identifier entropy, nesting `<= 3`, effective SLOC/fn `<= 30`, variable live range `<= 15`, arity `<= 3` (no positional booleans), magic literals `= 0` (`0, 1, -1` exempt); block inline body comments and echo comments (Jaccard `> 0.45`), allowing only `SAFETY:`, `INVARIANT:`, `WORKAROUND: <link>`, and public API docs (`///`, `/**`).
- **Fixed security floor (non-configurable):** taint, supply chain allowlist + audit, secret entropy / `gitleaks`, `unsafe`/`eval`/CORS `= 0` without `// SAFETY:`, Bronze RO.

## 3. Assisted Frontier-Agent Flow

```mermaid
sequenceDiagram
    participant Dev as Owner
    participant Ag as Frontier Agent
    participant Indio as chapeleira/indio (main)
    participant Viny as chapeleira/viny
    participant Caim as chapeleira/caimana
    participant Mef as tempo/mefisto

    Dev->>Ag: Task + skill preference (north, not straitjacket)
    Ag->>Indio: Query task/spec contract (AST/symbol anchor)
    Indio-->>Ag: Compact JSON from main (zero raw-doc read)
    Ag->>Viny: Query symbols and blast radius
    Viny-->>Ag: Minimal JIT context
    Ag->>Ag: Edit vertical slice (no comment-slop)
    Ag->>Caim: verify --diff --ratchet (multi-layer recipes)
    alt Check fails
        Caim-->>Ag: Deterministic hint (metric, value, threshold, pattern)
        Ag->>Ag: Fix with fast feedback
    else Check passes
        Caim-->>Ag: Real run_record/1 + counterfactual verdict + blake3 receipt
        Caim-->>Mef: Append run_record/1 + OTLP JSONL
    end
```

## 4. `indio` Contract (Target State)

- **Write path:** PR updates pure-YAML contract files validated by JSON Schema from
  `quilombo`; after merge, CI executes `indio` on `main` to regenerate deterministic views.
- **Read path:** `indio` serves queries **only from `main`** (plus live lease metadata from
  GitHub Plane 2 when requested) behind a Port/Adapter interface so future sources swap
  without changing agent workflows.
- **No line numbers — fail-closed AST anchors:** `indio` and JSON Schema reject any
  `file:line` / `#L123` reference in `Milestones`, `Specs`, `Tasks`, `ACs`, and `Reviews`,
  requiring `{ path, symbol, kind, ast_hash }` so merges never break references.

## 5. Pruning Direction (from Existing Code)

- Remove orphaned `.harness/apps/cavaco` and `.harness/projects/orchestrator` leftovers.
- Replace duplicated local `schemas/` copies with the single canonical source in `quilombo`.
- Harden `run_record` (real Rust tests, real latency measurement, `list`/`show`, true
  counterfactual JSON verdict, honest `BC-1` cache-off check).
- Keep the 2-crate discipline (`hkit-core` Sans-IO + thin CLI shell) until a measured need
  justifies any split.

## Horizons

| Horizon | Meaning |
| --- | --- |
| **V1** | Inherited hkit scope |
| **V2** | Inherited hkit follow-ups |
