//! Game-neutral client for invoking an installed module over the host protocol.
//!
//! Module method names and payloads are opaque to Core. The host authorizes each
//! operation against the installed manifest before dispatching it.

use crate::module_system::{
    host::ModuleProcess,
    protocol::{UiAction, UiContribution, UiNode},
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
    let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)
        .context("cannot load module activation state; refusing module access")?;
    if !lifecycle.is_enabled(module_id)? {
        bail!("module '{module_id}' is disabled in Ferrum; enable it in the Modules screen before invoking it");
    }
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

pub fn find_installed_module(
    data_root: &Path,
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


/// Dispatch a user-selected action from a previously validated module UI
/// contribution. The action must still be present in that exact contribution;
/// manifest permission checks are then applied by the normal RPC client.
pub async fn dispatch_ui_action(
    data_root: &Path,
    contribution: &UiContribution,
    action: &UiAction,
) -> Result<Value> {
    contribution
        .validate(&contribution.module_id)
        .map_err(|error| anyhow::anyhow!("invalid module UI contribution: {error}"))?;
    if !contains_action(&contribution.screens.iter().flat_map(|screen| screen.nodes.iter()).cloned().collect::<Vec<_>>(), action) {
        bail!("requested UI action was not declared by the module contribution");
    }
    request_value(data_root, &contribution.module_id, &action.method, action.params.clone()).await
}

fn contains_action(nodes: &[UiNode], requested: &UiAction) -> bool {
    nodes.iter().any(|node| match node {
        UiNode::Action { action, .. } => action == requested,
        UiNode::Group { children, .. } => contains_action(children, requested),
        UiNode::Text { .. } | UiNode::Status { .. } => false,
    })
}

#[cfg(test)]
mod ui_action_tests {
    use super::*;
    use crate::module_system::protocol::{UiScreen};

    fn contribution() -> UiContribution {
        UiContribution {
            schema_version: 1,
            module_id: "io.github.example.game".into(),
            screens: vec![UiScreen {
                id: "home".into(),
                title: "Home".into(),
                nodes: vec![UiNode::Group {
                    id: "tools".into(),
                    label: Some("Tools".into()),
                    children: vec![UiNode::Action {
                        id: "refresh".into(),
                        label: "Refresh".into(),
                        action: UiAction {
                            method: "game.refresh".into(),
                            params: serde_json::json!({"scope":"all"}),
                        },
                    }],
                }],
            }],
        }
    }

    #[test]
    fn accepts_only_actions_declared_in_the_contribution() {
        let ui = contribution();
        let declared = UiAction {
            method: "game.refresh".into(),
            params: serde_json::json!({"scope":"all"}),
        };
        let forged = UiAction {
            method: "game.delete_everything".into(),
            params: serde_json::json!({}),
        };
        assert!(contains_action(&ui.screens[0].nodes, &declared));
        assert!(!contains_action(&ui.screens[0].nodes, &forged));
        assert!(!contains_action(&ui.screens[0].nodes, &UiAction {
            method: declared.method.clone(),
            params: serde_json::json!({"scope":"one"}),
        }));
    }
}
