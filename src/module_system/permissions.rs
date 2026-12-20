//! Explicit, version-scoped permission approvals for installed modules.
//!
//! A manifest declaration is never an approval. Callers must present the
//! requested permissions to the user and pass only explicitly approved items
//! to `grant_permissions`. Grants are scoped to an exact module version so a
//! new release cannot silently inherit additional authority.

use crate::module_system::manifest::{ModuleManifest, ModulePermission};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const STORE_FILE: &str = "module-permissions.json";
const MAX_STORE_BYTES: u64 = 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionStore {
    pub schema_version: u32,
    #[serde(default)]
    pub grants: Vec<ModuleVersionGrant>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleVersionGrant {
    pub module_id: String,
    pub version: String,
    pub permissions: Vec<ModulePermission>,
}

impl PermissionStore {
    /// Load saved approvals. A missing file means no permissions are approved.
    pub fn load(data_root: &Path) -> Result<Self> {
        let path = store_path(data_root);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self { schema_version: 1, grants: Vec::new() });
            }
            Err(error) => return Err(error).with_context(|| format!("cannot inspect {}", path.display())),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            bail!("permission store must be a regular file, not a symlink");
        }
        if metadata.len() > MAX_STORE_BYTES {
            bail!("permission store exceeds the 1 MiB size limit");
        }
        let bytes = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let store: Self = serde_json::from_slice(&bytes)
            .with_context(|| format!("invalid permission store {}", path.display()))?;
        store.validate()?;
        Ok(store)
    }

    /// Return the requested permissions that are not approved for this exact
    /// module version. Declarations alone never count as grants.
    pub fn missing_permissions(&self, manifest: &ModuleManifest) -> Result<Vec<ModulePermission>> {
        manifest.validate().map_err(anyhow::Error::msg)?;
        let approved = self.approved_set(&manifest.id, &manifest.version);
        Ok(manifest.permissions.iter()
            .map(|declaration| declaration.permission)
            .filter(|permission| !approved.contains(permission))
            .collect())
    }

    /// Persist only permissions explicitly selected by the consent UI.
    /// Unselected declarations remain unapproved.
    pub fn grant_permissions(
        &mut self,
        manifest: &ModuleManifest,
        approved: &[ModulePermission],
        data_root: &Path,
    ) -> Result<()> {
        manifest.validate().map_err(anyhow::Error::msg)?;
        let declared: BTreeSet<_> = manifest.permissions.iter()
            .map(|declaration| declaration.permission).collect();
        if approved.iter().any(|permission| !declared.contains(permission)) {
            bail!("cannot approve a permission that the module did not declare");
        }

        let entry = self.grants.iter_mut().find(|grant|
            grant.module_id == manifest.id && grant.version == manifest.version
        );
        let mut permissions: BTreeSet<_> = entry.map(|grant| grant.permissions.iter().copied().collect())
            .unwrap_or_default();
        permissions.extend(approved.iter().copied());

        self.grants.retain(|grant|
            grant.module_id != manifest.id || grant.version != manifest.version
        );
        if !permissions.is_empty() {
            self.grants.push(ModuleVersionGrant {
                module_id: manifest.id.clone(),
                version: manifest.version.clone(),
                permissions: permissions.into_iter().collect(),
            });
        }
        self.grants.sort_by(|a, b|
            a.module_id.cmp(&b.module_id).then_with(|| a.version.cmp(&b.version))
        );
        self.schema_version = 1;
        self.validate()?;
        self.save(data_root)
    }

    /// Replace the complete approval set for one exact module version.
    /// This supports explicit revocation when a user unchecks a permission.
    pub fn set_permissions(
        &mut self,
        manifest: &ModuleManifest,
        approved: &[ModulePermission],
        data_root: &Path,
    ) -> Result<()> {
        manifest.validate().map_err(anyhow::Error::msg)?;
        let declared: BTreeSet<_> = manifest.permissions.iter()
            .map(|declaration| declaration.permission).collect();
        let selected: BTreeSet<_> = approved.iter().copied().collect();
        if selected.len() != approved.len() {
            bail!("permission selection contains duplicates");
        }
        if selected.iter().any(|permission| !declared.contains(permission)) {
            bail!("cannot approve a permission that the module did not declare");
        }
        self.grants.retain(|grant|
            grant.module_id != manifest.id || grant.version != manifest.version
        );
        if !selected.is_empty() {
            self.grants.push(ModuleVersionGrant {
                module_id: manifest.id.clone(),
                version: manifest.version.clone(),
                permissions: selected.into_iter().collect(),
            });
        }
        self.grants.sort_by(|a, b|
            a.module_id.cmp(&b.module_id).then_with(|| a.version.cmp(&b.version))
        );
        self.schema_version = 1;
        self.save(data_root)
    }

    /// Revoke all approvals for one exact module version.
    pub fn revoke_module_version(
        &mut self,
        module_id: &str,
        version: &str,
        data_root: &Path,
    ) -> Result<()> {
        self.grants.retain(|grant|
            grant.module_id != module_id || grant.version != version
        );
        self.schema_version = 1;
        self.save(data_root)
    }

    /// Check that an RPC operation is covered by explicit consent for this
    /// exact module version. Unknown operations fail closed.
    pub fn authorize_method(&self, manifest: &ModuleManifest, method: &str) -> Result<()> {
        manifest.validate().map_err(anyhow::Error::msg)?;
        self.validate()?;
        let required: &[ModulePermission] = match method {
            "module.describe" | "minecraft.accounts.status" => &[],
            "minecraft.instances.list" => &[ModulePermission::ReadModuleData],
            "minecraft.modpacks.search" => &[ModulePermission::NetworkAccess],
            "minecraft.modpacks.inspect" => &[ModulePermission::ReadModuleData],
            "minecraft.studio.ui.describe" | "minecraft.studio.project.open" | "minecraft.studio.project.validate" => &[ModulePermission::ReadModuleData],
            "minecraft.studio.mods.list" => &[ModulePermission::ReadModuleData],
            "minecraft.studio.modrinth.search" => &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
            "minecraft.studio.modrinth.versions" => &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
            "minecraft.studio.modrinth.check_updates" => &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
            "minecraft.studio.modrinth.apply_update" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
            "minecraft.studio.modrinth.set_pin" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
            "minecraft.studio.modrinth.add" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
            "minecraft.studio.curseforge.search" | "minecraft.studio.curseforge.versions" => &[
                ModulePermission::ReadModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials,
            ],
            "minecraft.studio.curseforge.add" => &[
                ModulePermission::ReadModuleData, ModulePermission::WriteModuleData,
                ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials,
            ],
            "minecraft.studio.curseforge.check_updates" => &[
                ModulePermission::ReadModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials,
            ],
            "minecraft.studio.curseforge.apply_update" => &[
                ModulePermission::ReadModuleData, ModulePermission::WriteModuleData,
                ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials,
            ],
            "minecraft.studio.curseforge.set_pin" => &[
                ModulePermission::ReadModuleData, ModulePermission::WriteModuleData,
            ],
            "minecraft.studio.direct_url.apply_update" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
            "minecraft.studio.export.packwiz_archive" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
            "minecraft.studio.project.create" | "minecraft.studio.project.update_metadata" => &[ModulePermission::WriteModuleData],
            "minecraft.studio.project.refresh" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
            "minecraft.modpacks.install" => &[
                ModulePermission::NetworkAccess,
                ModulePermission::WriteModuleData,
            ],
            "minecraft.instances.check_updates" => &[
                ModulePermission::NetworkAccess,
                ModulePermission::ReadModuleData,
            ],
            "minecraft.instances.update" => &[
                ModulePermission::NetworkAccess,
                ModulePermission::ReadModuleData,
                ModulePermission::WriteModuleData,
            ],
            "minecraft.instances.launch" => &[
                ModulePermission::ReadModuleData,
                ModulePermission::LaunchGameProcess,
            ],
            "minecraft.instances.remove" | "minecraft.instances.rename" | "minecraft.instances.create" | "minecraft.instances.duplicate" | "minecraft.instances.settings.update" => &[ModulePermission::WriteModuleData],
            "minecraft.instances.export" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
            "minecraft.instances.import" => &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
            "minecraft.instances.settings.get" => &[ModulePermission::ReadModuleData],
            _ => bail!("module operation is not registered with the host"),
        };

        let declared: BTreeSet<_> = manifest.permissions.iter()
            .map(|declaration| declaration.permission).collect();
        let approved = self.approved_set(&manifest.id, &manifest.version);
        for permission in required {
            if !declared.contains(permission) {
                bail!("module manifest does not declare the permission required for '{method}'");
            }
            if !approved.contains(permission) {
                bail!("permission '{permission:?}' has not been approved for module '{}' version '{}'",
                    manifest.id, manifest.version);
            }
        }
        Ok(())
    }

    fn approved_set(&self, module_id: &str, version: &str) -> BTreeSet<ModulePermission> {
        self.grants.iter()
            .find(|grant| grant.module_id == module_id && grant.version == version)
            .map(|grant| grant.permissions.iter().copied().collect())
            .unwrap_or_default()
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!("unsupported permission store schema {}", self.schema_version);
        }
        let mut identities = BTreeSet::new();
        for grant in &self.grants {
            if !valid_module_id(&grant.module_id) || !valid_version(&grant.version) {
                bail!("permission store contains an invalid module identity or version");
            }
            if !identities.insert((grant.module_id.as_str(), grant.version.as_str())) {
                bail!("permission store contains duplicate module-version entries");
            }
            let unique: BTreeSet<_> = grant.permissions.iter().collect();
            if unique.len() != grant.permissions.len() {
                bail!("permission store contains duplicate permissions");
            }
        }
        Ok(())
    }

    fn save(&self, data_root: &Path) -> Result<()> {
        self.validate()?;
        fs::create_dir_all(data_root)
            .with_context(|| format!("cannot create data directory {}", data_root.display()))?;
        let path = store_path(data_root);
        if let Ok(metadata) = fs::symlink_metadata(&path) {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                bail!("refusing to replace a non-regular permission store");
            }
        }

        let temp_path = data_root.join(format!(
            ".{STORE_FILE}.{}.{}.tmp",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let bytes = serde_json::to_vec_pretty(self)?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp_path)
            .with_context(|| format!("cannot create temporary permission store {}", temp_path.display()))?;
        let write_result = (|| -> Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            replace_file(&temp_path, &path)?;
            Ok(())
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        write_result
    }
}

fn replace_file(temp: &Path, destination: &Path) -> Result<()> {
    #[cfg(windows)]
    if destination.exists() {
        let backup = destination.with_extension(format!(
            "json.{}.{}.bak",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::rename(destination, &backup).context("staging previous permission store")?;
        if let Err(error) = fs::rename(temp, destination) {
            let _ = fs::rename(&backup, destination);
            return Err(error).context("publishing updated permission store");
        }
        let _ = fs::remove_file(backup);
        return Ok(());
    }
    fs::rename(temp, destination).context("publishing permission store")
}

fn store_path(data_root: &Path) -> PathBuf {
    data_root.join(STORE_FILE)
}

fn valid_module_id(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 3 && parts.iter().all(|part| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_lowercase()
            && part.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
            && part.bytes().all(|byte|
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
            )
    })
}

fn valid_version(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64
        && value.bytes().all(|byte|
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
        )
        && value != "." && value != ".."
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_system::manifest::{
        Architecture, CoreCompatibility, OperatingSystem, PermissionGrant, PlatformTarget,
    };
    use crate::module_system::protocol::ProtocolRange;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ferrum-permissions-{}-{nonce}", std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    fn manifest(version: &str) -> ModuleManifest {
        ModuleManifest {
            schema_version: 1,
            id: "io.github.example.minecraft".into(),
            name: "Minecraft".into(),
            version: version.into(),
            description: String::new(),
            protocol: ProtocolRange { major: 1, min_minor: 0, max_minor: 0 },
            core_compatibility: CoreCompatibility {
                minimum_version: "1.0.0".into(), maximum_version: None,
            },
            targets: vec![PlatformTarget {
                os: OperatingSystem::Linux, architecture: Architecture::X86_64,
            }],
            entrypoint: "bin/module".into(),
            permissions: vec![
                PermissionGrant {
                    permission: ModulePermission::ReadGameDirectory,
                    reason: "Read selected game metadata".into(),
                },
                PermissionGrant {
                    permission: ModulePermission::WriteGameDirectory,
                    reason: "Deploy mod files".into(),
                },
            ],
            game_ids: vec!["minecraft".into()],
        }
    }

    #[test]
    fn rpc_authorization_requires_declared_and_version_scoped_approval() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::ReadModuleData,
            reason: "Read Minecraft instance metadata".into(),
        });
        let mut store = PermissionStore::load(&temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.instances.list").is_err());
        store.grant_permissions(
            &item,
            &[ModulePermission::ReadModuleData],
            &temp.0,
        ).unwrap();
        let reloaded = PermissionStore::load(&temp.0).unwrap();
        assert!(reloaded.authorize_method(&item, "minecraft.instances.list").is_ok());
        assert!(reloaded.authorize_method(&manifest("2.0.0"), "minecraft.instances.list").is_err());
        assert!(reloaded.authorize_method(&item, "minecraft.unregistered.operation").is_err());
        assert!(reloaded.authorize_method(&item, "minecraft.instances.remove").is_err());
    }

    #[test]
    fn modrinth_update_check_is_read_only_and_apply_requires_write_approval() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        for permission in [
            ModulePermission::ReadModuleData,
            ModulePermission::WriteModuleData,
            ModulePermission::NetworkAccess,
        ] {
            item.permissions.push(PermissionGrant {
                permission,
                reason: "Studio Modrinth update workflow".into(),
            });
        }
        let mut store = PermissionStore::load(&temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.check_updates").is_err());
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.apply_update").is_err());
        store.grant_permissions(&item, &[
            ModulePermission::ReadModuleData,
            ModulePermission::NetworkAccess,
        ], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.check_updates").is_ok());
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.apply_update").is_err());
        store.grant_permissions(&item, &[ModulePermission::WriteModuleData], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.apply_update").is_ok());
    }

    #[test]
    fn modrinth_pin_changes_require_read_and_write_approval_but_not_network() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::ReadModuleData,
            reason: "Read mod metadata".into(),
        });
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::WriteModuleData,
            reason: "Save pin preferences".into(),
        });
        let mut store = PermissionStore::load(&temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.set_pin").is_err());
        store.grant_permissions(&item, &[ModulePermission::ReadModuleData], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.set_pin").is_err());
        store.grant_permissions(&item, &[ModulePermission::WriteModuleData], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.modrinth.set_pin").is_ok());
    }

    #[test]
    fn curseforge_operations_require_explicit_stored_credential_permission() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        for permission in [
            ModulePermission::ReadModuleData,
            ModulePermission::WriteModuleData,
            ModulePermission::NetworkAccess,
            ModulePermission::UseStoredCredentials,
        ] {
            item.permissions.push(PermissionGrant {
                permission,
                reason: "CurseForge integration".into(),
            });
        }
        let mut store = PermissionStore::load(&temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.search").is_err());
        store.grant_permissions(&item, &[
            ModulePermission::ReadModuleData,
            ModulePermission::NetworkAccess,
        ], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.search").is_err());
        store.grant_permissions(&item, &[ModulePermission::UseStoredCredentials], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.search").is_ok());
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.add").is_err());
        store.grant_permissions(&item, &[ModulePermission::WriteModuleData], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.add").is_ok());
    }

    #[test]
    fn curseforge_update_check_is_read_only_and_apply_requires_write_and_credentials() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        for permission in [
            ModulePermission::ReadModuleData,
            ModulePermission::WriteModuleData,
            ModulePermission::NetworkAccess,
            ModulePermission::UseStoredCredentials,
        ] {
            item.permissions.push(PermissionGrant {
                permission,
                reason: "CurseForge update management".into(),
            });
        }
        let mut store = PermissionStore::load(&temp.0).unwrap();
        store.grant_permissions(&item, &[
            ModulePermission::ReadModuleData,
            ModulePermission::NetworkAccess,
            ModulePermission::UseStoredCredentials,
        ], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.check_updates").is_ok());
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.apply_update").is_err());
        store.grant_permissions(&item, &[ModulePermission::WriteModuleData], &temp.0).unwrap();
        assert!(store.authorize_method(&item, "minecraft.studio.curseforge.apply_update").is_ok());
    }

    #[test]
    fn direct_url_update_requires_read_and_write_approval_without_network_or_credentials() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::ReadModuleData, reason: "Review Packwiz metafiles".into(),
        });
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::WriteModuleData, reason: "Apply selected URL replacement".into(),
        });
        let mut store=PermissionStore::load(&temp.0).unwrap();
        assert!(store.authorize_method(&item,"minecraft.studio.direct_url.apply_update").is_err());
        store.grant_permissions(&item,&[ModulePermission::ReadModuleData],&temp.0).unwrap();
        assert!(store.authorize_method(&item,"minecraft.studio.direct_url.apply_update").is_err());
        store.grant_permissions(&item,&[ModulePermission::WriteModuleData],&temp.0).unwrap();
        assert!(store.authorize_method(&item,"minecraft.studio.direct_url.apply_update").is_ok());
    }

    #[test]
    fn curseforge_pin_management_requires_read_and_write_but_not_network_or_credentials() {
        let temp = TestDirectory::new();
        let mut item = manifest("1.0.0");
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::ReadModuleData, reason: "Read mod metadata".into(),
        });
        item.permissions.push(PermissionGrant {
            permission: ModulePermission::WriteModuleData, reason: "Save pin preferences".into(),
        });
        let mut store=PermissionStore::load(&temp.0).unwrap();
        assert!(store.authorize_method(&item,"minecraft.studio.curseforge.set_pin").is_err());
        store.grant_permissions(&item,&[ModulePermission::ReadModuleData],&temp.0).unwrap();
        assert!(store.authorize_method(&item,"minecraft.studio.curseforge.set_pin").is_err());
        store.grant_permissions(&item,&[ModulePermission::WriteModuleData],&temp.0).unwrap();
        assert!(store.authorize_method(&item,"minecraft.studio.curseforge.set_pin").is_ok());
    }

    #[test]
    fn missing_store_means_no_permissions_are_granted() {
        let temp = TestDirectory::new();
        let store = PermissionStore::load(&temp.0).unwrap();
        assert_eq!(store.missing_permissions(&manifest("1.0.0")).unwrap().len(), 2);
    }

    #[test]
    fn grants_are_persisted_and_scoped_to_exact_version() {
        let temp = TestDirectory::new();
        let mut store = PermissionStore::load(&temp.0).unwrap();
        let first = manifest("1.0.0");
        store.grant_permissions(&first, &[ModulePermission::ReadGameDirectory], &temp.0).unwrap();

        let reloaded = PermissionStore::load(&temp.0).unwrap();
        assert_eq!(reloaded.missing_permissions(&first).unwrap(),
            vec![ModulePermission::WriteGameDirectory]);
        assert_eq!(reloaded.missing_permissions(&manifest("1.1.0")).unwrap().len(), 2);
    }

    #[test]
    fn set_permissions_replaces_and_can_clear_approvals() {
        let temp = TestDirectory::new();
        let mut store = PermissionStore::load(&temp.0).unwrap();
        let item = manifest("1.0.0");
        store.set_permissions(&item, &[
            ModulePermission::ReadGameDirectory,
            ModulePermission::WriteGameDirectory,
        ], &temp.0).unwrap();
        store.set_permissions(&item, &[ModulePermission::ReadGameDirectory], &temp.0).unwrap();
        let loaded = PermissionStore::load(&temp.0).unwrap();
        assert_eq!(loaded.missing_permissions(&item).unwrap(),
            vec![ModulePermission::WriteGameDirectory]);
        loaded.clone().set_permissions(&item, &[], &temp.0).unwrap();
        let cleared = PermissionStore::load(&temp.0).unwrap();
        assert_eq!(cleared.missing_permissions(&item).unwrap().len(), 2);
    }

    #[test]
    fn refuses_to_grant_undeclared_permissions() {
        let temp = TestDirectory::new();
        let mut store = PermissionStore::load(&temp.0).unwrap();
        assert!(store.grant_permissions(&manifest("1.0.0"),
            &[ModulePermission::NetworkAccess], &temp.0).is_err());
        assert!(!store_path(&temp.0).exists());
    }

    #[test]
    fn revokes_only_the_requested_version() {
        let temp = TestDirectory::new();
        let mut store = PermissionStore::load(&temp.0).unwrap();
        for version in ["1.0.0", "2.0.0"] {
            let item = manifest(version);
            store.grant_permissions(&item, &[ModulePermission::ReadGameDirectory], &temp.0).unwrap();
        }
        store.revoke_module_version("io.github.example.minecraft", "1.0.0", &temp.0).unwrap();
        let loaded = PermissionStore::load(&temp.0).unwrap();
        assert_eq!(loaded.missing_permissions(&manifest("1.0.0")).unwrap().len(), 2);
        assert_eq!(loaded.missing_permissions(&manifest("2.0.0")).unwrap().len(), 1);
    }

    #[test]
    fn rejects_duplicate_module_version_records() {
        let store = PermissionStore {
            schema_version: 1,
            grants: vec![
                ModuleVersionGrant {
                    module_id: "io.github.example.game".into(),
                    version: "1.0.0".into(),
                    permissions: vec![ModulePermission::NetworkAccess],
                },
                ModuleVersionGrant {
                    module_id: "io.github.example.game".into(),
                    version: "1.0.0".into(),
                    permissions: vec![ModulePermission::ReadModuleData],
                },
            ],
        };
        assert!(store.validate().is_err());
    }
}
