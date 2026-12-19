# HostCode Desktop Control — Safe Staging Design

Status: **staging design + permission gate code only. No OS automation exists.**
Feature flag `desktop-control` is OFF by default and enables nothing yet.

## Hard rules (never break)

- No phone control. No remote access. No stealth/hidden mode.
- Only the owner, sitting at this machine, can enable it. Nobody else,
  no network request, no agent can arm it.
- Default OFF. Arming expires in 5 minutes.
- Every single action (screenshot, click, typing, open app) needs the
  owner's explicit approval for that exact action, shown in plain words.
  Approvals are single-use and expire in 30 seconds.
- Kill switch: one click disarms everything and voids all approvals.
- Visible indicator whenever armed; audit log of every decision.
- OS permission prompts (macOS Accessibility/Screen Recording, Wayland
  portal) are only ever triggered by the owner's own click, never silently.

## What is built now

- `crates/host-gui/src/desktop_control/gate.rs` — pure-Rust permission
  state machine: arm/disarm/kill-switch, request queue, approve/deny,
  single-use expiring approvals, audit log. Unit-tested.
- Execution fails closed: even an approved action returns
  `NotImplemented`. Nothing captures the screen or injects input.

## What remains before any real backend

1. Owner decision to build the backend at all.
2. Per-OS backend behind this gate (Windows UI Automation / macOS
   Accessibility + ScreenCaptureKit / Linux XDG Desktop Portal), each
   using only official OS permission flows.
3. UI wiring: arm button, approval cards, armed indicator, kill switch,
   audit log view in the desktop drawer.
4. Real-machine test on Windows/macOS/Linux with owner present.
5. Security review of the gate + backend before any release enables it.
