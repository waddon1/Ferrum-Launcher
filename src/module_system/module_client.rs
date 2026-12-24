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
    let mut value = request_value(data_root, module_id, method, params).await?;
    if let Some(object) = value.as_object_mut() {
        object.remove("installation_tracking");
    }
    serde_json::from_value(value).context("module response did not match the expected DTO")
}

/// Invoke a module and consume the standard FME installation event/query envelope.
/// Modules report completed operations; Core performs and persists all tracking.
pub async fn request_value(
    data_root: &Path,
    module_id: &str,
    method: &str,
    params: Value,
) -> Result<Value> {
    let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)
        .context("cannot load module activation state; refusing module access")?;
    if !lifecycle.is_enabled(module_id)? {
        bail!("module '{module_id}' is disabled in Ferrum; enable it in the Modules screen before invoking it");
    }
    let module = find_installed_module(data_root, module_id)?;
    ensure_supported_platform(&module.manifest)?;
    module.manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;
    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing module access")?;
    let args = vec!["--data-root".to_owned(), data_root.to_string_lossy().into_owned()];
    let mut process = ModuleProcess::start(
        &module.executable, &args, &module.manifest, env!("CARGO_PKG_VERSION"),
    ).await?;
    let result = process.request_authorized(
        &module.manifest, &permissions, method, params,
    ).await;
    let termination = process.terminate().await;
    let response = result?;
    termination.context("module did not terminate cleanly")?;
    match response {
        crate::module_system::protocol::ResponseOutcome::Success(value) =>
            process_installation_envelope(data_root, module_id, value),
        crate::module_system::protocol::ResponseOutcome::Error(error) =>
            bail!("module operation '{}' failed ({}): {}", method, error.code, error.message),
    }
}

/// Consume host-owned installation events and read requests attached to a module
/// response. The envelope is removed before the response reaches UI/domain callers.
fn process_installation_envelope(data_root: &Path, module_id: &str, mut value: Value) -> Result<Value> {
    let events = value.as_object_mut()
        .and_then(|object| object.remove("fme_installation_events"))
        .and_then(|items| items.as_array().cloned()).unwrap_or_default();
    let queries = value.as_object_mut()
        .and_then(|object| object.remove("fme_installation_queries"))
        .and_then(|items| items.as_array().cloned()).unwrap_or_default();
    if events.is_empty() && queries.is_empty() { return Ok(value); }

    let mut recorded = Vec::new();
    let mut verified = Vec::new();
    let mut errors = Vec::new();
    for event in events {
        let component = event.get("component_id").and_then(Value::as_str);
        let root = event.get("installation_root").and_then(Value::as_str);
        let version = event.get("version").and_then(Value::as_str);
        let source = event.get("source").and_then(Value::as_str);
        let tracked_paths: Vec<String> = event.get("tracked_paths").and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        match (component, root, version, source) {
            (Some(component), Some(root), Some(version), Some(source)) =>
                match crate::installation_registry::record_installation_scoped(
                    data_root, module_id, component, Path::new(root), version, source, &tracked_paths,
                ) {
                    Ok(record) => recorded.push(serde_json::json!({
                        "component_id": record.component_id,
                        "installation_root": record.installation_root,
                        "version": record.version,
                        "source": record.source,
                        "file_count": record.files.len()
                    })),
                    Err(error) => errors.push(format!("{component}: {error:#}")),
                },
            _ => errors.push("module returned a malformed installation event".into()),
        }
    }
    for query in queries {
        let component = query.get("component_id").and_then(Value::as_str);
        let root = query.get("installation_root").and_then(Value::as_str);
        let observed = query.get("observed_version").and_then(Value::as_str);
        match (component, root) {
            (Some(component), Some(root)) =>
                match crate::installation_registry::verify_installation_scoped(
                    data_root, module_id, component, Path::new(root), observed,
                ) {
                    Ok(report) => verified.push(serde_json::to_value(report)?),
                    Err(error) => errors.push(format!("{component}: {error:#}")),
                },
            _ => errors.push("module returned a malformed installation query".into()),
        }
    }
    if let Some(object) = value.as_object_mut() {
        object.insert("installation_tracking".into(), serde_json::json!({
            "recorded": recorded, "verified": verified, "errors": errors
        }));
    }
    Ok(value)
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
        _ => {
            let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)?;
            if let Some(version) = lifecycle.active_version(module_id)? {
                return matching.into_iter().find(|module| module.manifest.version == version)
                    .ok_or_else(|| anyhow::anyhow!("selected version {version} of module '{module_id}' is not installed"));
            }
            matching.into_iter().max_by(|a, b| compare_versions(&a.manifest.version, &b.manifest.version))
                .ok_or_else(|| anyhow::anyhow!("module '{module_id}' has no valid installed versions"))
        }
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
    if let Some(result) = dispatch_core_nexus_action(data_root, contribution, action, &mut on_progress).await? {
        return Ok(result);
    }
    request_value(data_root, &contribution.module_id, &action.method, action.params.clone()).await
}

/// Dispatch a declared UI action while forwarding module progress notifications.
pub async fn dispatch_ui_action_with_progress<F>(
    data_root: &Path, contribution: &UiContribution, action: &UiAction, on_progress: F,
) -> Result<Value>
where F: FnMut(Value) {
    contribution.validate(&contribution.module_id)
        .map_err(|error| anyhow::anyhow!("invalid module UI contribution: {error}"))?;
    if !contains_action(
        &contribution.screens.iter().flat_map(|screen| screen.nodes.iter()).cloned().collect::<Vec<_>>(),
        action,
    ) { bail!("requested UI action was not declared by the module contribution"); }
    if let Some(result) = dispatch_core_nexus_action(data_root, contribution, action).await? {
        return Ok(result);
    }

    let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)
        .context("cannot load module activation state; refusing module access")?;
    if !lifecycle.is_enabled(&contribution.module_id)? {
        bail!("module '{}' is disabled in Ferrum; enable it in the Modules screen before invoking it", contribution.module_id);
    }
    let module = find_installed_module(data_root, &contribution.module_id)?;
    ensure_supported_platform(&module.manifest)?;
    module.manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;
    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing module access")?;
    let args = vec!["--data-root".to_owned(), data_root.to_string_lossy().into_owned()];
    let mut process = ModuleProcess::start(
        &module.executable, &args, &module.manifest, env!("CARGO_PKG_VERSION")
    ).await?;
    let result = process.request_authorized_with_progress(
        &module.manifest, &permissions, &action.method, action.params.clone(), on_progress
    ).await;
    let termination = process.terminate().await;
    let response = result?;
    termination.context("module did not terminate cleanly")?;
    match response {
        crate::module_system::protocol::ResponseOutcome::Success(value) =>
            process_installation_envelope(data_root, &contribution.module_id, value),
        crate::module_system::protocol::ResponseOutcome::Error(error) =>
            bail!("module operation '{}' failed ({}): {}", action.method, error.code, error.message),
    }
}

/// Execute the small set of Nexus operations owned by Core. The module
/// supplies only game/file identifiers; its Nexus API key never crosses the
/// process boundary. Every request is checked against the module's explicit
/// NetworkAccess and UseStoredCredentials grants.
async fn dispatch_core_nexus_action<F>(
    data_root: &Path,
    contribution: &UiContribution,
    action: &UiAction,
    on_progress: &mut F,
) -> Result<Option<Value>>
where
    F: FnMut(Value),
{
    if !action.method.starts_with("core.nexus.") {
        return Ok(None);
    }
    let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)
        .context("cannot load module activation state; refusing Core Nexus service access")?;
    if !lifecycle.is_enabled(&contribution.module_id)? {
        bail!("module '{}' is disabled in Ferrum", contribution.module_id);
    }
    let module = find_installed_module(data_root, &contribution.module_id)?;
    ensure_supported_platform(&module.manifest)?;
    module.manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;
    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing Core Nexus service access")?;
    permissions.authorize_core_service(
        &module.manifest,
        &[
            crate::module_system::manifest::ModulePermission::NetworkAccess,
            crate::module_system::manifest::ModulePermission::UseStoredCredentials,
        ],
    )?;

    let result = match action.method.as_str() {
        "core.nexus.account.status" => serde_json::json!({
            "connected": crate::secrets::has_nexus_api_key()
        }),
        "core.nexus.account.validate" => {
            let client = crate::nexus::NexusClient::from_saved_account()?;
            serde_json::to_value(client.validate_account().await?)?
        }
        "core.nexus.file.download_links" => {
            let game_domain = action.params.get("game_domain").and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("Core Nexus request is missing game_domain"))?;
            let file_version_id = action.params.get("file_version_id").and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("Core Nexus request is missing file_version_id"))?;
            let nxm_key = action.params.get("nxm_key").and_then(Value::as_str);
            let nxm_expires = action.params.get("nxm_expires").and_then(Value::as_i64);
            if action.params.get("nxm_key").is_some() != action.params.get("nxm_expires").is_some() {
                bail!("Core Nexus request must provide both nxm_key and nxm_expires");
            }
            let client = crate::nexus::NexusClient::from_saved_account()?;
            let (links, expires_at) = client.download_links(
                game_domain, file_version_id, nxm_key, nxm_expires
            ).await?;
            serde_json::json!({ "links": links, "expires_at": expires_at })
        }
        "core.nexus.file.download" => {
            let game_domain = action.params.get("game_domain").and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("Core Nexus request is missing game_domain"))?;
            let file_version_id = action.params.get("file_version_id").and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("Core Nexus request is missing file_version_id"))?;
            let client = crate::nexus::NexusClient::from_saved_account()?;
            let expected_size = action.params.get("expected_size").and_then(Value::as_u64);
            let (path, size_in_bytes, sha256) = client.download_file_version(
                game_domain,
                file_version_id,
                data_root,
                expected_size,
                |downloaded_bytes, total_bytes| {
                    on_progress(serde_json::json!({
                        "status": "downloading",
                        "file_version_id": file_version_id,
                        "downloaded_bytes": downloaded_bytes,
                        "total_bytes": total_bytes
                    }));
                },
            ).await?;
            serde_json::json!({
                "file_version_id": file_version_id,
                "path": path,
                "size_in_bytes": size_in_bytes,
                "sha256": sha256,
                "status": "downloaded"
            })
        }
        method => bail!("unknown Core Nexus service method '{method}'"),
    };
    Ok(Some(result))
}

fn contains_action(nodes: &[UiNode], requested: &UiAction) -> bool {
    nodes.iter().any(|node| match node {
        UiNode::Action { action, .. } | UiNode::ModpackCard { action, .. } =>
            declared_action_matches(action, requested),
        UiNode::DataList { row_action, row_actions, refresh_action, .. } => row_action.iter()
            .chain(row_actions.iter().map(|row| &row.action))
            .chain(refresh_action.iter())
            .any(|action| declared_action_matches(action, requested)),
        UiNode::Group { children, .. } | UiNode::Dialog { children, .. } =>
            contains_action(children, requested),
        _ => false,
    })
}

/// Dynamic UI values are substituted by the renderer before dispatch. Accept
/// those values only where the original contribution explicitly declared an
/// input or item placeholder; keep all literal structure and values exact.
fn declared_action_matches(declared: &UiAction, requested: &UiAction) -> bool {
    declared.method == requested.method && params_match(&declared.params, &requested.params)
}

fn params_match(declared: &Value, requested: &Value) -> bool {
    match declared {
        Value::Object(object) if object.len() == 1
            && (object.contains_key("$input") || object.contains_key("$item")) => true,
        Value::Object(object) if object.len() == 1 && object.get("$selected_version") == Some(&Value::Bool(true)) =>
            requested.as_str().is_some_and(|value| !value.is_empty() && value.len() <= 120),
        Value::Object(object) => {
            let Some(actual) = requested.as_object() else { return false; };
            object.len() == actual.len() && object.iter().all(|(key, value)| {
                actual.get(key).is_some_and(|candidate| params_match(value, candidate))
            })
        }
        Value::Array(items) => requested.as_array().is_some_and(|actual| {
            items.len() == actual.len() && items.iter().zip(actual).all(|(a, b)| params_match(a, b))
        }),
        _ => declared == requested,
    }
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
        let dynamic = UiAction {
            method: "game.install".into(),
            params: serde_json::json!({"name":{"$input":"pack-name"},"slug":{"$item":"slug"}}),
        };
        let resolved = UiAction {
            method: "game.install".into(),
            params: serde_json::json!({"name":"My Pack","slug":"example-pack"}),
        };
        assert!(declared_action_matches(&dynamic, &resolved));
        let forged = UiAction {
            method: "game.install".into(),
            params: serde_json::json!({"name":"My Pack","slug":"example-pack","extra":true}),
        };
        assert!(!declared_action_matches(&dynamic, &forged));
        assert!(!contains_action(&ui.screens[0].nodes, &UiAction {
            method: declared.method.clone(),
            params: serde_json::json!({"scope":"one"}),
        }));
        let selected_version = UiAction {
            method: "minecraft.modpacks.install_modrinth".into(),
            params: serde_json::json!({
                "project_slug": {"$item":"slug"},
                "instance_name": {"$item":"title"},
                "version_number": {"$selected_version": true}
            }),
        };
        let resolved_version = UiAction {
            method: "minecraft.modpacks.install_modrinth".into(),
            params: serde_json::json!({
                "project_slug": "example-pack",
                "instance_name": "Example Pack",
                "version_number": "2.4.0"
            }),
        };
        assert!(declared_action_matches(&selected_version, &resolved_version));
    }
}


fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parts = |value: &str| -> Vec<u64> {
        value.split(['-', '+']).next().unwrap_or(value)
            .split('.').map(|part| part.parse::<u64>().unwrap_or(0)).collect()
    };
    let a = parts(left);
    let b = parts(right);
    for index in 0..a.len().max(b.len()) {
        match a.get(index).copied().unwrap_or(0).cmp(&b.get(index).copied().unwrap_or(0)) {
            std::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    std::cmp::Ordering::Equal
}

/// Result of refreshing the generic module UI registry. Invalid or unavailable
/// modules are reported individually so one module cannot hide other screens.
#[derive(Clone, Debug, Default)]
pub struct UiDiscoveryReport {
    pub registered: usize,
    pub disabled: usize,
    pub issues: Vec<String>,
}

/// Query each enabled installed module for its declarative UI contribution.
/// The host owns rendering; module-provided actions remain permission checked.
pub async fn discover_ui_contributions(
    data_root: &Path,
) -> Result<(crate::module_system::ui_registry::UiContributionRegistry, UiDiscoveryReport)> {
    let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)
        .context("cannot load module activation state; refusing UI discovery")?;
    let discovery = discover_installed_modules(data_root)?;
    let mut registry = crate::module_system::ui_registry::UiContributionRegistry::default();
    let mut report = UiDiscoveryReport::default();

    for issue in discovery.issues {
        report.issues.push(format!("{}: {}", issue.path.display(), issue.message));
    }
    // Choose one exact installed version per module. An explicit user selection
    // wins; otherwise the newest installed version is the safe default.
    let mut selected_versions = std::collections::HashMap::<String, String>::new();
    for module in &discovery.modules {
        let id = &module.manifest.id;
        let chosen = match lifecycle.active_version(id)? {
            Some(version) => version.to_owned(),
            None => module.manifest.version.clone(),
        };
        selected_versions.entry(id.clone()).and_modify(|current| {
            if lifecycle.active_version(id).ok().flatten().is_none()
                && compare_versions(&chosen, current) == std::cmp::Ordering::Greater
            { *current = chosen.clone(); }
        }).or_insert(chosen);
    }
    for (id, version) in &selected_versions {
        if !discovery.modules.iter().any(|module| &module.manifest.id == id && &module.manifest.version == version) {
            report.issues.push(format!("{id}: selected version {version} is not installed; install it or select an installed version."));
        }
    }
    for module in discovery.modules {
        let id = module.manifest.id.clone();
        if !lifecycle.is_enabled(&id)? {
            report.disabled += 1;
            continue;
        }
        if selected_versions.get(&id).is_some_and(|version| version != &module.manifest.version) {
            continue;
        }
        match request::<UiContribution>(data_root, &id, "module.ui.describe", Value::Null).await {
            Ok(contribution) => match registry.register(contribution) {
                Ok(()) => report.registered += 1,
                Err(error) => report.issues.push(format!("{id}: invalid UI contribution: {error}")),
            },
            Err(error) => report.issues.push(format!("{id}: UI unavailable: {error:#}")),
        }
    }
    Ok((registry, report))
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    #[test]
    fn row_actions_declared_on_a_list_are_dispatchable() {
        let node: UiNode = serde_json::from_value(serde_json::json!({
            "type": "data_list", "id": "list", "key": "k", "collection": "items",
            "primary_field": "name", "secondary_fields": [],
            "row_actions": [{"label": "Go", "action": {"method": "m.go", "params": {"id": {"$item": "id"}}}}]
        })).unwrap();
        let mut action = UiAction { method: "m.go".into(), params: serde_json::json!({"id": "a"}) };
        assert!(contains_action(std::slice::from_ref(&node), &action));
        action.method = "m.other".into();
        assert!(!contains_action(&[node], &action));
    }
}


#[cfg(test)]
mod installation_bridge_tests {
    use super::*;
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    fn temp_root() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ferrum-module-install-bridge-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn consumes_module_installation_event_and_query_without_leaking_envelope() {
        let temp = temp_root();
        let data = temp.join("data");
        let install = temp.join("game");
        fs::create_dir_all(&install).unwrap();
        fs::write(install.join("managed.bin"), b"managed").unwrap();
        let response = serde_json::json!({
            "status": "updated",
            "fme_installation_events": [{
                "component_id": "lmp",
                "installation_root": install,
                "version": "1.1.1",
                "source": "test-updater"
            }]
        });
        let recorded = process_installation_envelope(&data, "io.github.example.game", response).unwrap();
        assert_eq!(recorded["status"], "updated");
        assert!(recorded.get("fme_installation_events").is_none());
        assert_eq!(recorded["installation_tracking"]["recorded"][0]["version"], "1.1.1");

        let query = serde_json::json!({
            "installed_version": "1.1.1",
            "fme_installation_queries": [{
                "component_id": "lmp",
                "installation_root": install,
                "observed_version": "1.1.1"
            }]
        });
        let verified = process_installation_envelope(&data, "io.github.example.game", query).unwrap();
        assert_eq!(verified["installation_tracking"]["verified"][0]["status"], "verified");
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn tracking_failure_does_not_turn_successful_module_operation_into_failure() {
        let temp = temp_root();
        let response = serde_json::json!({
            "status": "updated",
            "fme_installation_events": [{
                "component_id": "lmp",
                "installation_root": temp.join("missing"),
                "version": "1.1.1",
                "source": "test-updater"
            }]
        });
        let result = process_installation_envelope(&temp.join("data"), "io.github.example.game", response).unwrap();
        assert_eq!(result["status"], "updated");
        assert_eq!(result["installation_tracking"]["errors"].as_array().unwrap().len(), 1);
        fs::remove_dir_all(temp).unwrap();
    }
}
