//! Safe staging gate for a future desktop-control feature.
//!
//! This module contains NO screen capture, input injection, accessibility
//! hooks, portal calls, remote access, or phone control. It is only the
//! permission state machine that any future backend must pass through:
//!
//! 1. Feature is OFF by default. Only the local owner, sitting at this
//!    machine, can arm it, and arming expires automatically.
//! 2. Every single action needs an explicit owner approval for that exact
//!    action. Approvals are single-use and expire quickly.
//! 3. A kill switch instantly disarms everything and voids approvals.
//! 4. Every decision is written to an in-memory audit log the owner can see.
//! 5. Even with approval, execution still returns `NotImplemented` in this
//!    staging build — no OS automation exists yet.

use std::time::{Duration, Instant};

/// How long an owner "arm" lasts before it auto-expires.
pub const ARM_TTL: Duration = Duration::from_secs(5 * 60);
/// How long a single approval stays valid.
pub const APPROVAL_TTL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Screenshot,
    MouseClick,
    KeyType,
    OpenApp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionRequest {
    pub id: u64,
    pub kind: ActionKind,
    /// Human-readable description shown to the owner before approval.
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateError {
    /// Feature not armed by the owner (default state).
    NotArmed,
    /// Arm window expired; owner must re-arm locally.
    ArmExpired,
    /// No matching pending request.
    UnknownRequest,
    /// Approval expired or already used.
    ApprovalExpired,
    /// Owner denied this action.
    Denied,
    /// Staging build: backend does not exist yet.
    NotImplemented,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // reserved gate API; backend intentionally not built yet
pub enum AuditEvent {
    Armed,
    Disarmed,
    KillSwitch,
    Requested { id: u64, kind: ActionKind },
    Approved { id: u64 },
    Denied { id: u64 },
    Executed { id: u64 },
    Rejected { id: u64, reason: GateError },
}

struct Pending {
    request: ActionRequest,
    approved_at: Option<Instant>,
    denied: bool,
}

/// Owner-permission gate. Default state: disarmed, nothing allowed.
pub struct DesktopGate {
    armed_until: Option<Instant>,
    pending: Vec<Pending>,
    audit: Vec<AuditEvent>,
    next_id: u64,
}

impl Default for DesktopGate {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)] // reserved gate API; backend intentionally not built yet
impl DesktopGate {
    pub fn new() -> Self {
        Self {
            armed_until: None,
            pending: Vec::new(),
            audit: Vec::new(),
            next_id: 1,
        }
    }

    /// Visible indicator state for the UI: true only while armed.
    pub fn is_armed(&self) -> bool {
        self.armed_until.map(|t| Instant::now() < t).unwrap_or(false)
    }

    pub fn audit_log(&self) -> &[AuditEvent] {
        &self.audit
    }

    /// Owner arms the feature locally. Expires after [`ARM_TTL`].
    pub fn arm(&mut self) {
        self.armed_until = Some(Instant::now() + ARM_TTL);
        self.audit.push(AuditEvent::Armed);
    }

    pub fn disarm(&mut self) {
        self.armed_until = None;
        self.pending.clear();
        self.audit.push(AuditEvent::Disarmed);
    }

    /// Instant stop: disarm + void every pending/approved action.
    pub fn kill_switch(&mut self) {
        self.armed_until = None;
        self.pending.clear();
        self.audit.push(AuditEvent::KillSwitch);
    }

    fn check_armed(&self) -> Result<(), GateError> {
        match self.armed_until {
            None => Err(GateError::NotArmed),
            Some(t) if Instant::now() >= t => Err(GateError::ArmExpired),
            Some(_) => Ok(()),
        }
    }

    /// An agent asks to do something. This only queues it for the owner;
    /// nothing runs here.
    pub fn request(&mut self, kind: ActionKind, description: String) -> Result<u64, GateError> {
        self.check_armed()?;
        let id = self.next_id;
        self.next_id += 1;
        self.pending.push(Pending {
            request: ActionRequest { id, kind, description },
            approved_at: None,
            denied: false,
        });
        self.audit.push(AuditEvent::Requested { id, kind });
        Ok(id)
    }

    pub fn pending_requests(&self) -> Vec<&ActionRequest> {
        self.pending
            .iter()
            .filter(|p| p.approved_at.is_none() && !p.denied)
            .map(|p| &p.request)
            .collect()
    }

    /// Owner approves one exact request. Single-use, short-lived.
    pub fn approve(&mut self, id: u64) -> Result<(), GateError> {
        self.check_armed()?;
        let p = self
            .pending
            .iter_mut()
            .find(|p| p.request.id == id)
            .ok_or(GateError::UnknownRequest)?;
        if p.denied {
            return Err(GateError::Denied);
        }
        p.approved_at = Some(Instant::now());
        self.audit.push(AuditEvent::Approved { id });
        Ok(())
    }

    pub fn deny(&mut self, id: u64) -> Result<(), GateError> {
        let p = self
            .pending
            .iter_mut()
            .find(|p| p.request.id == id)
            .ok_or(GateError::UnknownRequest)?;
        p.denied = true;
        p.approved_at = None;
        self.audit.push(AuditEvent::Denied { id });
        Ok(())
    }

    /// Consume an approval to run the action. In this staging build the
    /// backend does not exist, so an approved action still fails closed
    /// with `NotImplemented` — by design, nothing touches the OS.
    pub fn execute(&mut self, id: u64) -> Result<(), GateError> {
        if let Err(e) = self.check_armed() {
            self.audit.push(AuditEvent::Rejected { id, reason: e });
            return Err(e);
        }
        let pos = self
            .pending
            .iter()
            .position(|p| p.request.id == id)
            .ok_or(GateError::UnknownRequest)?;
        let p = &self.pending[pos];
        let result = if p.denied {
            Err(GateError::Denied)
        } else {
            match p.approved_at {
                None => Err(GateError::UnknownRequest),
                Some(t) if t.elapsed() > APPROVAL_TTL => Err(GateError::ApprovalExpired),
                Some(_) => Err(GateError::NotImplemented),
            }
        };
        // Single-use: the request is consumed whatever the outcome.
        self.pending.remove(pos);
        match result {
            Ok(()) => self.audit.push(AuditEvent::Executed { id }),
            Err(e) => self.audit.push(AuditEvent::Rejected { id, reason: e }),
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_off_nothing_allowed() {
        let mut g = DesktopGate::new();
        assert!(!g.is_armed());
        assert_eq!(
            g.request(ActionKind::Screenshot, "shot".into()),
            Err(GateError::NotArmed)
        );
    }

    #[test]
    fn approved_action_still_not_implemented_in_staging() {
        let mut g = DesktopGate::new();
        g.arm();
        let id = g.request(ActionKind::MouseClick, "click OK".into()).unwrap();
        // Without approval it cannot execute.
        assert_eq!(g.execute(id), Err(GateError::UnknownRequest));
        let id = g.request(ActionKind::MouseClick, "click OK".into()).unwrap();
        g.approve(id).unwrap();
        assert_eq!(g.execute(id), Err(GateError::NotImplemented));
        // Single-use: second execute finds nothing.
        assert_eq!(g.execute(id), Err(GateError::UnknownRequest));
    }

    #[test]
    fn denied_and_kill_switch_block_everything() {
        let mut g = DesktopGate::new();
        g.arm();
        let id = g.request(ActionKind::KeyType, "type".into()).unwrap();
        g.deny(id).unwrap();
        assert_eq!(g.execute(id), Err(GateError::Denied));
        let id2 = g.request(ActionKind::OpenApp, "open".into()).unwrap();
        g.approve(id2).unwrap();
        g.kill_switch();
        assert!(!g.is_armed());
        assert_eq!(g.execute(id2), Err(GateError::NotArmed));
        assert!(g.audit_log().contains(&AuditEvent::KillSwitch));
    }
}
