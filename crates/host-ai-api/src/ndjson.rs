//! NDJSON agent API: one JSON object per line on stdin/stdout, so any
//! frontend (GUI, web, phone) can drive the same agent core.
//! Commands: {"cmd":"plan","goal":"..."} {"cmd":"providers"}
//!           {"cmd":"models"} {"cmd":"ping"}
//! Unknown commands fail closed with an error event, never a crash.

use crate::agent::{cpu_cores, system_ram_gib, Mission};
use crate::provider::{is_configured, json_escape, CATALOG};
use crate::{local_tier, redact, tier_spec, thread_cap};

pub fn event(kind: &str, text: &str) -> String {
    format!("{{\"event\":\"{}\",\"text\":\"{}\"}}", json_escape(kind), json_escape(&redact(text)))
}

fn field(json: &str, key: &str) -> Option<String> {
    crate::provider::extract_text(json, key)
}

/// Handle one NDJSON command line, return NDJSON event lines.
pub fn handle(line: &str) -> Vec<String> {
    let line = line.trim();
    if line.is_empty() { return vec![]; }
    match field(line, "cmd").as_deref() {
        Some("ping") => vec![event("pong", "hostcode agent ready")],
        Some("providers") => CATALOG.iter().map(|p| event("provider",
            &format!("{} configured={} model={}", p.id, is_configured(p), p.default_model))).collect(),
        Some("models") => {
            let ram = system_ram_gib().unwrap_or(0);
            let (model, ctx) = tier_spec(local_tier(ram));
            vec![event("models", &format!("ram={ram}GiB tier={:?} local={model} context={ctx} threads={}",
                local_tier(ram), thread_cap(cpu_cores())))]
        }
        Some("plan") => {
            let goal = field(line, "goal").unwrap_or_default();
            if goal.trim().is_empty() { return vec![event("error", "plan needs a goal")]; }
            let m = Mission::plan(&goal);
            let mut out: Vec<String> = m.steps.iter().enumerate().map(|(i, s)|
                event("step", &format!("{}. [{:?}] {} (needs {:?})", i + 1, s.phase, s.title, s.capability))).collect();
            out.push(event("done", "plan ready; edits staged, trust required to apply"));
            out
        }
        _ => vec![event("error", "unknown cmd (fail-closed)")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn ping_pong() { assert!(handle(r#"{"cmd":"ping"}"#)[0].contains("pong")); }
    #[test] fn plan_events() {
        let v = handle(r#"{"cmd":"plan","goal":"fix bug"}"#);
        assert_eq!(v.len(), 6); assert!(v[0].contains("Plan")); assert!(v[5].contains("done"));
    }
    #[test] fn unknown_fail_closed() { assert!(handle(r#"{"cmd":"rm"}"#)[0].contains("error")); }
    #[test] fn empty_and_goal_missing() {
        assert!(handle("  ").is_empty());
        assert!(handle(r#"{"cmd":"plan"}"#)[0].contains("error"));
    }
    #[test] fn providers_listed_no_keys() {
        let v = handle(r#"{"cmd":"providers"}"#);
        assert_eq!(v.len(), CATALOG.len());
        assert!(!v.join(" ").contains("sk-"));
    }
}
