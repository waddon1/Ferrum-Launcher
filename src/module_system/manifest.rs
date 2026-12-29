//! On-disk metadata describing an independently installed Ferrum module.

use crate::module_system::protocol::ProtocolRange;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleManifest {
    pub schema_version: u32,
    /// Stable reverse-domain identifier, e.g. `io.github.example.minecraft`.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub protocol: ProtocolRange,
    pub core_compatibility: CoreCompatibility,
    pub targets: Vec<PlatformTarget>,
    /// Relative path to the module executable within the installed package.
    pub entrypoint: String,
    #[serde(default)]
    pub permissions: Vec<PermissionGrant>,
    #[serde(default)]
    pub game_ids: Vec<String>,
    /// Host-enforced permission requirements for opaque module RPC methods.
    #[serde(default)]
    pub rpc_permissions: Vec<RpcPermissionGrant>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreCompatibility {
    pub minimum_version: String,
    #[serde(default)]
    pub maximum_version: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformTarget {
    pub os: OperatingSystem,
    pub architecture: Architecture,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperatingSystem {
    Linux,
    Windows,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Architecture {
    X86_64,
    Aarch64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RpcPermissionGrant {
    pub method: String,
    #[serde(default)]
    pub permissions: Vec<ModulePermission>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionGrant {
    pub permission: ModulePermission,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModulePermission {
    ReadGameDirectory,
    WriteGameDirectory,
    ReadModuleData,
    WriteModuleData,
    NetworkAccess,
    UseStoredCredentials,
    LaunchGameProcess,
}

impl ModuleManifest {
    /// Validate structural and path-safety rules before a package is installed or launched.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported module manifest schema {}",
                self.schema_version
            ));
        }
        if !valid_module_id(&self.id) {
            return Err("module id must be a lowercase reverse-domain identifier".into());
        }
        if self.name.trim().is_empty() || !valid_version(&self.version) {
            return Err("module name and version must be non-empty".into());
        }
        if !valid_version(&self.core_compatibility.minimum_version)
            || self
                .core_compatibility
                .maximum_version
                .as_deref()
                .is_some_and(|v| !valid_version(v))
        {
            return Err("core compatibility versions must be non-empty version strings".into());
        }
        self.protocol.validate().map_err(str::to_string)?;
        if self.targets.is_empty() {
            return Err("module must declare at least one supported platform target".into());
        }
        if !safe_relative_entrypoint(&self.entrypoint) {
            return Err("module entrypoint must be a safe relative path inside the package".into());
        }
        if self.permissions.iter().any(|p| p.reason.trim().is_empty()) {
            return Err("every declared permission must include a reason".into());
        }
        let declared: std::collections::BTreeSet<_> = self.permissions.iter().map(|grant| grant.permission).collect();
        if declared.len() != self.permissions.len() {
            return Err("module manifest contains duplicate permission declarations".into());
        }
        let mut methods = std::collections::BTreeSet::new();
        for operation in &self.rpc_permissions {
            if !valid_rpc_method(&operation.method) || operation.method == "module.describe" {
                return Err("RPC permission entries must use a valid non-reserved method identifier".into());
            }
            if !methods.insert(operation.method.as_str()) {
                return Err(format!("duplicate RPC permission entry for '{}'", operation.method));
            }
            let unique: std::collections::BTreeSet<_> = operation.permissions.iter().collect();
            if unique.len() != operation.permissions.len() || operation.permissions.iter().any(|permission| !declared.contains(permission)) {
                return Err(format!("RPC permission entry '{}' has duplicate or undeclared permissions", operation.method));
            }
        }
        Ok(())
    }

    /// Refuse modules that declare a Core version range this launcher does not satisfy.
    pub fn ensure_core_compatible(&self, current_version: &str) -> Result<(), String> {
        let minimum = numeric_version(&self.core_compatibility.minimum_version)
            .ok_or_else(|| "module minimum Core version is not numeric".to_owned())?;
        let current = numeric_version(current_version)
            .ok_or_else(|| "running Core version is not numeric".to_owned())?;
        if compare_numeric_versions(&current, &minimum).is_lt() {
            return Err(format!(
                "module '{}' requires Ferrum Core {}, but this launcher is {}",
                self.id, self.core_compatibility.minimum_version, current_version
            ));
        }
        if let Some(maximum_version) = self.core_compatibility.maximum_version.as_deref() {
            let maximum = numeric_version(maximum_version)
                .ok_or_else(|| "module maximum Core version is not numeric".to_owned())?;
            if compare_numeric_versions(&current, &maximum).is_gt() {
                return Err(format!(
                    "module '{}' supports Ferrum Core up to {}, but this launcher is {}",
                    self.id, maximum_version, current_version
                ));
            }
        }
        Ok(())
    }
}

fn numeric_version(value: &str) -> Option<Vec<u64>> {
    let parts: Vec<u64> = value.split('.')
        .map(|part| {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                None
            } else {
                part.parse().ok()
            }
        })
        .collect::<Option<_>>()?;
    if !(2..=4).contains(&parts.len()) { return None; }
    Some(parts)
}

fn compare_numeric_versions(left: &[u64], right: &[u64]) -> std::cmp::Ordering {
    for index in 0..left.len().max(right.len()) {
        match left.get(index).copied().unwrap_or(0).cmp(&right.get(index).copied().unwrap_or(0)) {
            std::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    std::cmp::Ordering::Equal
}

fn valid_rpc_method(method: &str) -> bool {
    !method.is_empty() && method.len() <= 160 && method.split('.').all(|part| {
        !part.is_empty() && part.as_bytes()[0].is_ascii_lowercase()
            && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-')
    })
}

fn valid_module_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    parts.len() >= 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.as_bytes()[0].is_ascii_lowercase()
                && part
                    .as_bytes()
                    .last()
                    .is_some_and(|b| b.is_ascii_alphanumeric())
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
        })
        && version != "."
        && version != ".."
}

fn safe_relative_entrypoint(entrypoint: &str) -> bool {
    !entrypoint.trim().is_empty()
        && !entrypoint.starts_with('/')
        && !entrypoint.chars().any(|c| matches!(c, '\\' | ':' | '\0'))
        && entrypoint
            .split('/')
            .all(|component| !component.is_empty() && component != "." && component != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> ModuleManifest {
        ModuleManifest {
            schema_version: 1,
            id: "io.github.example.minecraft".into(),
            name: "Minecraft".into(),
            version: "0.1.0".into(),
            description: "Example module".into(),
            protocol: ProtocolRange {
                major: 1,
                min_minor: 0,
                max_minor: 0,
            },
            core_compatibility: CoreCompatibility {
                minimum_version: "1.0.0".into(),
                maximum_version: None,
            },
            targets: vec![PlatformTarget {
                os: OperatingSystem::Linux,
                architecture: Architecture::X86_64,
            }],
            entrypoint: "bin/minecraft-module".into(),
            permissions: vec![PermissionGrant {
                permission: ModulePermission::ReadGameDirectory,
                reason: "Detect the selected game installation".into(),
            }],
            game_ids: vec!["example-game".into()],
            rpc_permissions: vec![],
        }
    }

    #[test]
    fn validates_manifest_fixture() {
        assert!(fixture().validate().is_ok());
    }

    #[test]
    fn enforces_declared_core_compatibility_range() {
        let mut manifest = fixture();
        manifest.core_compatibility.minimum_version = "1.0.39".into();
        assert!(manifest.ensure_core_compatible("1.0.39").is_ok());
        assert!(manifest.ensure_core_compatible("1.0.40").is_ok());
        assert!(manifest.ensure_core_compatible("1.0.38").is_err());
        manifest.core_compatibility.maximum_version = Some("1.0.40".into());
        assert!(manifest.ensure_core_compatible("1.0.40").is_ok());
        assert!(manifest.ensure_core_compatible("1.0.41").is_err());
    }

    #[test]
    fn rejects_non_numeric_core_compatibility_versions() {
        let manifest = fixture();
        assert!(manifest.ensure_core_compatible("1.0.39-beta").is_err());
    }

    #[test]
    fn rejects_traversal_entrypoints() {
        let mut manifest = fixture();
        manifest.entrypoint = "../outside".into();
        assert!(manifest.validate().is_err());
        manifest.entrypoint = "/absolute/path".into();
        assert!(manifest.validate().is_err());
        manifest.entrypoint = r"bin\\..\\outside.exe".into();
        assert!(manifest.validate().is_err());
        manifest.entrypoint = r"C:\\outside.exe".into();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn rejects_versions_that_are_not_safe_path_components() {
        let mut manifest = fixture();
        for invalid in ["../outside", "folder/name", r"C:\\outside", ".", "..", ""] {
            manifest.version = invalid.into();
            assert!(manifest.validate().is_err(), "accepted unsafe version: {invalid}");
        }
        manifest.version = "1.2.3+build_4".into();
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn rejects_missing_permission_reason() {
        let mut manifest = fixture();
        manifest.permissions[0].reason.clear();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn rejects_duplicate_permission_declarations() {
        let mut manifest = fixture();
        manifest.permissions.push(manifest.permissions[0].clone());
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn rejects_malformed_module_ids() {
        let mut manifest = fixture();
        manifest.id = "Minecraft".into();
        assert!(manifest.validate().is_err());
        manifest.id = "io..minecraft".into();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn manifest_round_trips_as_json() {
        let manifest = fixture();
        let json = serde_json::to_string(&manifest).unwrap();
        let decoded: ModuleManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, manifest);
    }
}

