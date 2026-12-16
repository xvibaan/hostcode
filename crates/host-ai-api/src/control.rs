//! V26 shared control state: one source of truth for model-slot
//! picking and the manager dashboard, used by the CLI today and the
//! GUI picker/manager views. Original, zero dependencies.
//!
//! Fail-closed: a slot that is not ready (inbuilt model before its
//! benchmark passes, cloud slot without its key in the environment)
//! can be listed but never selected.

use crate::board::Board;
use crate::dashboard::summarize;
use crate::doctor::Doctor;
use crate::manager::Manager;
use crate::slot::{default_slots, ModelSlot, SlotKind};

#[derive(Debug)]
pub struct ControlState {
    pub slots: Vec<ModelSlot>,
    pub selected: Option<String>,
    pub manager: Manager,
    pub board: Board,
    pub doctor: Doctor,
    pub approval_holds: usize,
    pub offline: bool,
}

impl Default for ControlState {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlState {
    pub fn new() -> Self {
        let mut slots = default_slots();
        // A cloud slot is ready only when its key exists in the
        // environment; the key value itself is never read or shown.
        for s in &mut slots {
            if let Some(env) = s.env_key {
                s.ready = std::env::var_os(env).is_some();
            }
        }
        Self {
            slots,
            selected: None,
            manager: Manager::new(2),
            board: Board::new(),
            doctor: Doctor::new(),
            approval_holds: 0,
            offline: false,
        }
    }

    /// Picker rows, honest about readiness.
    pub fn picker_items(&self) -> Vec<String> {
        self.slots
            .iter()
            .map(|s| {
                format!(
                    "{} [{:?}] {}",
                    s.id,
                    s.kind,
                    if s.ready { "ready" } else { "not ready" }
                )
            })
            .collect()
    }

    /// Select a slot by id. Refuses unready slots and, offline, cloud.
    pub fn select(&mut self, id: &str) -> Result<(), String> {
        let slot = self
            .slots
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("unknown slot: {id}"))?;
        if !slot.ready {
            return Err(format!("slot {id} is not ready (fail-closed)"));
        }
        if self.offline && slot.kind == SlotKind::Cloud {
            return Err(format!("slot {id} is cloud; offline mode refuses it"));
        }
        self.selected = Some(id.to_string());
        Ok(())
    }

    /// Manager view: the same summary the dashboard renders, plus the
    /// current selection, so CLI and GUI cannot disagree.
    pub fn render_manager(&self) -> String {
        let summary = summarize(&self.manager, &self.board, &self.doctor, self.approval_holds);
        format!(
            "{}selected slot: {}\n",
            summary.render(),
            self.selected.as_deref().unwrap_or("none")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unready_inbuilt_cannot_be_selected() {
        let mut c = ControlState::new();
        assert!(c.select("host-inbuilt").is_err());
        assert!(c.selected.is_none());
        assert!(c.picker_items().iter().any(|i| i.contains("host-inbuilt") && i.contains("not ready")));
    }

    #[test]
    fn ready_slot_selects_and_manager_shows_it() {
        let mut c = ControlState::new();
        c.slots.iter_mut().find(|s| s.id == "ollama-local").unwrap().ready = true;
        c.select("ollama-local").unwrap();
        assert!(c.render_manager().contains("selected slot: ollama-local"));
        // Offline still allows local, refuses cloud even if ready.
        c.offline = true;
        c.slots.iter_mut().find(|s| s.id == "openai-api").unwrap().ready = true;
        assert!(c.select("openai-api").is_err());
        assert!(c.select("ollama-local").is_ok());
    }

    #[test]
    fn unknown_slot_rejected() {
        let mut c = ControlState::new();
        assert!(c.select("nope").is_err());
    }
}
