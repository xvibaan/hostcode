//! V13 inbuilt model slot. Original, zero dependencies.
//! Host ka apna model yahan baithega jab benchmark pass kare;
//! tab tak slot khali, koi nakli model claim nahi. API-first barkarar.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKind { Inbuilt, Local, Cloud }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSlot {
    pub id: &'static str,
    pub kind: SlotKind,
    pub endpoint: &'static str,
    pub env_key: Option<&'static str>,
    pub ready: bool,
}

pub fn default_slots() -> Vec<ModelSlot> {
    vec![
        ModelSlot { id: "host-inbuilt", kind: SlotKind::Inbuilt, endpoint: "", env_key: None, ready: false },
        ModelSlot { id: "ollama-local", kind: SlotKind::Local, endpoint: "http://127.0.0.1:11434", env_key: None, ready: false },
        ModelSlot { id: "gemini-api", kind: SlotKind::Cloud, endpoint: "https://generativelanguage.googleapis.com", env_key: Some("GEMINI_API_KEY"), ready: false },
        ModelSlot { id: "openai-api", kind: SlotKind::Cloud, endpoint: "https://api.openai.com", env_key: Some("OPENAI_API_KEY"), ready: false },
        ModelSlot { id: "anthropic-api", kind: SlotKind::Cloud, endpoint: "https://api.anthropic.com", env_key: Some("ANTHROPIC_API_KEY"), ready: false },
    ]
}

/// Fail-closed chayan: offline me cloud kabhi nahi, inbuilt ready
/// na ho to use kabhi chuna nahi jata.
pub fn pick_slot<'a>(slots: &'a [ModelSlot], offline: bool, pinned: Option<&str>) -> Option<&'a ModelSlot> {
    if let Some(id) = pinned {
        return slots.iter().find(|s| s.id == id && s.ready && !(offline && s.kind == SlotKind::Cloud));
    }
    slots.iter().find(|s| s.ready && !(offline && s.kind == SlotKind::Cloud))
}

/// Evidence required before the inbuilt slot may flip ready.
/// Fail-closed: full benchmark set (60 + 120 = 180 cases minimum),
/// every case passed, and explicit owner approval. Anything less
/// keeps the slot not-ready; there is no partial-credit claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkEvidence {
    pub passed: usize,
    pub total: usize,
    pub owner_approved: bool,
}

pub fn inbuilt_ready(ev: Option<BenchmarkEvidence>) -> bool {
    match ev {
        Some(e) => e.total >= 180 && e.passed == e.total && e.owner_approved,
        None => false,
    }
}

/// Local endpoint sirf loopback; bahar ka pata reject.
pub fn local_endpoint_ok(url: &str) -> bool {
    url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inbuilt_slot_present_but_not_ready() {
        let s = default_slots();
        let i = s.iter().find(|x| x.id == "host-inbuilt").unwrap();
        assert_eq!(i.kind, SlotKind::Inbuilt);
        assert!(!i.ready, "benchmark pass bina inbuilt ready claim nahi");
    }
    #[test]
    fn inbuilt_ready_needs_full_evidence() {
        assert!(!inbuilt_ready(None));
        let full = BenchmarkEvidence { passed: 180, total: 180, owner_approved: true };
        assert!(inbuilt_ready(Some(full)));
        assert!(!inbuilt_ready(Some(BenchmarkEvidence { passed: 179, ..full })));
        assert!(!inbuilt_ready(Some(BenchmarkEvidence { passed: 60, total: 60, ..full })));
        assert!(!inbuilt_ready(Some(BenchmarkEvidence { owner_approved: false, ..full })));
    }
    #[test]
    fn offline_never_picks_cloud() {
        let mut s = default_slots();
        for x in &mut s { x.ready = true; }
        s.retain(|x| x.kind == SlotKind::Cloud);
        assert!(pick_slot(&s, true, None).is_none());
        assert!(pick_slot(&s, false, None).is_some());
    }
    #[test]
    fn pinned_unready_rejected() {
        let s = default_slots();
        assert!(pick_slot(&s, false, Some("host-inbuilt")).is_none());
    }
    #[test]
    fn local_loopback_only() {
        assert!(local_endpoint_ok("http://127.0.0.1:11434"));
        assert!(!local_endpoint_ok("http://example.com:11434"));
    }
}
