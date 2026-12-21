//! Versioned, game-neutral manifest for portable Ferrum exports.
//!
//! This describes archive contents; module-specific payloads are produced and
//! consumed by the owning module. Core is responsible for validating the
//! manifest and safely transporting the declared payloads.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const PORTABLE_BUNDLE_SCHEMA_VERSION: u32 = 1;
pub const PORTABLE_MANIFEST_PATH: &str = "ferrum-bundle.json";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleScope {
    FullLauncher,
    SingleModule,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortableBundleManifest {
    pub schema_version: u32,
    pub scope: BundleScope,
    pub created_by_core_version: String,
    /// Core-owned, non-secret preferences. Optional when the user excludes them.
    #[serde(default)]
    pub core_settings: Option<PayloadDescriptor>,
    #[serde(default)]
    pub modules: Vec<ModuleBundle>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleBundle {
    pub id: String,
    pub version: String,
    pub was_enabled: bool,
    /// Opaque module-owned settings, modpack definitions, and explicitly
    /// selected module data. Core must not interpret these payloads.
    #[serde(default)]
    pub payloads: Vec<PayloadDescriptor>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayloadDescriptor {
    /// Stable module-defined key such as "settings" or "modpack-projects".
    pub logical_name: String,
    /// Relative path inside the archive, never a destination filesystem path.
    pub archive_path: String,
    pub size_bytes: u64,
    /// Lowercase SHA-256 hex digest of the exact payload bytes.
    pub sha256: String,
}

impl PortableBundleManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != PORTABLE_BUNDLE_SCHEMA_VERSION {
            return Err(format!("unsupported portable bundle schema {}", self.schema_version));
        }
        if !valid_version(&self.created_by_core_version) {
            return Err("bundle creator version is invalid".into());
        }
        match self.scope {
            BundleScope::FullLauncher => {}
            BundleScope::SingleModule => {
                if self.modules.len() != 1 || self.core_settings.is_some() {
                    return Err("single-module exports must contain exactly one module and no Core settings".into());
                }
            }
        }

        if let Some(core) = &self.core_settings {
            validate_payload(core, "payload/core/")?;
        }

        let mut module_ids = BTreeSet::new();
        let mut archive_paths = BTreeSet::new();
        if let Some(core) = &self.core_settings {
            archive_paths.insert(core.archive_path.as_str());
        }
        for module in &self.modules {
            if !valid_module_id(&module.id) {
                return Err(format!("invalid module identifier '{}'", module.id));
            }
            if !module_ids.insert(module.id.as_str()) {
                return Err(format!("duplicate module '{}' in bundle", module.id));
            }
            if !valid_version(&module.version) {
                return Err(format!("invalid version for module '{}'", module.id));
            }
            let expected_prefix = format!("payload/modules/{}/", module.id);
            for payload in &module.payloads {
                validate_payload(payload, &expected_prefix)?;
                if !archive_paths.insert(payload.archive_path.as_str()) {
                    return Err(format!("duplicate archive path '{}'", payload.archive_path));
                }
            }
        }
        Ok(())
    }
}

fn validate_payload(payload: &PayloadDescriptor, expected_prefix: &str) -> Result<(), String> {
    if !valid_logical_name(&payload.logical_name) {
        return Err("payload logical name is invalid".into());
    }
    if !payload.archive_path.starts_with(expected_prefix)
        || !safe_archive_path(&payload.archive_path)
    {
        return Err(format!("unsafe or incorrectly scoped archive path '{}'", payload.archive_path));
    }
    if payload.sha256.len() != 64
        || !payload.sha256.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(format!("payload '{}' has an invalid SHA-256 digest", payload.logical_name));
    }
    Ok(())
}

fn valid_module_id(id: &str) -> bool {
    let parts: Vec<_> = id.split('.').collect();
    parts.len() >= 3 && parts.iter().all(|part| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_lowercase()
            && part.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
            && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    })
}

fn valid_version(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_'))
        && value != "." && value != ".."
}

fn valid_logical_name(value: &str) -> bool {
    !value.is_empty() && value.len() <= 80
        && value.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.'))
}

fn safe_archive_path(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('/')
        && !value.contains('\\')
        && !value.contains(':')
        && !value.contains('\0')
        && value.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(path: &str) -> PayloadDescriptor {
        PayloadDescriptor {
            logical_name: "settings".into(),
            archive_path: path.into(),
            size_bytes: 12,
            sha256: "a".repeat(64),
        }
    }

    fn module_bundle() -> PortableBundleManifest {
        PortableBundleManifest {
            schema_version: 1,
            scope: BundleScope::SingleModule,
            created_by_core_version: "1.0.0".into(),
            core_settings: None,
            modules: vec![ModuleBundle {
                id: "io.github.example.minecraft".into(),
                version: "0.2.0".into(),
                was_enabled: true,
                payloads: vec![payload("payload/modules/io.github.example.minecraft/settings.json")],
            }],
        }
    }

    #[test]
    fn accepts_single_module_export() {
        assert!(module_bundle().validate().is_ok());
    }

    #[test]
    fn rejects_multiple_modules_in_single_module_export() {
        let mut bundle = module_bundle();
        bundle.modules.push(bundle.modules[0].clone());
        assert!(bundle.validate().is_err());
    }

    #[test]
    fn rejects_payload_path_traversal() {
        let mut bundle = module_bundle();
        bundle.modules[0].payloads[0].archive_path =
            "payload/modules/io.github.example.minecraft/../../outside".into();
        assert!(bundle.validate().is_err());
    }

    #[test]
    fn rejects_payload_for_another_module() {
        let mut bundle = module_bundle();
        bundle.modules[0].payloads[0].archive_path =
            "payload/modules/io.github.other.game/settings.json".into();
        assert!(bundle.validate().is_err());
    }

    #[test]
    fn rejects_duplicate_archive_paths() {
        let mut bundle = module_bundle();
        let duplicate = bundle.modules[0].payloads[0].clone();
        bundle.modules[0].payloads.push(duplicate);
        assert!(bundle.validate().is_err());
    }

    #[test]
    fn rejects_uppercase_or_malformed_digest() {
        let mut bundle = module_bundle();
        bundle.modules[0].payloads[0].sha256 = "A".repeat(64);
        assert!(bundle.validate().is_err());
    }

    #[test]
    fn rejects_core_settings_in_single_module_export() {
        let mut bundle = module_bundle();
        bundle.core_settings = Some(payload("payload/core/settings.json"));
        assert!(bundle.validate().is_err());
    }
}
