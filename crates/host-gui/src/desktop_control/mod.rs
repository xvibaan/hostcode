//! Reserved extension point for a future desktop-control subsystem.
//!
//! Intentionally contains no screen capture, input injection, accessibility hooks,
//! XDG Desktop Portal calls, or OS automation crates on Windows, macOS, or Linux,
//! and never triggers OS permission prompts.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum CapabilityStatus {
    Disabled,
    Unavailable,
    RequiresPermission,
    Ready,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DesktopControlSnapshot {
    pub status: CapabilityStatus,
    pub feature_compiled: bool,
    pub status_label: &'static str,
    pub summary: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DesktopControlError {
    NotImplemented,
    FeatureDisabled,
}

#[allow(dead_code)]
pub trait DesktopControlProvider: Send + Sync {
    fn snapshot(&self) -> DesktopControlSnapshot;

    fn request_session(&self) -> Result<(), DesktopControlError> {
        Err(DesktopControlError::NotImplemented)
    }

    fn cancel_session(&self) -> Result<(), DesktopControlError> {
        Err(DesktopControlError::NotImplemented)
    }
}

pub struct StubDesktopControl;

impl DesktopControlProvider for StubDesktopControl {
    fn snapshot(&self) -> DesktopControlSnapshot {
        DesktopControlSnapshot {
            status: CapabilityStatus::Disabled,
            feature_compiled: cfg!(feature = "desktop-control"),
            status_label: "Disabled",
            summary: "Desktop control is reserved for a future milestone across Windows, macOS, and Linux. No OS capture, portal session, or input automation is active in this build.",
        }
    }
}

pub fn default_provider() -> Box<dyn DesktopControlProvider> {
    Box::new(StubDesktopControl)
}
