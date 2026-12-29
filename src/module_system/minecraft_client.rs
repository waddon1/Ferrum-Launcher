//! Host-side client for the installed first-party Minecraft module.
//!
//! Calls fall back to the legacy implementation when the module is absent or
//! the required permission has not been approved. No operation grants authority.

use crate::module_system::{
    manifest::{Architecture, ModuleManifest, ModulePermission, OperatingSystem},
    minecraft::{
        CreateInstanceRequest, CreateInstanceResponse, DuplicateInstanceRequest,
        DuplicateInstanceResponse, ExportInstanceRequest, ExportInstanceResponse,
        ImportInstanceRequest, ImportInstanceResponse, InspectMrpackRequest, MrpackPreview, GetInstanceSettingsRequest,
        StudioProjectPathRequest, CreateStudioProjectRequest, StudioProjectOpenResponse, StudioProjectValidation, StudioProjectRefresh, StudioModsListRequest, StudioModsListResponse,
        StudioModrinthSearchRequest, StudioModrinthSearchResponse, StudioModrinthAddRequest, StudioModrinthAddResponse,
        StudioModrinthVersionsRequest, StudioModrinthVersionsResponse,
        StudioModrinthCheckUpdatesRequest, StudioModrinthCheckUpdatesResponse,
        StudioModrinthApplyUpdateRequest, StudioModrinthApplyUpdateResponse,
        StudioModrinthSetPinRequest, StudioModrinthSetPinResponse,
        StudioCurseForgeSearchRequest, StudioCurseForgeSearchResponse,
        StudioCurseForgeVersionsRequest, StudioCurseForgeVersionsResponse,
        StudioCurseForgeAddRequest, StudioCurseForgeAddResponse,
        StudioCurseForgeCheckUpdatesRequest, StudioCurseForgeCheckUpdatesResponse,
        StudioCurseForgeApplyUpdateRequest, StudioCurseForgeApplyUpdateResponse,
        StudioCurseForgeSetPinRequest, StudioCurseForgeSetPinResponse,
        StudioDirectUrlApplyUpdateRequest, StudioDirectUrlApplyUpdateResponse,
        StudioExportPackwizArchiveRequest, StudioExportPackwizArchiveResponse,
        UpdateStudioProjectMetadataRequest,
        InstanceIdRequest, InstanceLaunchSettings, InstanceSettingsResponse,
        ListInstancesResponse, LaunchInstanceRequest, RemoveInstanceResponse, RenameInstanceRequest,
        RenameInstanceResponse, UpdateInstanceSettingsRequest, method,
    },
    permissions::PermissionStore,
    registry::{InstalledModule, discover_installed_modules},
};
use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::Path;

pub const MINECRAFT_MODULE_ID: &str = "io.github.waddon1.minecraft";

async fn request_module<T: DeserializeOwned>(
    data_root: &Path,
    method_name: &str,
    params: Value,
    required_permissions: &[ModulePermission],
) -> Result<Option<T>> {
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
    if required_permissions.iter().any(|permission| !module.manifest.permissions.iter().any(|declaration| declaration.permission == *permission)) {
        bail!(
            "Minecraft module does not declare the permission required for {method_name}"
        );
    }

    let permissions = PermissionStore::load(data_root)
        .context("cannot load module permission approvals; refusing module access")?;
    if permissions
        .missing_permissions(&module.manifest)?
        .iter().any(|permission| required_permissions.contains(permission))
    {
        return Ok(None);
    }

    crate::module_system::module_client::request::<T>(data_root, MINECRAFT_MODULE_ID, method_name, params)
        .await
        .map(Some)
}

/// Read instance summaries through the module after explicit read approval.
pub async fn list_instances(data_root: &Path) -> Result<Option<ListInstancesResponse>> {
    request_module(
        data_root,
        method::LIST_INSTANCES,
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData],
    )
    .await
}

/// List instances from the native Minecraft engine (not the legacy Theseus runtime).
pub async fn list_native_instances(data_root: &Path) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.instances.native.list",
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData],
    ).await
}

/// Launch an instance through the native Minecraft engine.
pub async fn launch_native_instance(data_root: &Path, instance_name: &str) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.instances.native.launch",
        serde_json::json!({ "instance_name": instance_name }),
        &[
            ModulePermission::ReadModuleData,
            ModulePermission::NetworkAccess,
            ModulePermission::UseStoredCredentials,
        ],
    ).await
}

/// Create instance metadata through the module after explicit write approval.
///
/// The current module creates a metadata scaffold; it does not yet download
/// Minecraft or loader files.
pub async fn create_instance(
    data_root: &Path,
    request: CreateInstanceRequest,
) -> Result<Option<CreateInstanceResponse>> {
    request_module(
        data_root,
        method::CREATE_INSTANCE,
        serde_json::to_value(request)?,
        &[ModulePermission::WriteModuleData],
    )
    .await
}


/// Retrieve the Minecraft module's declarative Studio UI contribution.
pub async fn describe_studio_ui(data_root: &Path) -> Result<Option<crate::module_system::protocol::UiContribution>> {
    request_module(
        data_root,
        method::STUDIO_UI_DESCRIBE,
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData],
    ).await
}

/// Open an existing Packwiz project through the Minecraft module.
pub async fn open_studio_project(data_root: &Path, request: StudioProjectPathRequest) -> Result<Option<StudioProjectOpenResponse>> {
    request_module(data_root, method::STUDIO_PROJECT_OPEN, serde_json::to_value(request)?, &[ModulePermission::ReadModuleData]).await
}

/// Create a Packwiz project through the Minecraft module.
pub async fn create_studio_project(data_root: &Path, request: CreateStudioProjectRequest) -> Result<Option<StudioProjectOpenResponse>> {
    request_module(data_root, method::STUDIO_PROJECT_CREATE, serde_json::to_value(request)?, &[ModulePermission::WriteModuleData]).await
}

/// Update Packwiz project metadata through the Minecraft module.
pub async fn update_studio_project_metadata(
    data_root: &Path,
    request: UpdateStudioProjectMetadataRequest,
) -> Result<Option<StudioProjectOpenResponse>> {
    request_module(
        data_root,
        method::STUDIO_PROJECT_UPDATE_METADATA,
        serde_json::to_value(request)?,
        &[ModulePermission::WriteModuleData],
    )
    .await
}

/// Validate a Packwiz project and its indexed file hashes.
pub async fn validate_studio_project(data_root: &Path, request: StudioProjectPathRequest) -> Result<Option<StudioProjectValidation>> {
    request_module(data_root, method::STUDIO_PROJECT_VALIDATE, serde_json::to_value(request)?, &[ModulePermission::ReadModuleData]).await
}

/// Refresh a Packwiz project's index from its local files.
pub async fn refresh_studio_project(data_root: &Path, request: StudioProjectPathRequest) -> Result<Option<StudioProjectRefresh>> {
    request_module(data_root, method::STUDIO_PROJECT_REFRESH, serde_json::to_value(request)?, &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData]).await
}

/// List files tracked by an existing Packwiz Studio project.
pub async fn list_studio_mods(data_root: &Path, request: StudioModsListRequest) -> Result<Option<StudioModsListResponse>> {
    request_module(data_root, method::STUDIO_MODS_LIST, serde_json::to_value(request)?, &[ModulePermission::ReadModuleData]).await
}


/// Add a Modrinth mod and required dependencies to the selected Packwiz Studio project.
pub async fn add_studio_modrinth(
    data_root: &Path,
    request: StudioModrinthAddRequest,
) -> Result<Option<StudioModrinthAddResponse>> {
    request_module(
        data_root,
        method::STUDIO_MODRINTH_ADD,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Search Modrinth mods using the Minecraft version and loader in the selected Studio project.
pub async fn search_studio_modrinth(
    data_root: &Path,
    request: StudioModrinthSearchRequest,
) -> Result<Option<StudioModrinthSearchResponse>> {
    request_module(
        data_root,
        method::STUDIO_MODRINTH_SEARCH,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// List compatible Modrinth versions for a project in the selected Studio project.
pub async fn list_studio_modrinth_versions(
    data_root: &Path,
    request: StudioModrinthVersionsRequest,
) -> Result<Option<StudioModrinthVersionsResponse>> {
    request_module(
        data_root,
        method::STUDIO_MODRINTH_VERSIONS,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Discover compatible Modrinth updates without modifying the project.
pub async fn check_studio_modrinth_updates(
    data_root: &Path,
    request: StudioModrinthCheckUpdatesRequest,
) -> Result<Option<StudioModrinthCheckUpdatesResponse>> {
    request_module(
        data_root,
        method::STUDIO_MODRINTH_CHECK_UPDATES,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Apply one explicitly selected Modrinth update.
pub async fn apply_studio_modrinth_update(
    data_root: &Path,
    request: StudioModrinthApplyUpdateRequest,
) -> Result<Option<StudioModrinthApplyUpdateResponse>> {
    request_module(
        data_root,
        method::STUDIO_MODRINTH_APPLY_UPDATE,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Pin or unpin a Modrinth-managed mod in a Packwiz Studio project.
pub async fn set_studio_modrinth_pin(
    data_root: &Path,
    request: StudioModrinthSetPinRequest,
) -> Result<Option<StudioModrinthSetPinResponse>> {
    request_module(
        data_root,
        method::STUDIO_MODRINTH_SET_PIN,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    )
    .await
}

fn curseforge_request_for_module<T: serde::Serialize>(request: T) -> Result<serde_json::Value> {
    // The Minecraft module reads its own API key from the OS credential store.
    // The legacy api_key request field remains for protocol compatibility only.
    Ok(serde_json::to_value(request)?)
}

/// Search CurseForge with the API key supplied from the Core credential store.
pub async fn search_studio_curseforge(
    data_root: &Path,
    mut request: StudioCurseForgeSearchRequest,
) -> Result<Option<StudioCurseForgeSearchResponse>> {
    request.api_key.clear();
    request_module(
        data_root,
        method::STUDIO_CURSEFORGE_SEARCH,
        curseforge_request_for_module(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials],
    ).await
}

/// List compatible CurseForge versions using the host-stored API key.
pub async fn list_studio_curseforge_versions(
    data_root: &Path,
    mut request: StudioCurseForgeVersionsRequest,
) -> Result<Option<StudioCurseForgeVersionsResponse>> {
    request.api_key.clear();
    request_module(
        data_root,
        method::STUDIO_CURSEFORGE_VERSIONS,
        curseforge_request_for_module(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials],
    ).await
}

/// Add the exact CurseForge file selected by the user.
pub async fn add_studio_curseforge_file(
    data_root: &Path,
    mut request: StudioCurseForgeAddRequest,
) -> Result<Option<StudioCurseForgeAddResponse>> {
    request.api_key.clear();
    request_module(
        data_root,
        method::STUDIO_CURSEFORGE_ADD,
        curseforge_request_for_module(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials],
    ).await
}

/// Discover available CurseForge updates without modifying the project.
pub async fn check_studio_curseforge_updates(
    data_root: &Path,
    mut request: StudioCurseForgeCheckUpdatesRequest,
) -> Result<Option<StudioCurseForgeCheckUpdatesResponse>> {
    request.api_key.clear();
    request_module(
        data_root,
        method::STUDIO_CURSEFORGE_CHECK_UPDATES,
        curseforge_request_for_module(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials],
    ).await
}

/// Apply one explicitly selected CurseForge update.
pub async fn apply_studio_curseforge_update(
    data_root: &Path,
    mut request: StudioCurseForgeApplyUpdateRequest,
) -> Result<Option<StudioCurseForgeApplyUpdateResponse>> {
    request.api_key.clear();
    request_module(
        data_root,
        method::STUDIO_CURSEFORGE_APPLY_UPDATE,
        curseforge_request_for_module(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials],
    ).await
}

/// Pin or unpin a CurseForge-managed mod without network access.
pub async fn set_studio_curseforge_pin(
    data_root: &Path,
    request: StudioCurseForgeSetPinRequest,
) -> Result<Option<StudioCurseForgeSetPinResponse>> {
    request_module(
        data_root,
        method::STUDIO_CURSEFORGE_SET_PIN,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    ).await
}

/// Apply a user-selected direct Packwiz URL replacement after read/write approval.
pub async fn apply_studio_direct_url_update(
    data_root: &Path,
    request: StudioDirectUrlApplyUpdateRequest,
) -> Result<Option<StudioDirectUrlApplyUpdateResponse>> {
    request_module(
        data_root,
        method::STUDIO_DIRECT_URL_APPLY_UPDATE,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    ).await
}

/// Export a Packwiz Studio project to a user-selected ZIP destination.
pub async fn export_studio_packwiz_archive(data_root: &Path, request: StudioExportPackwizArchiveRequest) -> Result<Option<StudioExportPackwizArchiveResponse>> {
    request_module(data_root, method::STUDIO_EXPORT_PACKWIZ_ARCHIVE, serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData]).await
}

/// Inspect a user-selected Modrinth .mrpack archive before installation.
pub async fn inspect_mrpack(
    data_root: &Path,
    request: InspectMrpackRequest,
) -> Result<Option<MrpackPreview>> {
    request_module(
        data_root,
        method::INSPECT_MRPACK,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData],
    )
    .await
}

/// Export an instance to a user-selected tar.gz archive.
pub async fn export_instance(
    data_root: &Path,
    request: ExportInstanceRequest,
) -> Result<Option<ExportInstanceResponse>> {
    request_module(
        data_root,
        method::EXPORT_INSTANCE,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    ).await
}

/// Import a tar.gz archive as a new instance after explicit read/write approval.
pub async fn import_instance(
    data_root: &Path,
    request: ImportInstanceRequest,
) -> Result<Option<ImportInstanceResponse>> {
    request_module(
        data_root,
        method::IMPORT_INSTANCE,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    ).await
}

/// Duplicate a complete instance tree through the module after explicit write approval.
pub async fn duplicate_instance(
    data_root: &Path,
    request: DuplicateInstanceRequest,
) -> Result<Option<DuplicateInstanceResponse>> {
    request_module(
        data_root,
        method::DUPLICATE_INSTANCE,
        serde_json::to_value(request)?,
        &[ModulePermission::WriteModuleData],
    )
    .await
}

/// Rename an instance through the module after explicit write approval.
pub async fn rename_instance(
    data_root: &Path,
    request: RenameInstanceRequest,
) -> Result<Option<RenameInstanceResponse>> {
    request_module(
        data_root,
        method::RENAME_INSTANCE,
        serde_json::to_value(request)?,
        &[ModulePermission::WriteModuleData],
    )
    .await
}

/// Remove an instance through the module after explicit write approval.
pub async fn remove_instance(
    data_root: &Path,
    request: InstanceIdRequest,
) -> Result<Option<RemoveInstanceResponse>> {
    request_module(
        data_root,
        method::REMOVE_INSTANCE,
        serde_json::to_value(request)?,
        &[ModulePermission::WriteModuleData],
    )
    .await
}

/// Read persistent launch settings after explicit read approval.
pub async fn get_instance_settings(
    data_root: &Path,
    request: GetInstanceSettingsRequest,
) -> Result<Option<InstanceSettingsResponse>> {
    request_module(
        data_root,
        method::GET_INSTANCE_SETTINGS,
        serde_json::to_value(request)?,
        &[ModulePermission::ReadModuleData],
    )
    .await
}

/// Update persistent launch settings after explicit write approval.
pub async fn update_instance_settings(
    data_root: &Path,
    request: UpdateInstanceSettingsRequest,
) -> Result<Option<InstanceSettingsResponse>> {
    request_module(
        data_root,
        method::UPDATE_INSTANCE_SETTINGS,
        serde_json::to_value(request)?,
        &[ModulePermission::WriteModuleData],
    )
    .await
}

/// Obtain a one-use launch token from the Minecraft module's own Microsoft account store.
pub async fn launch_session(data_root: &Path) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.account.launch_session",
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData, ModulePermission::UseStoredCredentials, ModulePermission::NetworkAccess],
    ).await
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

/// Install a Modrinth modpack through the Theseus runtime and wait for its durable job to finish.
/// Returns None when the first-party module is unavailable or its required permissions are not approved.
pub async fn install_theseus_modrinth(
    data_root: &Path,
    location: Value,
) -> Result<Option<Value>> {
    let permissions = [
        ModulePermission::ReadModuleData,
        ModulePermission::WriteModuleData,
        ModulePermission::NetworkAccess,
    ];
    let Some(mut job) = request_module::<Value>(
        data_root,
        "minecraft.theseus.modpacks.install",
        serde_json::json!({ "location": location }),
        &permissions,
    )
    .await? else {
        return Ok(None);
    };

    let job_id = job
        .get("job_id")
        .and_then(Value::as_str)
        .context("Theseus install did not return a job ID")?
        .to_owned();

    for _ in 0..1800 {
        let Some(snapshot) = request_module::<Value>(
            data_root,
            "minecraft.theseus.jobs.get",
            serde_json::json!({ "job_id": job_id }),
            &[ModulePermission::ReadModuleData],
        )
        .await? else {
            bail!("Minecraft module became unavailable while the modpack was installing");
        };
        job = snapshot;
        let phase = job.get("phase").and_then(Value::as_str).unwrap_or("Preparing");
        let label = format!("Installing modpack · {}", phase.replace('_', " "));
        let progress = job.get("progress");
        let done = progress.and_then(|value| value.get("current")).and_then(Value::as_u64)
            .unwrap_or(0).min(usize::MAX as u64) as usize;
        let total = progress.and_then(|value| value.get("total")).and_then(Value::as_u64)
            .unwrap_or(0).min(usize::MAX as u64) as usize;
        crate::events::emit(crate::events::Event::Progress { label, done, total });
        match job.get("status").and_then(Value::as_str).unwrap_or("unknown") {
            "succeeded" => return Ok(Some(job)),
            "failed" | "interrupted" | "canceled" => {
                let detail = job
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| job.get("error").map(Value::to_string)
                        .unwrap_or_else(|| "no error details were provided".into()));
                bail!("Theseus modpack installation failed: {detail}");
            }
            _ => tokio::time::sleep(std::time::Duration::from_secs(1)).await,
        }
    }
    bail!("Theseus modpack installation did not finish within 30 minutes (job {job_id})")
}

/// Read installed instance metadata from Theseus.
pub async fn list_theseus_instances(data_root: &Path) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.instances.list",
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData],
    )
    .await
}

/// Read the linked Modrinth modpack metadata for one Theseus instance.
pub async fn get_theseus_modpack_info(
    data_root: &Path,
    instance_id: &str,
) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.instances.modpack.info",
        serde_json::json!({ "instance_id": instance_id }),
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Launch a Theseus-managed Minecraft instance.
pub async fn launch_theseus_instance(
    data_root: &Path,
    instance_id: &str,
) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.instances.launch",
        serde_json::json!({ "instance_id": instance_id }),
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess, ModulePermission::UseStoredCredentials],
    )
    .await
}

/// List running Theseus-managed game processes.
pub async fn list_theseus_processes(data_root: &Path) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.processes.list",
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData],
    )
    .await
}
#[derive(Clone, Debug)]
pub struct TheseusModpackInstance {
    pub id: String,
    pub name: String,
    pub pack_name: String,
    pub pack_version: String,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub icon_url: Option<String>,
    pub update_version: Option<String>,
    pub update_check_failed: bool,
}

/// Return only Theseus instances linked to a modpack. Ordinary vanilla profiles are excluded.
fn theseus_instance_rows(response: &Value) -> Result<&[Value]> {
    if let Some(rows) = response.as_array() {
        return Ok(rows);
    }
    // The official Minecraft module returns a structured inventory envelope;
    // older module/runtime versions returned the raw Theseus metadata array.
    response.get("instances")
        .or_else(|| response.get("modpacks"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .context("Minecraft module instance response did not contain an instances array")
}

/// Return only Theseus instances linked to a modpack. Ordinary vanilla profiles are excluded.
pub async fn list_theseus_modpacks(
    data_root: &Path,
) -> Result<Option<Vec<TheseusModpackInstance>>> {
    let Some(response) = list_theseus_instances(data_root).await? else {
        return Ok(None);
    };
    let rows = theseus_instance_rows(&response)?;
    let mut packs = Vec::new();
    let empty = Value::Null;
    for row in rows {
        // The module's current protocol flattens instance metadata into each
        // item. Retain compatibility with the earlier nested Theseus shape.
        let instance = row.get("instance").unwrap_or(row);
        let id = instance.get("id").and_then(Value::as_str)
            .or_else(|| row.get("id").and_then(Value::as_str))
            .context("Theseus instance has no ID")?;
        let link = row.get("link").unwrap_or(&empty);
        let imported = link.get("imported_modpack").filter(|value| !value.is_null());
        let modrinth_link = link.get("modrinth_modpack").is_some_and(|value| !value.is_null());
        let server_link = link.get("server_project_modpack").is_some_and(|value| !value.is_null());
        let imported_has_version = imported.is_some_and(|value| {
            value.get("project_id").and_then(Value::as_str).is_some()
                && value.get("version_id").and_then(Value::as_str).is_some()
        });
        if !modrinth_link && !server_link && imported.is_none() {
            continue;
        }

        let (info, update_check_failed) = if modrinth_link || server_link || imported_has_version {
            match get_theseus_modpack_info(data_root, id).await {
                Ok(Some(value)) if !value.is_null() => (Some(value), false),
                Ok(_) => (None, true),
                Err(_) => (None, true),
            }
        } else {
            (None, false)
        };
        let content_set = row.get("applied_content_set").unwrap_or(&empty);
        let version = info.as_ref().and_then(|value| value.get("version")).filter(|value| !value.is_null());
        let update = info.as_ref().and_then(|value| value.get("update_version")).filter(|value| !value.is_null());
        let imported_name = imported.and_then(|value| value.get("name")).and_then(Value::as_str);
        let imported_version = imported.and_then(|value| value.get("version_number")).and_then(Value::as_str);
        let instance_name = instance.get("name").or_else(|| row.get("name")).and_then(Value::as_str)
            .unwrap_or("Unnamed modpack");
        let pack_name = info.as_ref().and_then(|value| value.pointer("/project/title")).and_then(Value::as_str)
            .or(imported_name)
            .or_else(|| row.get("pack_name").and_then(Value::as_str))
            .unwrap_or(instance_name);
        packs.push(TheseusModpackInstance {
            id: id.to_owned(),
            name: instance_name.to_owned(),
            pack_name: pack_name.to_owned(),
            pack_version: version.and_then(|value| value.get("version_number")).and_then(Value::as_str)
                .or(imported_version)
                .or_else(|| row.get("pack_version").and_then(Value::as_str))
                .unwrap_or("Imported").to_owned(),
            minecraft_version: content_set.get("game_version").and_then(Value::as_str)
                .or_else(|| row.get("minecraft_version").and_then(Value::as_str))
                .unwrap_or("Unknown").to_owned(),
            loader: content_set.get("loader").and_then(Value::as_str)
                .or_else(|| row.get("loader").and_then(Value::as_str))
                .unwrap_or("vanilla").to_owned(),
            loader_version: content_set.get("loader_version").and_then(Value::as_str)
                .or_else(|| row.get("loader_version").and_then(Value::as_str)).map(str::to_owned),
            icon_url: info.as_ref().and_then(|value| value.pointer("/project/icon_url")).and_then(Value::as_str)
                .or_else(|| row.get("icon_url").and_then(Value::as_str)).map(str::to_owned),
            update_check_failed,
            update_version: if info.as_ref().and_then(|value| value.get("has_update")).and_then(Value::as_bool).unwrap_or(false) {
                update.and_then(|value| value.get("version_number")).and_then(Value::as_str).map(str::to_owned)
            } else {
                None
            },
        });
    }
    packs.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    Ok(Some(packs))
}
/// Start Microsoft authentication inside the isolated Theseus account store.
pub async fn begin_theseus_login(data_root: &Path) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.account.begin_login",
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Complete Microsoft authentication and store the account in Theseus.
pub async fn finish_theseus_login(
    data_root: &Path,
    code: &str,
    flow: Value,
) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.account.finish_login",
        serde_json::json!({ "code": code, "flow": flow }),
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
    )
    .await
}

/// Return the non-secret account identities stored by Theseus.
pub async fn list_theseus_accounts(data_root: &Path) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.account.users",
        serde_json::json!({}),
        &[ModulePermission::ReadModuleData],
    )
    .await
}
#[derive(Clone, Debug)]
pub struct TheseusModEntry {
    pub id: String,
    /// Modrinth project ID when the indexed entry has linked project metadata.
    pub project_id: Option<String>,
    pub file_name: String,
    pub file_path: String,
    pub enabled: bool,
    pub locked: bool,
    pub title: String,
    pub version: Option<String>,
    pub icon_url: Option<String>,
    pub has_update: bool,
}

/// Read the mod entries from Theseus' indexed content inventory.
pub async fn list_theseus_mods(
    data_root: &Path,
    instance_id: &str,
) -> Result<Option<Vec<TheseusModEntry>>> {
    let Some(snapshot) = request_module::<Value>(
        data_root,
        "minecraft.theseus.instances.content.list",
        serde_json::json!({ "instance_id": instance_id }),
        &[ModulePermission::ReadModuleData],
    ).await? else {
        return Ok(None);
    };
    let items = snapshot.get("items").and_then(Value::as_array)
        .context("Theseus content inventory did not contain an items array")?;
    let mods = items.iter().filter(|item| {
        item.get("project_type").and_then(Value::as_str) == Some("mod")
            && item.get("file_path").and_then(Value::as_str).is_some_and(|path| !path.is_empty())
    }).map(|item| {
        let project = item.get("project");
        TheseusModEntry {
            id: item.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
            project_id: project.and_then(|value| value.get("id")).and_then(Value::as_str).map(str::to_owned),
            file_name: item.get("file_name").and_then(Value::as_str).unwrap_or("Unknown file").to_owned(),
            file_path: item.get("file_path").and_then(Value::as_str).unwrap_or_default().to_owned(),
            enabled: item.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            locked: item.get("locked").and_then(Value::as_bool).unwrap_or(false),
            title: project.and_then(|value| value.get("title")).and_then(Value::as_str)
                .unwrap_or_else(|| item.get("file_name").and_then(Value::as_str).unwrap_or("Unknown mod")).to_owned(),
            version: item.pointer("/version/version_number").and_then(Value::as_str).map(str::to_owned)
                .or_else(|| item.pointer("/embedded_metadata/version").and_then(Value::as_str).map(str::to_owned)),
            icon_url: project.and_then(|value| value.get("icon_url")).and_then(Value::as_str).map(str::to_owned),
            has_update: item.get("has_update").and_then(Value::as_bool).unwrap_or(false),
        }
    }).collect();
    Ok(Some(mods))
}

/// Enable or disable a managed mod without touching files outside Theseus.
pub async fn set_theseus_mod_enabled(
    data_root: &Path,
    instance_id: &str,
    project_path: &str,
    enabled: bool,
) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.instances.content.toggle",
        serde_json::json!({ "instance_id": instance_id, "project_path": project_path, "enabled": enabled }),
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    ).await
}

/// Remove a managed mod through Theseus' content manager.
pub async fn remove_theseus_mod(
    data_root: &Path,
    instance_id: &str,
    project_path: &str,
) -> Result<Option<Value>> {
    request_module(
        data_root,
        "minecraft.theseus.instances.content.remove",
        serde_json::json!({ "instance_id": instance_id, "project_path": project_path }),
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData],
    ).await
}

/// Resolve a selected Modrinth mod and its dependencies without changing the instance.
pub async fn preview_theseus_mod_install(
    data_root: &Path,
    instance_id: &str,
    install_request: Value,
) -> Result<Option<Value>> {
    if install_request.get("content_type").and_then(Value::as_str) != Some("mod") {
        bail!("only Modrinth mods can be previewed for installation");
    }
    request_module(
        data_root,
        "minecraft.theseus.instances.content.preview_install",
        serde_json::json!({ "instance_id": instance_id, "install_request": install_request }),
        &[ModulePermission::ReadModuleData, ModulePermission::NetworkAccess],
    ).await
}

/// Install a selected Modrinth mod and its required dependencies into a Theseus instance.
/// Calling this method is the explicit apply step; callers must show the selected version and
/// dependency resolution to the user before invoking it.
pub async fn install_theseus_mod(
    data_root: &Path,
    instance_id: &str,
    install_request: Value,
) -> Result<Option<Value>> {
    if install_request.get("content_type").and_then(Value::as_str) != Some("mod") {
        bail!("only Modrinth mods can be installed through this operation");
    }
    request_module(
        data_root,
        "minecraft.theseus.instances.content.install",
        serde_json::json!({ "instance_id": instance_id, "install_request": install_request }),
        &[ModulePermission::ReadModuleData, ModulePermission::WriteModuleData, ModulePermission::NetworkAccess],
    ).await
}


/// Per-instance management call. `method` is the suffix after `minecraft.theseus.instances.`.
pub async fn manage_theseus_instance(data_root: &Path, method: &str, params: Value) -> Result<Value> {
    use ModulePermission::{ReadModuleData as Read, WriteModuleData as Write};
    let permissions: &[ModulePermission] = match method {
        "settings.get" | "path" => &[Read],
        "stop" => &[Read],
        _ => &[Read, Write],
    };
    request_module(data_root, &format!("minecraft.theseus.instances.{method}"), params, permissions)
        .await?
        .context("Install or update the Minecraft module and approve its permissions")
}

/// Wait for a background Theseus job, such as duplicating an instance.
pub async fn wait_for_theseus_job(data_root: &Path, job: &Value) -> Result<()> {
    let job_id = job.get("job_id").and_then(Value::as_str).context("Theseus did not return a job ID")?;
    for _ in 0..1800 {
        let snapshot: Value = request_module(data_root, "minecraft.theseus.jobs.get",
            serde_json::json!({ "job_id": job_id }), &[ModulePermission::ReadModuleData])
            .await?.context("Minecraft module became unavailable")?;
        match snapshot.get("status").and_then(Value::as_str) {
            Some("succeeded") => return Ok(()),
            Some("failed" | "interrupted" | "canceled") => bail!("Theseus job failed: {}", snapshot["error"]),
            _ => tokio::time::sleep(std::time::Duration::from_secs(1)).await,
        }
    }
    bail!("Theseus job did not finish within 30 minutes")
}
