//! Agent runtime (V14): bounded, checkpointable mission execution.
//! Original design: one mission at a time, hard step budget, cancel
//! token checked every step, event log for the proof card, and a
//! checkpoint string that can resume exactly where it stopped.
//! Fail-closed: a step whose capability the gate denies stops the
//! run as Blocked — it is never skipped silently.

use crate::agent::{Mission, Phase, ProofCard};
use crate::{AiError, CancelToken, TrustGate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState { Running, Done, Blocked, Cancelled, BudgetExhausted }

#[derive(Debug, Clone)]
pub struct Runtime {
    pub mission: Mission,
    pub budget: usize,
    pub spent: usize,
    pub events: Vec<String>,
    pub state: RunState,
}

impl Runtime {
    pub fn new(goal: &str, budget: usize) -> Self {
        Self { mission: Mission::plan(goal), budget: budget.max(1),
               spent: 0, events: Vec::new(), state: RunState::Running }
    }

    /// Run until done/blocked/cancelled/budget. Returns final state.
    pub fn run(&mut self, gate: &TrustGate, cancel: &CancelToken) -> RunState {
        loop {
            if cancel.is_cancelled() { self.state = RunState::Cancelled; break; }
            if self.mission.is_done() { self.state = RunState::Done; break; }
            if self.spent >= self.budget { self.state = RunState::BudgetExhausted; break; }
            let title = self.mission.current().map(|s| s.title.clone()).unwrap_or_default();
            match self.mission.advance(gate) {
                Ok(phase) => {
                    self.spent += 1;
                    self.events.push(format!("step {} ok [{phase:?}] {title}", self.spent));
                    if phase == Phase::Done { self.state = RunState::Done; break; }
                }
                Err(AiError::TrustDenied) => {
                    self.events.push(format!("blocked (trust) at: {title}"));
                    self.state = RunState::Blocked; break;
                }
                Err(e) => {
                    self.events.push(format!("error at {title}: {e}"));
                    self.state = RunState::Blocked; break;
                }
            }
        }
        self.state
    }

    /// Checkpoint: goal|cursor|spent — resume never replays done steps.
    pub fn checkpoint(&self) -> String {
        format!("{}|{}|{}", self.mission.goal.replace('|', "/"), self.mission.cursor, self.spent)
    }

    pub fn resume(checkpoint: &str, budget: usize) -> Result<Self, AiError> {
        let parts: Vec<&str> = checkpoint.rsplitn(3, '|').collect();
        if parts.len() != 3 { return Err(AiError::Invalid("bad checkpoint".into())); }
        let spent: usize = parts[0].parse().map_err(|_| AiError::Invalid("bad spent".into()))?;
        let cursor: usize = parts[1].parse().map_err(|_| AiError::Invalid("bad cursor".into()))?;
        let mut rt = Self::new(parts[2], budget);
        if cursor > rt.mission.steps.len() { return Err(AiError::Invalid("cursor past end".into())); }
        rt.mission.cursor = cursor;
        rt.spent = spent;
        rt.events.push(format!("resumed at step {cursor}"));
        Ok(rt)
    }

    pub fn proof(&self) -> ProofCard {
        let mut card = ProofCard::default();
        card.done = self.events.clone();
        if self.state == RunState::Done { card.passed.push("mission completed within budget".into()); }
        card.unproven.push(format!("state={:?} spent={}/{}", self.state, self.spent, self.budget));
        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn full() -> TrustGate { TrustGate { read: true, write: true, terminal: true, network: false } }

    #[test] fn full_trust_completes() {
        let mut rt = Runtime::new("fix bug", 10);
        assert_eq!(rt.run(&full(), &CancelToken::new()), RunState::Done);
        assert_eq!(rt.spent, 5);
    }
    #[test] fn read_only_blocks_at_write() {
        let mut rt = Runtime::new("fix bug", 10);
        assert_eq!(rt.run(&TrustGate::read_only(), &CancelToken::new()), RunState::Blocked);
        assert!(rt.events.iter().any(|e| e.contains("blocked")));
    }
    #[test] fn budget_stops_run() {
        let mut rt = Runtime::new("fix bug", 2);
        assert_eq!(rt.run(&full(), &CancelToken::new()), RunState::BudgetExhausted);
        assert_eq!(rt.spent, 2);
    }
    #[test] fn cancel_stops_run() {
        let c = CancelToken::new(); c.cancel();
        let mut rt = Runtime::new("fix bug", 10);
        assert_eq!(rt.run(&full(), &c), RunState::Cancelled);
        assert_eq!(rt.spent, 0);
    }
    #[test] fn checkpoint_resume_no_replay() {
        let mut rt = Runtime::new("fix bug", 2);
        rt.run(&full(), &CancelToken::new());
        let cp = rt.checkpoint();
        let mut rt2 = Runtime::resume(&cp, 10).unwrap();
        assert_eq!(rt2.mission.cursor, 2);
        assert_eq!(rt2.run(&full(), &CancelToken::new()), RunState::Done);
        assert_eq!(rt2.spent, 5);
    }
    #[test] fn bad_checkpoint_rejected() {
        assert!(Runtime::resume("junk", 10).is_err());
        assert!(Runtime::resume("goal|99|0", 10).is_err());
    }
    #[test] fn proof_card_honest() {
        let mut rt = Runtime::new("x", 10);
        rt.run(&TrustGate::read_only(), &CancelToken::new());
        let text = rt.proof().render();
        assert!(text.contains("Blocked"));
        assert!(!text.contains("mission completed"));
    }
}
