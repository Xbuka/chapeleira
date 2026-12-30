use super::*;
use serde_json::{json, Value};

const DOC: &str = "---\nid: ADR-1\n---\n# Title\nintro\n\n## Decision\nkeep it\n";
const SPEC: &str = "id: CHA-S-1\ntitle: A spec\n";

fn read(path: &str) -> Result<String, String> {
    match path {
        "docs/adr/a.md" => Ok(DOC.to_string()),
        "docs/specs/s.yaml" => Ok(SPEC.to_string()),
        _ => Err(format!("missing {path}")),
    }
}

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

fn pack() -> Value {
    let sources: Vec<KnowledgeSource> = [("docs/adr/a.md", DOC), ("docs/specs/s.yaml", SPEC)]
        .iter()
        .filter_map(|(p, t)| build_source(p, t).ok())
        .collect();
    json!({
        "schema_version": "knowledge_pack/1",
        "pack_id": "chapeleira-repo-1",
        "version": pack_version(&sources),
        "repo": "chapeleira",
        "scope": "repo",
        "generated_at": now().format(TIME_FORMAT).to_string(),
        "ttl_days": 30,
        "redacted": true,
        "redaction_report": {"scanner": "gitleaks", "scanner_version": "8.28.0",
            "findings": 0, "report_sha256": "a".repeat(64)},
        "provenance": {"commit_sha": "abcdef1", "generator": "tempo-palavras"},
        "sources": sources,
    })
}

fn check(value: &Value, at: DateTime<Utc>, slice: Option<&str>) -> Result<KnowledgePack, String> {
    let parsed = parse_pack(&value.to_string(), at, slice)?;
    verify_sources(&parsed, read)?;
    Ok(parsed)
}

fn refused(edit: impl FnOnce(&mut Value)) -> String {
    let mut value = pack();
    edit(&mut value);
    check(&value, now(), None).err().unwrap_or_default()
}

#[test]
fn knowledge_accepts_a_faithful_pack() {
    let parsed = check(&pack(), now(), None);
    let titles: Vec<String> = parsed
        .map(|p| p.sources.into_iter().flat_map(|s| s.entries))
        .into_iter()
        .flatten()
        .map(|e| e.title)
        .collect();
    assert_eq!(titles, ["Title", "Decision", "A spec"]);
}

#[test]
fn knowledge_refuses_expired_or_future_packs() {
    let late = check(&pack(), now() + Duration::days(31), None);
    assert!(late.err().is_some_and(|e| e.contains("expired")));
    let early = check(&pack(), now() - Duration::days(1), None);
    assert!(early.err().is_some_and(|e| e.contains("future")));
}

#[test]
fn knowledge_refuses_unredacted_packs() {
    assert!(refused(|p| p["redacted"] = json!(false)).contains("redacted"));
    assert!(refused(|p| p["redaction_report"]["findings"] = json!(1)).contains("redacted"));
    assert!(!refused(|p| {
        if let Some(map) = p.as_object_mut() {
            map.remove("redaction_report");
        }
    })
    .is_empty());
}

#[test]
fn knowledge_refuses_tampered_packs() {
    for field in ["content", "title"] {
        let why = refused(|p| p["sources"][0]["entries"][1][field] = json!("drop it"));
        assert!(why.contains("edited"), "{field}: {why}");
    }
    assert!(refused(|p| p["sources"][0]["sha256"] = json!("0".repeat(64))).contains("edited"));
    assert!(refused(|p| p["sources"][0]["path"] = json!("docs/adr/../x.md")).contains("allowed"));
    assert!(refused(|p| p["sources"][0]["path"] = json!("src/main.rs")).contains("allowed"));
    assert!(refused(|p| p["sources"][0]["path"] = json!("docs/adr/b.md")).contains("missing"));
    assert!(refused(|p| p["version"] = json!("0".repeat(64))).contains("version"));
    assert!(!refused(|p| p["extra"] = json!(1)).is_empty());
}

#[test]
fn knowledge_enforces_slice_scope() {
    let mut value = pack();
    value["scope"] = json!("slice");
    assert!(check(&value, now(), None).is_err());
    value["slice_id"] = json!("CHA-S-1");
    assert!(check(&value, now(), Some("CHA-S-2")).is_err());
    assert!(check(&value, now(), None).is_err());
    assert!(check(&value, now(), Some("CHA-S-1")).is_ok());
}
