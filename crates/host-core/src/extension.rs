//! V5: extension API with trust gates.
//!
//! An extension declares itself in a `hostcode-ext` manifest (key=value,
//! same style as `.hostcode` config). Rules, fail-closed:
//! - No extension activates in an untrusted workspace.
//! - Permissions must be declared; undeclared capability = denied.
//! - `network` is never granted by manifest alone (denied in V5).
//! - Unknown permissions reject the manifest, never silently ignored.

use crate::{CoreError, Workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    FsRead,
    FsWrite,
    Terminal,
    Network,
}

impl Permission {
    pub fn parse(s: &str) -> Option<Permission> {
        match s.trim() {
            "fs.read" => Some(Permission::FsRead),
            "fs.write" => Some(Permission::FsWrite),
            "terminal" => Some(Permission::Terminal),
            "network" => Some(Permission::Network),
            _ => None,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Permission::FsRead => "fs.read",
            Permission::FsWrite => "fs.write",
            Permission::Terminal => "terminal",
            Permission::Network => "network",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub permissions: Vec<Permission>,
}

impl Manifest {
    /// Parse `key=value` manifest text. Required: name, version.
    /// `permissions=fs.read,terminal` (comma-separated, may be empty).
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let mut name = None;
        let mut version = None;
        let mut publisher = String::from("unknown");
        let mut permissions = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("bad manifest line: {}", crate::redact_secrets(line)));
            };
            match key.trim() {
                "name" => name = Some(value.trim().to_string()),
                "version" => version = Some(value.trim().to_string()),
                "publisher" => publisher = value.trim().to_string(),
                "permissions" => {
                    for item in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        match Permission::parse(item) {
                            Some(p) => {
                                if !permissions.contains(&p) {
                                    permissions.push(p);
                                }
                            }
                            None => {
                                return Err(format!(
                                    "unknown permission: {}",
                                    crate::redact_secrets(item)
                                ))
                            }
                        }
                    }
                }
                other => {
                    return Err(format!(
                        "unknown manifest key: {}",
                        crate::redact_secrets(other)
                    ))
                }
            }
        }
        let name = name.filter(|n| !n.is_empty()).ok_or("manifest missing name")?;
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err("extension name has invalid characters".into());
        }
        let version = version
            .filter(|v| !v.is_empty())
            .ok_or("manifest missing version")?;
        permissions.sort();
        Ok(Manifest {
            name,
            version,
            publisher,
            permissions,
        })
    }

    pub fn declares(&self, p: Permission) -> bool {
        self.permissions.contains(&p)
    }
}

/// Why an extension action was denied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denied {
    WorkspaceUntrusted,
    NotDeclared(Permission),
    NetworkNeverGranted,
}

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Denied::WorkspaceUntrusted => {
                write!(f, "workspace is not trusted; extension blocked (fail-closed)")
            }
            Denied::NotDeclared(p) => {
                write!(f, "permission {} not declared in manifest", p.name())
            }
            Denied::NetworkNeverGranted => {
                write!(f, "network permission is never granted in V5")
            }
        }
    }
}

impl std::error::Error for Denied {}

/// Gate every extension capability call through here.
pub fn check(
    workspace: &Workspace,
    manifest: &Manifest,
    needed: Permission,
) -> Result<(), Denied> {
    if workspace.require_trusted().is_err() {
        return Err(Denied::WorkspaceUntrusted);
    }
    if needed == Permission::Network {
        return Err(Denied::NetworkNeverGranted);
    }
    if !manifest.declares(needed) {
        return Err(Denied::NotDeclared(needed));
    }
    Ok(())
}

/// Activation itself is trust-gated, even for a permission-free extension.
pub fn activate(workspace: &Workspace, manifest: &Manifest) -> Result<(), Denied> {
    if workspace.require_trusted().is_err() {
        return Err(Denied::WorkspaceUntrusted);
    }
    let _ = manifest;
    Ok(())
}

/// Registry of installed (parsed) extensions; duplicates by name refused.
#[derive(Debug, Default)]
pub struct Registry {
    extensions: Vec<Manifest>,
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }
    pub fn install(&mut self, manifest: Manifest) -> Result<(), String> {
        if self.extensions.iter().any(|e| e.name == manifest.name) {
            return Err(format!("extension already installed: {}", manifest.name));
        }
        self.extensions.push(manifest);
        Ok(())
    }
    pub fn list(&self) -> &[Manifest] {
        &self.extensions
    }
    pub fn get(&self, name: &str) -> Option<&Manifest> {
        self.extensions.iter().find(|e| e.name == name)
    }
}

impl From<CoreError> for Denied {
    fn from(_: CoreError) -> Denied {
        Denied::WorkspaceUntrusted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn manifest() -> Manifest {
        Manifest::parse(
            "name=host-hello\nversion=0.1.0\npublisher=ViBAAN\npermissions=fs.read,terminal\n",
        )
        .unwrap()
    }

    fn trusted() -> Workspace {
        let mut ws = Workspace::new(PathBuf::from("."));
        ws.grant_trust();
        ws
    }

    #[test]
    fn manifest_parse_ok() {
        let m = manifest();
        assert_eq!(m.name, "host-hello");
        assert!(m.declares(Permission::FsRead));
        assert!(!m.declares(Permission::FsWrite));
    }

    #[test]
    fn manifest_rejects_unknown_permission_and_key() {
        assert!(Manifest::parse("name=x\nversion=1\npermissions=root\n").is_err());
        assert!(Manifest::parse("name=x\nversion=1\nsurprise=yes\n").is_err());
        assert!(Manifest::parse("version=1\n").is_err());
        assert!(Manifest::parse("name=bad name!\nversion=1\n").is_err());
    }

    #[test]
    fn untrusted_workspace_blocks_everything() {
        let ws = Workspace::new(PathBuf::from("."));
        let m = manifest();
        assert_eq!(activate(&ws, &m), Err(Denied::WorkspaceUntrusted));
        assert_eq!(
            check(&ws, &m, Permission::FsRead),
            Err(Denied::WorkspaceUntrusted)
        );
    }

    #[test]
    fn declared_permission_allowed_undeclared_denied() {
        let ws = trusted();
        let m = manifest();
        assert!(activate(&ws, &m).is_ok());
        assert!(check(&ws, &m, Permission::Terminal).is_ok());
        assert_eq!(
            check(&ws, &m, Permission::FsWrite),
            Err(Denied::NotDeclared(Permission::FsWrite))
        );
    }

    #[test]
    fn network_never_granted_even_if_declared() {
        let ws = trusted();
        let m = Manifest::parse("name=x\nversion=1\npermissions=network\n").unwrap();
        assert_eq!(
            check(&ws, &m, Permission::Network),
            Err(Denied::NetworkNeverGranted)
        );
    }

    #[test]
    fn registry_refuses_duplicates() {
        let mut reg = Registry::new();
        reg.install(manifest()).unwrap();
        assert!(reg.install(manifest()).is_err());
        assert_eq!(reg.list().len(), 1);
        assert!(reg.get("host-hello").is_some());
    }
}
