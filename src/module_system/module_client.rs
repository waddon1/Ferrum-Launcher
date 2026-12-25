//! Game-neutral client for invoking an installed module over the host protocol.
//!
//! Module method names and payloads are opaque to Core. The host authorizes each
//! operation against the installed manifest before dispatching it.

use crate::module_system::{
    host::ModuleProcess,
    protocol::{UiAction, UiContribution, UiNode},
    manifest::{Architecture, ModuleManifest, ModulePermission, OperatingSystem},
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
        crate::module_system::protocol::ResponseOutcome::Success(value) => {
            let value = process_installation_envelope(data_root, module_id, value)?;
            process_nexus_request_envelope(&module.manifest, &permissions, method, value).await
        }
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

const MAX_NEXUS_MODULE_REQUESTS: usize = 1;
const MASS_EFFECT_LMP_DOMAIN: &str = "masseffectlegendaryedition";
const MASS_EFFECT_LMP_MOD_ID: u64 = 2009;

fn validate_nexus_method_permissions(method: &str, declared: &[ModulePermission]) -> Result<()> {
    if !matches!(
        method,
        "mass_effect.nexus.lmp_files" | "mass_effect.update.chain.check"
    ) {
        bail!("module method is not allowed to request Nexus credentials");
    }
    if !declared.contains(&ModulePermission::NetworkAccess)
        || !declared.contains(&ModulePermission::UseStoredCredentials)
    {
        bail!("Nexus requests require both network_access and use_stored_credentials in the method declaration");
    }
    Ok(())
}

fn parse_mass_effect_lmp_nexus_request(
    value: &Value,
    method: &str,
) -> Result<(String, String, u64, Option<String>)> {
    let requests = value
        .get("nexus_requests")
        .and_then(Value::as_array)
        .context("module Nexus request envelope must contain an array")?;
    if requests.len() != MAX_NEXUS_MODULE_REQUESTS {
        bail!("Mass Effect LMP metadata requests must contain exactly one operation");
    }

    let request = requests.first().context("missing Nexus metadata request")?;
    let object = request
        .as_object()
        .context("Nexus metadata request must be an object")?;
    let request_id = object.get("id").and_then(Value::as_str)
        .context("Nexus metadata request is missing its ID")?;
    let operation = object.get("operation").and_then(Value::as_str)
        .context("Nexus metadata request is missing its operation")?;
    let game_domain = object.get("game_domain").and_then(Value::as_str)
        .context("Nexus metadata request is missing its game domain")?;
    let mod_id = object.get("mod_id").and_then(Value::as_u64)
        .context("Nexus metadata request is missing its numeric mod ID")?;
    let installed_version = object.get("installed_version").and_then(Value::as_str)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_string);

    let expected = match method {
        "mass_effect.nexus.lmp_files" => ("lmp-files", false),
        "mass_effect.update.chain.check" => ("lmp-update-chain", true),
        _ => bail!("module method is not allowed to request Nexus metadata"),
    };
    if object.len() != if expected.1 { 5 } else { 4 }
        || request_id != expected.0
        || operation != "mod_files"
        || game_domain != MASS_EFFECT_LMP_DOMAIN
        || mod_id != MASS_EFFECT_LMP_MOD_ID
        || expected.1 != installed_version.is_some()
        || installed_version.as_ref().is_some_and(|version| version.len() > 128)
    {
        bail!("Mass Effect module requested a Nexus operation outside the approved LMP metadata scope");
    }

    Ok((request_id.to_string(), game_domain.to_string(), mod_id, installed_version))
}

/// Build a chain using only Nexus's author-declared old-file -> new-file
/// relationships. No ordering or patch semantics are inferred from file IDs,
/// names or upload dates; ambiguous branches and missing files fail closed.
fn plan_nexus_lmp_updates(
    files: &Value,
    file_updates: &Value,
    installed_version: &str,
) -> Result<Value, String> {
    const MAX_FILES: usize = 500;
    const MAX_STEPS: usize = 50;

    let files = files.as_array().ok_or("Nexus did not return an LMP file list")?;
    let updates = file_updates.as_array().ok_or("Nexus did not return LMP file-update relationships")?;
    if files.len() > MAX_FILES || updates.len() > MAX_FILES {
        return Err("Nexus returned an oversized LMP update graph; no update plan was created.".into());
    }

    let mut file_by_id = std::collections::BTreeMap::<u64, &Value>::new();
    let mut installed_matches = Vec::<u64>::new();
    for file in files {
        let id = file.get("file_id").and_then(Value::as_u64)
            .ok_or("Nexus returned an LMP file without a numeric file ID")?;
        if file_by_id.insert(id, file).is_some() {
            return Err(format!("Nexus returned duplicate metadata for LMP file {id}."));
        }
        let file_version = file.get("version").and_then(Value::as_str).unwrap_or("").trim();
        let mod_version = file.get("mod_version").and_then(Value::as_str).unwrap_or("").trim();
        // Nexus distinguishes the archive's version from the game-mod release.
        // Prefer mod_version; use version only when mod_version is absent.
        let installed_release = if mod_version.is_empty() { file_version } else { mod_version };
        if installed_release == installed_version.trim() {
            installed_matches.push(id);
        }
    }
    if installed_matches.is_empty() {
        return Err(format!(
            "Installed LMP version {installed_version} is not represented in the live Nexus file metadata. Ferrum will not guess an update starting file; use the full-package installer or inspect the installation."
        ));
    }
    if installed_matches.len() > 1 {
        return Err(format!(
            "Installed LMP version {installed_version} matches multiple Nexus files. The update starting point is ambiguous."
        ));
    }

    let mut outgoing = std::collections::BTreeMap::<u64, Vec<u64>>::new();
    for edge in updates {
        let old_id = edge.get("old_file_id").and_then(Value::as_u64)
            .ok_or("Nexus returned an update relationship without an old file ID")?;
        let new_id = edge.get("new_file_id").and_then(Value::as_u64)
            .ok_or("Nexus returned an update relationship without a new file ID")?;
        if old_id == 0 || new_id == 0 || old_id == new_id {
            return Err("Nexus returned an invalid LMP file-update relationship.".into());
        }
        let targets = outgoing.entry(old_id).or_default();
        if !targets.contains(&new_id) {
            targets.push(new_id);
        }
    }

    let mut visited = std::collections::BTreeSet::<u64>::new();
    let mut current = installed_matches[0];
    visited.insert(current);
    let mut steps = Vec::<Value>::new();

    loop {
        let Some(targets) = outgoing.get(&current) else { break; };
        if targets.is_empty() { break; }
        if targets.len() != 1 {
            return Err(format!(
                "Nexus declares multiple successor files after LMP file {current}. The update chain branches, so Ferrum will not guess which package to apply."
            ));
        }
        let next_id = targets[0];
        if !visited.insert(next_id) {
            return Err("Nexus LMP file-update relationships contain a cycle; no update plan was created.".into());
        }
        let file = file_by_id.get(&next_id)
            .ok_or_else(|| format!("Nexus update relationship points to file {next_id}, but its file metadata is missing."))?;
        let category = file.get("category_name").and_then(Value::as_str).unwrap_or("UNKNOWN");
        if matches!(category.to_ascii_lowercase().as_str(), "archived" | "deleted" | "old_version") {
            return Err(format!(
                "Nexus's next declared LMP file {next_id} is categorised as {category}; Ferrum stopped rather than skipping a required step."
            ));
        }

        let name = file.get("name").and_then(Value::as_str).unwrap_or("LMP update");
        let file_version = file.get("version").and_then(Value::as_str).unwrap_or("");
        let mod_version = file.get("mod_version").and_then(Value::as_str).unwrap_or("");
        let version = if mod_version.trim().is_empty() { file_version } else { mod_version };
        let file_name = file.get("file_name").and_then(Value::as_str).unwrap_or("");
        let size = file.get("size_in_bytes").and_then(Value::as_u64);
        steps.push(serde_json::json!({
            "step": steps.len() + 1,
            "file_id": next_id,
            "name": name,
            "version": version,
            "mod_version": mod_version,
            "file_version": file_version,
            "category_name": category,
            "file_name": file_name,
            "size_in_bytes": size,
            "nexus_url": format!(
                "https://www.nexusmods.com/{}/mods/{}?tab=files&file_id={}",
                MASS_EFFECT_LMP_DOMAIN, MASS_EFFECT_LMP_MOD_ID, next_id
            ),
            "requires_manual_download_authorisation": true,
            "archive_is_not_assumed_to_be_a_binary_delta": true
        }));
        if steps.len() > MAX_STEPS {
            return Err("Nexus LMP update chain exceeds 50 steps; no automatic plan was created.".into());
        }
        current = next_id;
    }

    let target_version = steps.last()
        .and_then(|step| step.get("version"))
        .and_then(Value::as_str)
        .unwrap_or(installed_version);
    let status = if steps.is_empty() { "no_declared_updates" } else { "update_available" };
    let message = if steps.is_empty() {
        format!(
            "Nexus declares no successor file for the installed LMP {installed_version}. This does not prove that the installation is the latest release; check the Project Milan file page for a newer full package."
        )
    } else {
        format!(
            "{} author-declared Nexus file update step(s) are available after LMP {installed_version}. Download and inspect them in the listed order; this does not assert that they are binary deltas.",
            steps.len()
        )
    };

    Ok(serde_json::json!({
        "status": status,
        "installed_version": installed_version,
        "target_version": target_version,
        "steps": steps,
        "message": message
    }))
}

/// Consume one narrowly scoped Nexus request from an approved Mass Effect RPC.
/// The Nexus key stays inside Core; only the projected file metadata is returned
/// to the module process. The ordinary method call has already passed the
/// permission store's user-grant check before this function is reached.
async fn process_nexus_request_envelope(
    manifest: &ModuleManifest,
    permissions: &PermissionStore,
    method: &str,
    mut value: Value,
) -> Result<Value> {
    let requests_present = value
        .as_object()
        .is_some_and(|object| object.contains_key("nexus_requests"));
    if !requests_present {
        return Ok(value);
    }

    if manifest.id != "io.github.waddon1.mass-effect" {
        bail!("only the Mass Effect module may request the approved LMP Nexus metadata operation");
    }
    let declared = manifest.rpc_permissions.iter()
        .find(|permission| permission.method == method)
        .context("Nexus request was returned by an unregistered module method")?;
    validate_nexus_method_permissions(method, &declared.permissions)?;

    // Re-check the exact version's user grants at the privileged host boundary.
    permissions.authorize_method(manifest, method)?;

    let (request_id, game_domain, mod_id, installed_version) =
        parse_mass_effect_lmp_nexus_request(&value, method)?;
    let result = crate::nexus::mod_files(&game_domain, mod_id).await;

    let Some(object) = value.as_object_mut() else {
        bail!("module Nexus response envelope must be a JSON object");
    };
    object.remove("nexus_requests");
    match result {
        Ok(metadata) => {
            object.insert(
                "nexus_files".into(),
                metadata.get("files").cloned().unwrap_or_else(|| Value::Array(Vec::new())),
            );
            object.insert(
                "nexus_file_updates".into(),
                metadata.get("file_updates").cloned().unwrap_or_else(|| Value::Array(Vec::new())),
            );
            object.insert("nexus_status".into(), Value::String("loaded".into()));
            if let Some(installed_version) = installed_version.as_deref() {
                match plan_nexus_lmp_updates(
                    object.get("nexus_files").unwrap_or(&Value::Null),
                    object.get("nexus_file_updates").unwrap_or(&Value::Null),
                    installed_version,
                ) {
                    Ok(plan) => {
                        object.insert("nexus_update_chain_status".into(), Value::String("loaded".into()));
                        object.insert("status".into(), plan.get("status").cloned().unwrap_or(Value::String("loaded".into())));
                        object.insert("steps".into(), plan.get("steps").cloned().unwrap_or_else(|| Value::Array(Vec::new())));
                        object.insert("installed_version".into(), plan.get("installed_version").cloned().unwrap_or(Value::Null));
                        object.insert("target_version".into(), plan.get("target_version").cloned().unwrap_or(Value::Null));
                        object.insert("nexus_update_chain_message".into(), plan.get("message").cloned().unwrap_or(Value::Null));
                        object.insert("nexus_update_chain".into(), plan);
                    }
                    Err(error) => {
                        object.insert("nexus_update_chain_status".into(), Value::String("failed".into()));
                        object.insert("status".into(), Value::String("failed".into()));
                        object.insert("message".into(), Value::String(error.clone()));
                        object.insert("steps".into(), Value::Array(Vec::new()));
                        object.insert("nexus_update_chain_error".into(), Value::String(error));
                        object.insert("nexus_update_chain".into(), serde_json::json!({
                            "status": "failed",
                            "installed_version": installed_version,
                            "steps": []
                        }));
                    }
                }
            }
            object.insert("nexus_results".into(), serde_json::json!([{
                "id": request_id,
                "status": "success"
            }]));
        }
        Err(error) => {
            object.insert("nexus_status".into(), Value::String("failed".into()));
            object.insert("nexus_results".into(), serde_json::json!([{
                "id": request_id,
                "status": "error",
                "message": format!("{error:#}")
            }]));
        }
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
async fn dispatch_core_ui_action(
    data_root: &Path,
    contribution: &UiContribution,
    action: &UiAction,
    on_progress: &mut impl FnMut(Value),
) -> Result<Option<Value>> {
    if action.method != "mass_effect.nexus.file.download" {
        return Ok(None);
    }
    if contribution.module_id != "io.github.waddon1.mass-effect" {
        bail!("this Core download action is only available to the Mass Effect module");
    }

    let lifecycle = crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)
        .context("cannot load module activation state; refusing Nexus download")?;
    if !lifecycle.is_enabled(&contribution.module_id)? {
        bail!("module '{}' is disabled in Ferrum; enable it in the Modules screen before downloading files", contribution.module_id);
    }
    let module = find_installed_module(data_root, &contribution.module_id)?;
    ensure_supported_platform(&module.manifest)?;
    module.manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;

    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing Nexus download")?;
    // This method is declared in the Mass Effect manifest and must have
    // user-approved NetworkAccess, UseStoredCredentials and WriteModuleData.
    permissions.authorize_method(&module.manifest, &action.method)?;

    on_progress(serde_json::json!({"stage":"Checking Nexus file metadata and requesting a download link"}));
    let result = crate::nexus_download::download_module_file(
        data_root,
        &module.manifest.id,
        &action.params,
        &mut |received, total| {
            on_progress(serde_json::json!({
                "stage":"Downloading Nexus archive",
                "bytes_received":received,
                "bytes_total":total.unwrap_or(0)
            }));
        },
    ).await?;
    on_progress(serde_json::json!({"stage":"Publishing completed archive"}));
    Ok(Some(result))
}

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
    let mut no_progress = |_| {};
    if let Some(result) = dispatch_core_ui_action(data_root, contribution, action, &mut no_progress).await? {
        return Ok(result);
    }
    request_value(data_root, &contribution.module_id, &action.method, action.params.clone()).await
}

/// Dispatch a declared UI action while forwarding module progress notifications.
pub async fn dispatch_ui_action_with_progress<F>(
    data_root: &Path, contribution: &UiContribution, action: &UiAction, mut on_progress: F,
) -> Result<Value>
where F: FnMut(Value) {
    contribution.validate(&contribution.module_id)
        .map_err(|error| anyhow::anyhow!("invalid module UI contribution: {error}"))?;
    if !contains_action(
        &contribution.screens.iter().flat_map(|screen| screen.nodes.iter()).cloned().collect::<Vec<_>>(),
        action,
    ) { bail!("requested UI action was not declared by the module contribution"); }

    if let Some(result) = dispatch_core_ui_action(data_root, contribution, action, &mut on_progress).await? {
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
        crate::module_system::protocol::ResponseOutcome::Success(value) => {
            let value = process_installation_envelope(data_root, &contribution.module_id, value)?;
            process_nexus_request_envelope(&module.manifest, &permissions, &action.method, value).await
        }
        crate::module_system::protocol::ResponseOutcome::Error(error) =>
            bail!("module operation '{}' failed ({}): {}", action.method, error.code, error.message),
    }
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
mod nexus_envelope_tests {
    use super::*;

    fn sample_nexus_files() -> (Value, Value) {
        (
            serde_json::json!([
                {"file_id":14807,"name":"LMP package 143","version":"143","mod_version":"1.0.36","category_name":"MAIN","file_name":"lmp-1.0.36.7z","size_in_bytes":1000},
                {"file_id":14988,"name":"LMP patch package 144","version":"144","mod_version":"1.1","category_name":"PATCH","file_name":"lmp-1.1.zip","size_in_bytes":500},
                {"file_id":15020,"name":"LMP patch package 145","version":"145","mod_version":"1.1.1","category_name":"PATCH","file_name":"lmp-1.1.1.zip","size_in_bytes":600}
            ]),
            serde_json::json!([
                {"old_file_id":14807,"new_file_id":14988},
                {"old_file_id":14988,"new_file_id":15020}
            ])
        )
    }

    #[test]
    fn nexus_update_planner_follows_author_declared_file_edges() {
        let (files, updates) = sample_nexus_files();
        let plan = plan_nexus_lmp_updates(&files, &updates, "1.0.36").unwrap();
        assert_eq!(plan["status"], "update_available");
        assert_eq!(plan["target_version"], "1.1.1");
        assert_eq!(plan["steps"].as_array().unwrap().len(), 2);
        assert_eq!(plan["steps"][0]["file_id"], 14988);
        assert_eq!(plan["steps"][1]["file_id"], 15020);
        assert_eq!(plan["steps"][0]["category_name"], "PATCH");
        assert_eq!(plan["steps"][0]["archive_is_not_assumed_to_be_a_binary_delta"], true);
    }

    #[test]
    fn nexus_update_planner_fails_closed_on_missing_or_ambiguous_start_and_branch() {
        let (files, updates) = sample_nexus_files();
        assert!(plan_nexus_lmp_updates(&files, &updates, "0.9.0").is_err());

        let mut duplicate = files.clone();
        duplicate.as_array_mut().unwrap().push(serde_json::json!({
            "file_id": 15021, "version": "1.0.36", "category_name": "MAIN"
        }));
        assert!(plan_nexus_lmp_updates(&duplicate, &updates, "1.0.36").is_err());

        let branched = serde_json::json!([
            {"old_file_id":14807,"new_file_id":14988},
            {"old_file_id":14807,"new_file_id":15020}
        ]);
        assert!(plan_nexus_lmp_updates(&files, &branched, "1.0.36").is_err());

        let cycle = serde_json::json!([
            {"old_file_id":14807,"new_file_id":14988},
            {"old_file_id":14988,"new_file_id":14807}
        ]);
        assert!(plan_nexus_lmp_updates(&files, &cycle, "1.0.36").is_err());
    }

    #[test]
    fn nexus_update_planner_detects_up_to_date_installation() {
        let (files, updates) = sample_nexus_files();
        let plan = plan_nexus_lmp_updates(&files, &updates, "1.1.1").unwrap();
        assert_eq!(plan["status"], "no_declared_updates");
        assert_eq!(plan["steps"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn nexus_operation_requires_the_exact_lmp_method_and_both_permissions() {
        let permissions = [
            ModulePermission::NetworkAccess,
            ModulePermission::UseStoredCredentials,
        ];
        assert!(validate_nexus_method_permissions(
            "mass_effect.nexus.lmp_files", &permissions
        ).is_ok());
        assert!(validate_nexus_method_permissions(
            "mass_effect.update.chain.check", &permissions
        ).is_ok());
        assert!(validate_nexus_method_permissions(
            "mass_effect.nexus.lmp_files", &[ModulePermission::NetworkAccess]
        ).is_err());
        assert!(validate_nexus_method_permissions(
            "mass_effect.nexus.lmp_files", &[ModulePermission::UseStoredCredentials]
        ).is_err());
    }

    #[test]
    fn nexus_envelope_accepts_only_the_fixed_lmp_file_metadata_request() {
        let request = serde_json::json!({
            "nexus_requests": [{
                "id": "lmp-files",
                "operation": "mod_files",
                "game_domain": "masseffectlegendaryedition",
                "mod_id": 2009
            }]
        });
        let parsed = parse_mass_effect_lmp_nexus_request(
            &request, "mass_effect.nexus.lmp_files"
        ).unwrap();
        assert_eq!(parsed.0, "lmp-files");
        assert_eq!(parsed.1, MASS_EFFECT_LMP_DOMAIN);
        assert_eq!(parsed.2, MASS_EFFECT_LMP_MOD_ID);
        assert_eq!(parsed.3, None);
    }

    #[test]
    fn nexus_update_chain_request_requires_an_installed_version() {
        let request = serde_json::json!({
            "nexus_requests": [{
                "id": "lmp-update-chain",
                "operation": "mod_files",
                "game_domain": "masseffectlegendaryedition",
                "mod_id": 2009,
                "installed_version": "1.0.36"
            }]
        });
        let parsed = parse_mass_effect_lmp_nexus_request(
            &request, "mass_effect.update.chain.check"
        ).unwrap();
        assert_eq!(parsed.0, "lmp-update-chain");
        assert_eq!(parsed.3.as_deref(), Some("1.0.36"));

        assert!(parse_mass_effect_lmp_nexus_request(
            &request, "mass_effect.nexus.lmp_files"
        ).is_err());
    }

    #[test]
    fn nexus_envelope_rejects_arbitrary_mods_and_operations() {
        let wrong_mod = serde_json::json!({
            "nexus_requests": [{
                "id": "lmp-files",
                "operation": "mod_files",
                "game_domain": "masseffectlegendaryedition",
                "mod_id": 1
            }]
        });
        assert!(parse_mass_effect_lmp_nexus_request(&wrong_mod, "mass_effect.nexus.lmp_files").is_err());

        let wrong_operation = serde_json::json!({
            "nexus_requests": [{
                "id": "lmp-files",
                "operation": "download_link",
                "game_domain": "masseffectlegendaryedition",
                "mod_id": 2009
            }]
        });
        assert!(parse_mass_effect_lmp_nexus_request(&wrong_operation, "mass_effect.nexus.lmp_files").is_err());

        let arbitrary_domain = serde_json::json!({
            "nexus_requests": [{
                "id": "lmp-files",
                "operation": "mod_files",
                "game_domain": "skyrim",
                "mod_id": 2009
            }]
        });
        assert!(parse_mass_effect_lmp_nexus_request(&arbitrary_domain, "mass_effect.nexus.lmp_files").is_err());
    }

    #[test]
    fn nexus_envelope_rejects_extra_fields_and_multiple_requests() {
        let extra = serde_json::json!({
            "nexus_requests": [{
                "id": "lmp-files",
                "operation": "mod_files",
                "game_domain": "masseffectlegendaryedition",
                "mod_id": 2009,
                "api_key": "must-not-be-accepted"
            }]
        });
        assert!(parse_mass_effect_lmp_nexus_request(&extra, "mass_effect.nexus.lmp_files").is_err());

        let multiple = serde_json::json!({
            "nexus_requests": [
                {
                    "id": "lmp-files",
                    "operation": "mod_files",
                    "game_domain": "masseffectlegendaryedition",
                    "mod_id": 2009
                },
                {
                    "id": "another",
                    "operation": "mod_files",
                    "game_domain": "masseffectlegendaryedition",
                    "mod_id": 2009
                }
            ]
        });
        assert!(parse_mass_effect_lmp_nexus_request(&multiple, "mass_effect.nexus.lmp_files").is_err());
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
