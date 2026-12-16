//! Agent mission loop: Plan -> Tool -> Verify -> Review.
//! Edits are staged proposals, never silent. Every step needs the trust
//! gate for its capability; write/terminal/network stay HOLD without it.

use crate::{AiError, Capability, TrustGate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase { Plan, Tool, Verify, Review, Done, Blocked }

#[derive(Debug, Clone)]
pub struct Step { pub title: String, pub capability: Capability, pub phase: Phase }

#[derive(Debug, Clone)]
pub struct Mission {
    pub goal: String,
    pub steps: Vec<Step>,
    pub cursor: usize,
}
impl Mission {
    /// Deterministic plan skeleton the model fills in; phases always in
    /// Plan/Tool/Verify/Review order so verification cannot be skipped.
    pub fn plan(goal: &str) -> Self {
        let g = goal.trim();
        let steps = vec![
            Step { title: format!("Plan: {g}"), capability: Capability::Read, phase: Phase::Plan },
            Step { title: "Read workspace context".into(), capability: Capability::Read, phase: Phase::Tool },
            Step { title: "Stage edit proposal (diff, not applied)".into(), capability: Capability::Write, phase: Phase::Tool },
            Step { title: "Verify: run tests".into(), capability: Capability::Terminal, phase: Phase::Verify },
            Step { title: "Review proof card with user".into(), capability: Capability::Read, phase: Phase::Review },
        ];
        Self { goal: g.to_string(), steps, cursor: 0 }
    }
    pub fn current(&self) -> Option<&Step> { self.steps.get(self.cursor) }
    /// Advance one step if the gate allows its capability; else Blocked.
    pub fn advance(&mut self, gate: &TrustGate) -> Result<Phase, AiError> {
        let step = self.current().ok_or(AiError::Invalid("mission done".into()))?;
        gate.check(step.capability)?;
        let phase = step.phase;
        self.cursor += 1;
        Ok(if self.cursor >= self.steps.len() { Phase::Done } else { phase })
    }
    pub fn is_done(&self) -> bool { self.cursor >= self.steps.len() }
}

/// A staged edit: shown as a diff, applied only on explicit approval.
#[derive(Debug, Clone)]
pub struct Proposal { pub path: String, pub before: String, pub after: String, pub approved: bool }
impl Proposal {
    pub fn new(path: &str, before: &str, after: &str) -> Self {
        Self { path: path.into(), before: before.into(), after: after.into(), approved: false }
    }
    pub fn diff(&self) -> String {
        let mut out = format!("--- {}\n+++ {}\n", self.path, self.path);
        for l in self.before.lines() { out.push_str(&format!("-{l}\n")); }
        for l in self.after.lines() { out.push_str(&format!("+{l}\n")); }
        out
    }
    /// Apply returns the new content only when approved AND write-trusted.
    pub fn apply(&self, gate: &TrustGate) -> Result<&str, AiError> {
        gate.check(Capability::Write)?;
        if !self.approved { return Err(AiError::TrustDenied); }
        Ok(&self.after)
    }
}

/// Proof card: what was done, what passed, what is still unproven.
#[derive(Debug, Clone, Default)]
pub struct ProofCard { pub done: Vec<String>, pub passed: Vec<String>, pub unproven: Vec<String> }
impl ProofCard {
    pub fn render(&self) -> String {
        let mut s = String::from("PROOF CARD\n");
        for d in &self.done { s.push_str(&format!("done: {d}\n")); }
        for p in &self.passed { s.push_str(&format!("pass: {p}\n")); }
        for u in &self.unproven { s.push_str(&format!("unproven: {u}\n")); }
        s
    }
}

/// Background task queue: FIFO, bounded, no loop — one mission at a time.
#[derive(Debug, Default)]
pub struct MissionQueue { queue: Vec<Mission>, pub cap: usize }
impl MissionQueue {
    pub fn new(cap: usize) -> Self { Self { queue: vec![], cap } }
    pub fn push(&mut self, m: Mission) -> Result<(), AiError> {
        if self.queue.len() >= self.cap { return Err(AiError::Invalid("queue full".into())); }
        self.queue.push(m); Ok(())
    }
    pub fn next(&mut self) -> Option<Mission> {
        if self.queue.is_empty() { None } else { Some(self.queue.remove(0)) }
    }
    pub fn len(&self) -> usize { self.queue.len() }
}

/// System RAM in GiB from /proc/meminfo (Linux); None elsewhere.
pub fn system_ram_gib() -> Option<u32> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some((kb / 1024 / 1024) as u32);
        }
    }
    None
}
pub fn cpu_cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn plan_phases_ordered() {
        let m = Mission::plan("fix bug");
        assert_eq!(m.steps.first().unwrap().phase, Phase::Plan);
        assert_eq!(m.steps.last().unwrap().phase, Phase::Review);
        assert!(m.steps.iter().any(|s| s.phase == Phase::Verify));
    }
    #[test] fn read_only_gate_blocks_write_step() {
        let mut m = Mission::plan("x");
        let g = TrustGate::read_only();
        assert!(m.advance(&g).is_ok()); assert!(m.advance(&g).is_ok());
        assert!(m.advance(&g).is_err()); // staged edit needs write trust
        assert!(!m.is_done());
    }
    #[test] fn full_trust_completes() {
        let mut m = Mission::plan("x");
        let g = TrustGate { read: true, write: true, terminal: true, network: false };
        while !m.is_done() { m.advance(&g).unwrap(); }
    }
    #[test] fn proposal_never_silent() {
        let mut p = Proposal::new("a.rs", "old", "new");
        let g = TrustGate { write: true, ..Default::default() };
        assert!(p.apply(&g).is_err()); // not approved
        p.approved = true;
        assert_eq!(p.apply(&g).unwrap(), "new");
        assert!(p.apply(&TrustGate::read_only()).is_err());
        assert!(p.diff().contains("-old") && p.diff().contains("+new"));
    }
    #[test] fn queue_bounded_fifo() {
        let mut q = MissionQueue::new(1);
        q.push(Mission::plan("a")).unwrap();
        assert!(q.push(Mission::plan("b")).is_err());
        assert_eq!(q.next().unwrap().goal, "a");
    }
    #[test] fn proof_card_renders() {
        let c = ProofCard { done: vec!["x".into()], passed: vec!["t".into()], unproven: vec!["live".into()] };
        let r = c.render(); assert!(r.contains("pass: t") && r.contains("unproven: live"));
    }
    #[test] fn hardware_probe_sane() { assert!(cpu_cores() >= 1); }
}
