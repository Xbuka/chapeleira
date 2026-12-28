//! `hkit viny`: minimal AST slice queries (`symbols`, `body`, `callers`/blast radius).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::ast::extract_file_facts;
use crate::cli::{VinyAction, VinyArgs};
use crate::{
    canonical_repo, collect_repo_source_files, in_comment_or_string, rel, word_match_ranges,
};
use hkit_core::{OutputMode, SymbolSpan};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct VinySymbol {
    pub path: String,
    pub symbol: String,
    pub kind: String,
    pub signature: String,
    pub ast_hash: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct VinyBody {
    pub path: String,
    pub symbol: String,
    pub kind: String,
    pub signature: String,
    pub ast_hash: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct VinyCaller {
    pub path: String,
    pub symbol: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct VinyCallersReport {
    pub target: String,
    pub depth: usize,
    pub direct_callers: Vec<VinyCaller>,
    pub transitive_callers: Vec<VinyCaller>,
    pub affected_files: Vec<String>,
    pub blast_radius_count: usize,
}

fn short_blake3(slice: &str) -> String {
    blake3::hash(slice.as_bytes()).to_hex()[..16].to_string()
}

fn slice_span(src: &str, span: &SymbolSpan) -> String {
    let lines: Vec<&str> = src.lines().collect();
    let start = span.start_line.saturating_sub(1) as usize;
    let end = (span.end_line as usize).min(lines.len());
    if start >= end {
        return String::new();
    }
    lines[start..end].join("\n")
}

fn extract_signature(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_string()
}

fn infer_kind(span: &SymbolSpan, signature: &str) -> String {
    match span.kind.as_str() {
        "fn" | "def" | "function" => return "function".to_string(),
        "struct" | "enum" | "trait" | "class" | "interface" | "method" | "module" | "const" => {
            return span.kind.clone();
        }
        "" | "symbol" => {}
        other => return other.to_string(),
    }
    let tokens: Vec<&str> = signature.split_whitespace().collect();
    for tok in tokens {
        match tok {
            "fn" | "def" | "function" => return "function".to_string(),
            "struct" => return "struct".to_string(),
            "enum" => return "enum".to_string(),
            "trait" => return "trait".to_string(),
            "class" => return "class".to_string(),
            "interface" => return "interface".to_string(),
            "mod" => return "module".to_string(),
            "const" => return "const".to_string(),
            _ => {}
        }
    }
    "function".to_string()
}

fn resolve_target_path(repo: &Path, file: &Path) -> PathBuf {
    if file.is_absolute() {
        file.to_path_buf()
    } else {
        repo.join(file)
    }
}

pub(crate) fn query_symbols(
    repo: &Path,
    file: Option<&Path>,
    limit: usize,
) -> Result<Vec<VinySymbol>, String> {
    let repo_abs = canonical_repo(repo);
    let targets = if let Some(target) = file {
        let resolved = resolve_target_path(&repo_abs, target);
        if !resolved.is_file() {
            return Err(format!("file not found: {}", target.display()));
        }
        vec![resolved]
    } else {
        collect_repo_source_files(&repo_abs)
    };
    let mut out = Vec::new();
    for path in targets {
        let Ok(src) = fs::read_to_string(&path) else {
            continue;
        };
        let rel_p = rel(&repo_abs, &path);
        for span in extract_file_facts(&rel_p, &src).spans {
            let body = slice_span(&src, &span);
            let signature = extract_signature(&body);
            let kind = infer_kind(&span, &signature);
            out.push(VinySymbol {
                path: rel_p.clone(),
                symbol: span.name,
                kind,
                signature,
                ast_hash: short_blake3(&body),
            });
            if out.len() >= limit {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

pub(crate) fn query_body(repo: &Path, file: &Path, symbol: &str) -> Result<VinyBody, String> {
    let repo_abs = canonical_repo(repo);
    let resolved = resolve_target_path(&repo_abs, file);
    if !resolved.is_file() {
        return Err(format!("file not found: {}", file.display()));
    }
    let src = fs::read_to_string(&resolved)
        .map_err(|e| format!("failed to read {}: {e}", file.display()))?;
    let rel_p = rel(&repo_abs, &resolved);
    let span = extract_file_facts(&rel_p, &src)
        .spans
        .into_iter()
        .find(|s| s.name == symbol)
        .ok_or_else(|| format!("symbol '{symbol}' not found in {rel_p}"))?;
    let body = slice_span(&src, &span);
    let signature = extract_signature(&body);
    let kind = infer_kind(&span, &signature);
    Ok(VinyBody {
        path: rel_p,
        symbol: span.name,
        kind,
        signature,
        ast_hash: short_blake3(&body),
        body,
    })
}

struct CachedSource {
    rel_p: String,
    src: String,
    spans: Vec<SymbolSpan>,
}

fn find_enclosing_span(spans: &[SymbolSpan], line_no: u32) -> Option<&SymbolSpan> {
    spans
        .iter()
        .filter(|s| s.start_line <= line_no && line_no <= s.end_line)
        .min_by_key(|s| s.end_line.saturating_sub(s.start_line))
}

fn direct_callers_for(sources: &[CachedSource], target: &str) -> BTreeSet<VinyCaller> {
    let mut callers = BTreeSet::new();
    for entry in sources {
        let ext = Path::new(&entry.rel_p)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        for (idx, line) in entry.src.lines().enumerate() {
            let line_no = (idx + 1) as u32;
            let matches = word_match_ranges(line, target);
            if matches.is_empty() {
                continue;
            }
            if matches
                .iter()
                .all(|(start, _)| in_comment_or_string(line, *start, ext))
            {
                continue;
            }
            if let Some(span) = find_enclosing_span(&entry.spans, line_no) {
                if span.name != target {
                    let sig = extract_signature(&slice_span(&entry.src, span));
                    callers.insert(VinyCaller {
                        path: entry.rel_p.clone(),
                        symbol: span.name.clone(),
                        kind: infer_kind(span, &sig),
                    });
                }
            } else {
                callers.insert(VinyCaller {
                    path: entry.rel_p.clone(),
                    symbol: "<module>".to_string(),
                    kind: "module".to_string(),
                });
            }
        }
    }
    callers
}

pub(crate) fn query_callers(
    repo: &Path,
    target: &str,
    depth: usize,
) -> Result<VinyCallersReport, String> {
    if target.trim().is_empty() {
        return Err("symbol must be non-empty".to_string());
    }
    let repo_abs = canonical_repo(repo);
    let mut sources = Vec::new();
    for path in collect_repo_source_files(&repo_abs) {
        let Ok(src) = fs::read_to_string(&path) else {
            continue;
        };
        let rel_p = rel(&repo_abs, &path);
        let spans = extract_file_facts(&rel_p, &src).spans;
        sources.push(CachedSource { rel_p, src, spans });
    }

    let mut memo: BTreeMap<String, BTreeSet<VinyCaller>> = BTreeMap::new();
    let direct_set = direct_callers_for(&sources, target);
    memo.insert(target.to_string(), direct_set.clone());

    let mut seen_symbols: BTreeSet<String> = BTreeSet::new();
    seen_symbols.insert(target.to_string());
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    for c in &direct_set {
        if c.symbol != "<module>" && seen_symbols.insert(c.symbol.clone()) {
            queue.push_back((c.symbol.clone(), 1));
        }
    }

    let mut transitive_set: BTreeSet<VinyCaller> = BTreeSet::new();
    while let Some((sym, level)) = queue.pop_front() {
        if level >= depth {
            continue;
        }
        let next = memo
            .entry(sym.clone())
            .or_insert_with(|| direct_callers_for(&sources, &sym))
            .clone();
        for c in next {
            if !direct_set.contains(&c) {
                transitive_set.insert(c.clone());
            }
            if c.symbol != "<module>" && seen_symbols.insert(c.symbol.clone()) {
                queue.push_back((c.symbol, level + 1));
            }
        }
    }

    let mut affected: BTreeSet<String> = BTreeSet::new();
    for c in direct_set.iter().chain(transitive_set.iter()) {
        affected.insert(c.path.clone());
    }
    let direct_callers: Vec<VinyCaller> = direct_set.into_iter().collect();
    let transitive_callers: Vec<VinyCaller> = transitive_set.into_iter().collect();
    let affected_files: Vec<String> = affected.into_iter().collect();
    let blast_radius_count = direct_callers.len() + transitive_callers.len();

    Ok(VinyCallersReport {
        target: target.to_string(),
        depth,
        direct_callers,
        transitive_callers,
        affected_files,
        blast_radius_count,
    })
}

fn emit_json<T: Serialize>(value: &T) -> u8 {
    match serde_json::to_string_pretty(value) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("FAIL [viny] JSON serialization error: {e}");
            2
        }
    }
}

pub(crate) fn run_viny(args: VinyArgs, mode: OutputMode) -> u8 {
    let as_json = args.json || mode == OutputMode::Json;
    match args.action {
        VinyAction::Symbols { file, limit } => {
            match query_symbols(&args.repo, file.as_deref(), limit) {
                Ok(symbols) if as_json => emit_json(&symbols),
                Ok(symbols) => {
                    for s in symbols {
                        println!(
                            "{} :: {} ({}, {}) — {}",
                            s.path, s.symbol, s.kind, s.ast_hash, s.signature
                        );
                    }
                    0
                }
                Err(e) => {
                    eprintln!("FAIL [viny] {e}");
                    2
                }
            }
        }
        VinyAction::Body { file, symbol } => match query_body(&args.repo, &file, &symbol) {
            Ok(slice) if as_json => emit_json(&slice),
            Ok(slice) => {
                println!(
                    "{} :: {} ({}, {})",
                    slice.path, slice.symbol, slice.kind, slice.ast_hash
                );
                println!("{}", slice.body);
                0
            }
            Err(e) => {
                eprintln!("FAIL [viny] {e}");
                2
            }
        },
        VinyAction::Callers { symbol, depth } => match query_callers(&args.repo, &symbol, depth) {
            Ok(report) if as_json => emit_json(&report),
            Ok(report) => {
                println!(
                    "target: {} (depth={}, blast_radius={})",
                    report.target, report.depth, report.blast_radius_count
                );
                for c in &report.direct_callers {
                    println!("  direct: {} :: {} ({})", c.path, c.symbol, c.kind);
                }
                for c in &report.transitive_callers {
                    println!("  transitive: {} :: {} ({})", c.path, c.symbol, c.kind);
                }
                0
            }
            Err(e) => {
                eprintln!("FAIL [viny] {e}");
                2
            }
        },
    }
}

#[cfg(test)]
#[path = "viny_tests.rs"]
mod tests;
