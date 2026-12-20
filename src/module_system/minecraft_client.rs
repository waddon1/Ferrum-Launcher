//! Host-side client for the installed first-party Minecraft module.
//!
//! This adapter deliberately returns `None` when the module is absent or has
//! not received the read permission it needs. Callers can then retain the
//! legacy implementation without silently granting authority.

use crate::module_system::{
    host::ModuleProcess,
    manifest::{Architecture, ModuleManifest, OperatingSystem},
    minecraft::{ListInstancesResponse, method},
    permissions::PermissionStore,
    registry::{InstalledModule, discover_installed_modules},
};
use anyhow::{Context, Result, bail};
use std::path::Path;

pub const MINECRAFT_MODULE_ID: &str = "io.github.waddon1.minecraft";

/// Read-only result from the independently installed Minecraft module.
pub async fn list_instances(data_root: &Path) -> Result<Option<ListInstancesResponse>> {
    let report = discover_installed_modules(data_root)?;
    let installed: Vec<&InstalledModule> = report
        .modules
        .iter()
        .filter(|module| module.manifest.id == MINECRAFT_MODULE_ID)
        .collect();

    if installed.is_empty() {
        if let Some(issue) = report
            .issues
            .iter()
            .find(|issue| issue.path.to_string_lossy().contains(MINECRAFT_MODULE_ID))
        {
            bail!(
                "installed Minecraft module could not be validated: {}",
                issue.message
            );
        }
        return Ok(None);
    }
    if installed.len() != 1 {
        bail!(
            "multiple versions of the first-party Minecraft module are installed; select one version before use"
        );
    }

    let module = installed[0];
    ensure_supported_platform(&module.manifest)?;
    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing module access")?;
    if permissions
        .missing_permissions(&module.manifest)?
        .contains(&crate::module_system::manifest::ModulePermission::ReadModuleData)
    {
        return Ok(None);
    }

    let args = vec![
        "--data-root".to_owned(),
        data_root.to_string_lossy().into_owned(),
    ];
    let mut process = ModuleProcess::start(
        &module.executable,
        &args,
        &module.manifest,
        env!("CARGO_PKG_VERSION"),
    )
    .await?;
    let result = process
        .request_authorized_typed::<ListInstancesResponse>(
            &module.manifest,
            &permissions,
            method::LIST_INSTANCES,
            serde_json::json!({}),
        )
        .await;
    let termination = process.terminate().await;
    let response = result?;
    termination.context("Minecraft module did not terminate cleanly")?;
    Ok(Some(response))
}

fn ensure_supported_platform(manifest: &ModuleManifest) -> Result<()> {
    let (os, architecture) = current_platform();
    if !manifest
        .targets
        .iter()
        .any(|target| target.os == os && target.architecture == architecture)
    {
        bail!(
            "Minecraft module {} does not support this platform",
            manifest.version
        );
    }
    Ok(())
}

fn current_platform() -> (OperatingSystem, Architecture) {
    let os = if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    };
    let architecture = if cfg!(target_arch = "aarch64") {
        Architecture::Aarch64
    } else {
        Architecture::X86_64
    };
    (os, architecture)
}
