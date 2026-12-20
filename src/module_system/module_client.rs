//! Game-neutral client for invoking an installed module over the host protocol.
//!
//! Module method names and payloads are opaque to Core. The host authorizes each
//! operation against the installed manifest before dispatching it.

use crate::module_system::{
    host::ModuleProcess,
    manifest::{Architecture, ModuleManifest, OperatingSystem},
    permissions::PermissionStore,
    registry::{InstalledModule, discover_installed_modules},
};
use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::Path;

pub async fn request<T: DeserializeOwned>(
    data_root: &Path,
    module_id: &str,
    method: &str,
    params: Value,
) -> Result<T> {
    let module = find_installed_module(data_root, module_id)?;
    ensure_supported_platform(&module.manifest)?;

    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing module access")?;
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
        .request_authorized_typed::<T>(&module.manifest, &permissions, method, params)
        .await;
    let termination = process.terminate().await;
    let response = result?;
    termination.context("module did not terminate cleanly")?;
    Ok(response)
}

pub async fn request_value(
    data_root: &Path,
    module_id: &str,
    method: &str,
    params: Value,
) -> Result<Value> {
    request(data_root, module_id, method, params).await
}

pub fn find_installed_module<'a>(
    data_root: &'a Path,
    module_id: &str,
) -> Result<InstalledModule> {
    if module_id.trim().is_empty() {
        bail!("module identifier must not be empty");
    }
    let report = discover_installed_modules(data_root)?;
    let matching: Vec<_> = report.modules.into_iter()
        .filter(|module| module.manifest.id == module_id)
        .collect();
    match matching.len() {
        0 => {
            if let Some(issue) = report.issues.iter()
                .find(|issue| issue.path.to_string_lossy().contains(module_id))
            {
                bail!("installed module '{module_id}' could not be validated: {}", issue.message);
            }
            bail!("module '{module_id}' is not installed");
        }
        1 => Ok(matching.into_iter().next().expect("one matching module")),
        count => bail!(
            "module '{module_id}' has {count} installed versions; select an exact version before invoking it"
        ),
    }
}

fn ensure_supported_platform(manifest: &ModuleManifest) -> Result<()> {
    let os = match std::env::consts::OS {
        "linux" => OperatingSystem::Linux,
        "windows" => OperatingSystem::Windows,
        _ => bail!("modules are not supported on this operating system"),
    };
    let architecture = match std::env::consts::ARCH {
        "x86_64" => Architecture::X86_64,
        "aarch64" => Architecture::Aarch64,
        _ => bail!("modules are not supported on this CPU architecture"),
    };
    if !manifest.targets.iter().any(|target|
        target.os == os && target.architecture == architecture
    ) {
        bail!("module '{}' does not support this platform", manifest.id);
    }
    Ok(())
}
