//! Stable, game-specific RPC contract exposed by the first-party Minecraft module.
//!
//! These DTOs deliberately contain no Ferrum GUI, event-bus, or internal Rust domain
//! types. They are serialized over the versioned JSON-lines module protocol.

use serde::{Deserialize, Serialize};

/// Module RPC method identifiers. Names are stable protocol surface, not Rust symbols.
pub mod method {
    pub const GET_PREFERENCES: &str = "minecraft.settings.preferences.get";
    pub const UPDATE_PREFERENCES: &str = "minecraft.settings.preferences.update";
    pub const DESCRIBE: &str = "module.describe";
    pub const LIST_INSTANCES: &str = "minecraft.instances.list";
    pub const SEARCH_MODPACKS: &str = "minecraft.modpacks.search";
    pub const INSTALL_MODPACK: &str = "minecraft.modpacks.install";
    pub const CHECK_UPDATES: &str = "minecraft.instances.check_updates";
    pub const UPDATE_INSTANCE: &str = "minecraft.instances.update";
    pub const LAUNCH_INSTANCE: &str = "minecraft.instances.launch";
    pub const REMOVE_INSTANCE: &str = "minecraft.instances.remove";
    pub const RENAME_INSTANCE: &str = "minecraft.instances.rename";
    pub const CREATE_INSTANCE: &str = "minecraft.instances.create";
    pub const GET_INSTANCE_SETTINGS: &str = "minecraft.instances.settings.get";
    pub const UPDATE_INSTANCE_SETTINGS: &str = "minecraft.instances.settings.update";
    pub const DUPLICATE_INSTANCE: &str = "minecraft.instances.duplicate";
    pub const EXPORT_INSTANCE: &str = "minecraft.instances.export";
    pub const IMPORT_INSTANCE: &str = "minecraft.instances.import";
    pub const INSPECT_MRPACK: &str = "minecraft.modpacks.inspect";
    pub const STUDIO_UI_DESCRIBE: &str = "minecraft.studio.ui.describe";
    pub const STUDIO_PROJECT_OPEN: &str = "minecraft.studio.project.open";
    pub const STUDIO_EXPORT_PACKWIZ_ARCHIVE: &str = "minecraft.studio.export.packwiz_archive";
    pub const STUDIO_PROJECT_CREATE: &str = "minecraft.studio.project.create";
    pub const STUDIO_PROJECT_VALIDATE: &str = "minecraft.studio.project.validate";
    pub const STUDIO_PROJECT_REFRESH: &str = "minecraft.studio.project.refresh";
    pub const STUDIO_PROJECT_UPDATE_METADATA: &str = "minecraft.studio.project.update_metadata";
    pub const STUDIO_MODS_LIST: &str = "minecraft.studio.mods.list";
    pub const STUDIO_MODRINTH_SEARCH: &str = "minecraft.studio.modrinth.search";
    pub const STUDIO_MODRINTH_VERSIONS: &str = "minecraft.studio.modrinth.versions";
    pub const STUDIO_MODRINTH_CHECK_UPDATES: &str = "minecraft.studio.modrinth.check_updates";
    pub const STUDIO_MODRINTH_APPLY_UPDATE: &str = "minecraft.studio.modrinth.apply_update";
    pub const STUDIO_MODRINTH_SET_PIN: &str = "minecraft.studio.modrinth.set_pin";
    pub const STUDIO_MODRINTH_ADD: &str = "minecraft.studio.modrinth.add";
    pub const STUDIO_CURSEFORGE_SEARCH: &str = "minecraft.studio.curseforge.search";
    pub const STUDIO_CURSEFORGE_VERSIONS: &str = "minecraft.studio.curseforge.versions";
    pub const STUDIO_CURSEFORGE_ADD: &str = "minecraft.studio.curseforge.add";
    pub const STUDIO_CURSEFORGE_CHECK_UPDATES: &str = "minecraft.studio.curseforge.check_updates";
    pub const STUDIO_CURSEFORGE_APPLY_UPDATE: &str = "minecraft.studio.curseforge.apply_update";
    pub const STUDIO_CURSEFORGE_SET_PIN: &str = "minecraft.studio.curseforge.set_pin";
    pub const STUDIO_DIRECT_URL_APPLY_UPDATE: &str = "minecraft.studio.direct_url.apply_update";
    pub const ACCOUNT_STATUS: &str = "minecraft.accounts.status";
}

/// User-wide Minecraft launch preferences owned by the Minecraft module.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MinecraftPreferences {
    pub memory_gb: u32,
    pub offline: bool,
    pub offline_name: String,
    pub sandbox: bool,
    #[serde(default)]
    pub migration_complete: bool,
}

/// Public description returned by `module.describe`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ModuleDescription {
    pub id: String,
    pub name: String,
    pub version: String,
    pub game_ids: Vec<String>,
    pub capabilities: Vec<String>,
}


/// Request the Minecraft module's declarative Modpack Studio navigation and screens.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioUiDescribeRequest {}

/// Export a Packwiz project as a self-contained ZIP archive to a user-selected path.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioExportPackwizArchiveRequest { pub project_path: String, pub destination_path: String }
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioExportPackwizArchiveResponse { pub destination_path: String, pub exported_file_count: usize, pub message: String }

/// Game-neutral summary of a Minecraft instance. Paths and credentials are excluded.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstanceSummary {
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    /// Resolved version profile identifier under the shared versions directory.
    pub version_id: String,
    pub loader: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ListInstancesResponse {
    pub instances: Vec<InstanceSummary>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SearchModpacksRequest {
    pub query: String,
    /// Host-enforced upper bound should be 100.
    pub limit: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ModpackSearchResult {
    pub source: String,
    pub id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub downloads: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstallModpackRequest {
    pub source: String,
    pub pack_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LaunchInstanceRequest {
    pub instance_id: String,
    #[serde(default)]
    pub offline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_mb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java_path: Option<String>,
    #[serde(default)]
    pub sandbox: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstanceIdRequest {
    pub instance_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CreateInstanceRequest {
    pub name: String,
    pub minecraft_version: String,
    pub version_id: String,
    pub loader: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader_version: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DuplicateInstanceRequest {
    pub instance_id: String,
    pub new_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExportInstanceRequest {
    pub instance_id: String,
    pub archive_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExportInstanceResponse {
    pub instance_id: String,
    pub archive_path: String,
    pub archive_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImportInstanceRequest {
    pub archive_path: String,
    pub new_name: String,
}

/// Request the local Packwiz mod inventory.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModsListRequest {
    pub project_path: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModsListResponse {
    pub mods: Vec<StudioModEntry>,
}
/// One local file tracked by a Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModEntry {
    pub file: String,
    pub hash: String,
    pub metafile: bool,
    pub alias: Option<String>,
    pub bytes: u64,
    pub exists: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub detail: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub download_url: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}


/// List compatible Modrinth versions for a project in the selected Packwiz Studio project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthVersionsRequest {
    pub project_path: String,
    pub project_id: String,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthVersion {
    pub id: String,
    pub version_number: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub date_published: Option<String>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthVersionsResponse {
    pub versions: Vec<StudioModrinthVersion>,
}

/// Search CurseForge Minecraft mods using the host's stored API credential.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeSearchRequest {
    pub project_path: String,
    pub query: String,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    /// Transient credential supplied by the host; never persisted by the module.
    pub api_key: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeProject {
    pub project_id: u64,
    pub name: String,
    pub summary: String,
    pub downloads: u64,
    pub logo_url: Option<String>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeSearchResponse {
    pub projects: Vec<StudioCurseForgeProject>,
}
/// List Minecraft/loader-compatible CurseForge files for a selected project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeVersionsRequest {
    pub project_path: String,
    pub project_id: u64,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    pub api_key: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeVersion {
    pub file_id: u64,
    pub display_name: String,
    pub file_name: String,
    pub release_type: u32,
    pub date_published: Option<String>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeVersionsResponse {
    pub versions: Vec<StudioCurseForgeVersion>,
}
/// Add a specific CurseForge project/file selection to a Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeAddRequest {
    pub project_path: String,
    pub project_id: u64,
    pub file_id: u64,
    pub api_key: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeAddResponse {
    pub message: String,
    pub project_id: u64,
    pub file_id: u64,
}

/// Pin or unpin one CurseForge-managed mod in a Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeSetPinRequest {
    pub project_path: String,
    pub metafile_path: String,
    pub pinned: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeSetPinResponse {
    pub metafile_path: String,
    pub pinned: bool,
    pub message: String,
}
/// Replace the URL in one explicitly selected direct-source Packwiz metafile.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioDirectUrlApplyUpdateRequest {
    pub project_path: String,
    pub metafile_path: String,
    pub expected_current_url: String,
    pub replacement_url: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioDirectUrlApplyUpdateResponse {
    pub metafile_path: String,
    pub previous_url: String,
    pub replacement_url: String,
    pub message: String,
}
/// Check CurseForge-managed Packwiz metafiles for newer compatible files.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeCheckUpdatesRequest {
    pub project_path: String,
    pub api_key: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeUpdateProposal {
    pub metafile_path: String,
    pub project_id: u64,
    pub project_name: String,
    pub current_file_id: u64,
    pub current_file_name: String,
    pub available_file_id: u64,
    pub available_display_name: String,
    pub available_file_name: String,
    pub release_type: u32,
    pub date_published: Option<String>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeCheckUpdatesResponse {
    pub updates: Vec<StudioCurseForgeUpdateProposal>,
}
/// Apply one explicitly approved CurseForge file update.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeApplyUpdateRequest {
    pub project_path: String,
    pub metafile_path: String,
    pub project_id: u64,
    pub file_id: u64,
    pub api_key: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioCurseForgeApplyUpdateResponse {
    pub message: String,
    pub previous_file_id: u64,
    pub updated_file_id: u64,
}
/// Preview available Modrinth updates without changing project files.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthCheckUpdatesRequest {
    pub project_path: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthUpdateProposal {
    pub metafile_path: String,
    pub project_id: String,
    pub project_title: String,
    pub current_version_id: String,
    pub current_version_number: Option<String>,
    pub available_version_id: String,
    pub available_version_number: String,
    pub version_type: String,
    pub date_published: Option<String>,
    pub filename: String,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthCheckUpdatesResponse {
    pub updates: Vec<StudioModrinthUpdateProposal>,
}
/// Pin or unpin one Modrinth mod in this Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthSetPinRequest {
    pub project_path: String,
    pub metafile_path: String,
    pub pinned: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthSetPinResponse {
    pub metafile_path: String,
    pub pinned: bool,
    pub message: String,
}
/// Apply one explicitly selected update proposal.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthApplyUpdateRequest {
    pub project_path: String,
    pub metafile_path: String,
    pub project_id: String,
    pub version_id: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthApplyUpdateResponse {
    pub message: String,
    pub previous_version_id: String,
    pub updated_version_id: String,
}

/// Add a Modrinth project and its required dependencies to a Packwiz Studio project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthAddRequest {
    pub project_path: String,
    pub project_id: String,
    /// Optional exact Modrinth version selected by the user. When absent, the module selects
    /// the latest compatible release; when present, compatibility is validated before writing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthAddResponse {
    pub message: String,
}

/// Search Modrinth mods compatible with the selected Packwiz project's Minecraft version and loader.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthSearchRequest {
    pub project_path: String,
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
}
fn default_search_limit() -> u32 { 20 }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthSearchResult {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioModrinthSearchResponse {
    pub results: Vec<StudioModrinthSearchResult>,
}

/// Result of opening a Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioProjectOpenResponse {
    pub name: String,
    pub pack_format: String,
    pub minecraft_version: String,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub mod_count: usize,
}

/// User-selected Packwiz project directory. The host must authorize this path.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioProjectPathRequest {
    pub project_path: String,
}

/// Parameters for creating a new Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CreateStudioProjectRequest {
    pub project_path: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub author: Option<String>,
}

/// Complete editable metadata for a Packwiz Studio project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct UpdateStudioProjectMetadataRequest {
    pub project_path: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
}

/// Stable, UI-neutral summary of a Packwiz project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioProjectSummary {
    pub name: String,
    pub pack_format: String,
    pub minecraft_version: String,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub mod_count: usize,
}

/// Result of validating a Packwiz project and its index.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioProjectValidation {
    pub valid: bool,
    pub indexed_file_count: usize,
    pub message: Option<String>,
}

/// Result of refreshing a Packwiz project index.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StudioProjectRefresh {
    pub updated_file_count: usize,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InspectMrpackRequest {
    pub archive_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MrpackPreview {
    pub name: String,
    pub version_id: String,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub distributable_files: usize,
    pub override_files: usize,
    pub expanded_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImportInstanceResponse {
    pub instance_id: String,
    pub archive_path: String,
    pub uncompressed_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DuplicateInstanceResponse {
    pub source_instance_id: String,
    pub instance_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RenameInstanceRequest {
    pub instance_id: String,
    pub new_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CreatedInstance {
    pub name: String,
    pub minecraft_version: String,
    pub version_id: String,
    pub loader: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader_version: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CreateInstanceResponse {
    pub instance: CreatedInstance,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RenameInstanceResponse {
    pub old_name: String,
    pub new_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RemoveInstanceResponse {
    pub removed: String,
}

/// Persistent launch configuration for one instance. Does not contain secrets.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstanceLaunchSettings {
    #[serde(default)]
    pub java_path: String,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub min_memory_mb: Option<u32>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub game_args: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GetInstanceSettingsRequest {
    pub instance_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct UpdateInstanceSettingsRequest {
    pub instance_id: String,
    pub settings: InstanceLaunchSettings,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstanceSettingsResponse {
    pub instance_id: String,
    pub settings: InstanceLaunchSettings,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AccountStatus {
    pub signed_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_names_are_namespaced_and_stable() {
        assert_eq!(method::DESCRIBE, "module.describe");
        assert_eq!(method::LIST_INSTANCES, "minecraft.instances.list");
        assert_eq!(method::LAUNCH_INSTANCE, "minecraft.instances.launch");
    }

    #[test]
    fn studio_modrinth_pin_contract_round_trips() {
        assert_eq!(method::STUDIO_MODRINTH_SET_PIN, "minecraft.studio.modrinth.set_pin");
        let request = StudioModrinthSetPinRequest {
            project_path: "/packs/example".into(),
            metafile_path: "mods/example.pw.toml".into(),
            pinned: true,
        };
        assert_eq!(serde_json::from_str::<StudioModrinthSetPinRequest>(&serde_json::to_string(&request).unwrap()).unwrap(), request);
        let response = StudioModrinthSetPinResponse {
            metafile_path: request.metafile_path.clone(),
            pinned: true,
            message: "Pinned".into(),
        };
        assert_eq!(serde_json::from_str::<StudioModrinthSetPinResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
    }

    #[test]
    fn studio_curseforge_contracts_round_trip() {
        assert_eq!(method::STUDIO_CURSEFORGE_SEARCH, "minecraft.studio.curseforge.search");
        assert_eq!(method::STUDIO_CURSEFORGE_VERSIONS, "minecraft.studio.curseforge.versions");
        assert_eq!(method::STUDIO_CURSEFORGE_ADD, "minecraft.studio.curseforge.add");
        let search = StudioCurseForgeSearchRequest {
            project_path: "/packs/example".into(), query: "sodium".into(), limit: 20, api_key: String::new(),
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeSearchRequest>(&serde_json::to_string(&search).unwrap()).unwrap(), search);
        let versions = StudioCurseForgeVersionsRequest {
            project_path: "/packs/example".into(), project_id: 12345, limit: 30, api_key: String::new(),
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeVersionsRequest>(&serde_json::to_string(&versions).unwrap()).unwrap(), versions);
        let add = StudioCurseForgeAddRequest {
            project_path: "/packs/example".into(), project_id: 12345, file_id: 67890, api_key: String::new(),
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeAddRequest>(&serde_json::to_string(&add).unwrap()).unwrap(), add);
    }

    #[test]
    fn studio_direct_url_update_contract_round_trips() {
        assert_eq!(method::STUDIO_DIRECT_URL_APPLY_UPDATE, "minecraft.studio.direct_url.apply_update");
        let request = StudioDirectUrlApplyUpdateRequest {
            project_path: "/packs/example".into(),
            metafile_path: "mods/direct.pw.toml".into(),
            expected_current_url: "https://downloads.example.com/old.jar".into(),
            replacement_url: "https://downloads.example.com/new.jar".into(),
        };
        assert_eq!(serde_json::from_str::<StudioDirectUrlApplyUpdateRequest>(&serde_json::to_string(&request).unwrap()).unwrap(), request);
        let response = StudioDirectUrlApplyUpdateResponse {
            metafile_path: request.metafile_path.clone(),
            previous_url: request.expected_current_url.clone(),
            replacement_url: request.replacement_url.clone(),
            message: "Updated".into(),
        };
        assert_eq!(serde_json::from_str::<StudioDirectUrlApplyUpdateResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
    }

    #[test]
    fn studio_curseforge_pin_contract_round_trips() {
        assert_eq!(method::STUDIO_CURSEFORGE_SET_PIN, "minecraft.studio.curseforge.set_pin");
        let request = StudioCurseForgeSetPinRequest {
            project_path: "/packs/example".into(),
            metafile_path: "mods/example.pw.toml".into(),
            pinned: true,
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeSetPinRequest>(&serde_json::to_string(&request).unwrap()).unwrap(), request);
        let response = StudioCurseForgeSetPinResponse {
            metafile_path: request.metafile_path.clone(), pinned: true, message: "Pinned".into(),
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeSetPinResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
    }

    #[test]
    fn studio_curseforge_update_contracts_round_trip() {
        assert_eq!(method::STUDIO_CURSEFORGE_CHECK_UPDATES, "minecraft.studio.curseforge.check_updates");
        assert_eq!(method::STUDIO_CURSEFORGE_APPLY_UPDATE, "minecraft.studio.curseforge.apply_update");
        let check = StudioCurseForgeCheckUpdatesRequest {
            project_path: "/packs/example".into(), api_key: String::new(),
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeCheckUpdatesRequest>(&serde_json::to_string(&check).unwrap()).unwrap(), check);
        let proposal = StudioCurseForgeUpdateProposal {
            metafile_path: "mods/example.pw.toml".into(),
            project_id: 12345, project_name: "Example".into(),
            current_file_id: 67890, current_file_name: "example-old.jar".into(),
            available_file_id: 67891, available_display_name: "Example 1.1".into(),
            available_file_name: "example-new.jar".into(), release_type: 1,
            date_published: Some("2026-12-20T00:00:00Z".into()),
        };
        let response = StudioCurseForgeCheckUpdatesResponse { updates: vec![proposal] };
        assert_eq!(serde_json::from_str::<StudioCurseForgeCheckUpdatesResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
        let apply = StudioCurseForgeApplyUpdateRequest {
            project_path: "/packs/example".into(), metafile_path: "mods/example.pw.toml".into(),
            project_id: 12345, file_id: 67891, api_key: String::new(),
        };
        assert_eq!(serde_json::from_str::<StudioCurseForgeApplyUpdateRequest>(&serde_json::to_string(&apply).unwrap()).unwrap(), apply);
    }

    #[test]
    fn studio_modrinth_update_review_contract_round_trips() {
        assert_eq!(method::STUDIO_MODRINTH_CHECK_UPDATES, "minecraft.studio.modrinth.check_updates");
        assert_eq!(method::STUDIO_MODRINTH_APPLY_UPDATE, "minecraft.studio.modrinth.apply_update");
        let check = StudioModrinthCheckUpdatesRequest { project_path: "/packs/example".into() };
        assert_eq!(serde_json::from_str::<StudioModrinthCheckUpdatesRequest>(&serde_json::to_string(&check).unwrap()).unwrap(), check);
        let proposal = StudioModrinthUpdateProposal {
            metafile_path: "mods/example.pw.toml".into(),
            project_id: "A1b2C3d4".into(),
            project_title: "Example Mod".into(),
            current_version_id: "OldVersion1".into(),
            current_version_number: Some("1.0.0".into()),
            available_version_id: "NewVersion2".into(),
            available_version_number: "1.1.0".into(),
            version_type: "release".into(),
            date_published: Some("2026-12-20T00:00:00Z".into()),
            filename: "example-1.1.0.jar".into(),
        };
        let response = StudioModrinthCheckUpdatesResponse { updates: vec![proposal] };
        assert_eq!(serde_json::from_str::<StudioModrinthCheckUpdatesResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
        let apply = StudioModrinthApplyUpdateRequest {
            project_path: "/packs/example".into(),
            metafile_path: "mods/example.pw.toml".into(),
            project_id: "A1b2C3d4".into(),
            version_id: "NewVersion2".into(),
        };
        assert_eq!(serde_json::from_str::<StudioModrinthApplyUpdateRequest>(&serde_json::to_string(&apply).unwrap()).unwrap(), apply);
    }

    #[test]
    fn studio_modrinth_versions_contract_round_trips() {
        assert_eq!(method::STUDIO_MODRINTH_VERSIONS, "minecraft.studio.modrinth.versions");
        let request = StudioModrinthVersionsRequest {
            project_path: "/packs/example".into(),
            project_id: "A1b2C3d4".into(),
            limit: 10,
        };
        let encoded = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<StudioModrinthVersionsRequest>(&encoded).unwrap(), request);
        let response = StudioModrinthVersionsResponse {
            versions: vec![StudioModrinthVersion {
                id: "V1a2B3c4".into(),
                version_number: "1.2.0".into(),
                version_type: "release".into(),
                game_versions: vec!["1.21.4".into()],
                loaders: vec!["fabric".into()],
                date_published: Some("2026-12-20T00:00:00Z".into()),
            }],
        };
        assert_eq!(serde_json::from_str::<StudioModrinthVersionsResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
    }

    #[test]
    fn studio_modrinth_add_supports_optional_pinned_version_and_legacy_requests() {
        let legacy = serde_json::json!({
            "project_path": "/packs/example",
            "project_id": "A1b2C3d4"
        });
        let legacy_request: StudioModrinthAddRequest = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy_request.version_id, None);

        let pinned = StudioModrinthAddRequest {
            project_path: "/packs/example".into(),
            project_id: "A1b2C3d4".into(),
            version_id: Some("V1a2B3c4".into()),
        };
        let encoded = serde_json::to_value(&pinned).unwrap();
        assert_eq!(serde_json::from_value::<StudioModrinthAddRequest>(encoded).unwrap(), pinned);
    }

    #[test]
    fn studio_modrinth_search_contract_round_trips() {
        assert_eq!(method::STUDIO_MODRINTH_SEARCH, "minecraft.studio.modrinth.search");
        assert_eq!(method::STUDIO_PROJECT_UPDATE_METADATA, "minecraft.studio.project.update_metadata");
        let request = StudioModrinthSearchRequest {
            project_path: "/packs/example".into(),
            query: "sodium".into(),
            limit: 25,
        };
        let encoded = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<StudioModrinthSearchRequest>(&encoded).unwrap(), request);
        let response = StudioModrinthSearchResponse {
            results: vec![StudioModrinthSearchResult {
                project_id: "A1b2C3d4".into(),
                slug: "sodium".into(),
                title: "Sodium".into(),
                description: "Rendering optimisation mod".into(),
                downloads: 100,
                icon_url: None,
            }],
        };
        assert_eq!(serde_json::from_str::<StudioModrinthSearchResponse>(&serde_json::to_string(&response).unwrap()).unwrap(), response);
    }

    #[test]
    fn instance_summary_round_trips_without_private_paths() {
        let summary = InstanceSummary {
            id: "survival".into(),
            name: "Survival".into(),
            minecraft_version: "1.21.4".into(),
            version_id: "fabric-loader-1.21.4".into(),
            loader: "fabric".into(),
            loader_version: Some("0.16.9".into()),
            pack_name: None,
            pack_version: None,
            project: None,
            source_version: None,
            icon_url: None,
        };
        let encoded = serde_json::to_string(&summary).unwrap();
        assert!(!encoded.contains("path"));
        assert_eq!(
            serde_json::from_str::<InstanceSummary>(&encoded).unwrap(),
            summary
        );
    }

    #[test]
    fn launch_request_omits_unspecified_overrides() {
        let request = LaunchInstanceRequest {
            instance_id: "survival".into(),
            offline: true,
            username: None,
            memory_mb: None,
            java_path: None,
            sandbox: false,
        };
        let encoded = serde_json::to_string(&request).unwrap();
        assert!(!encoded.contains("username"));
        assert!(!encoded.contains("java_path"));
        assert_eq!(
            serde_json::from_str::<LaunchInstanceRequest>(&encoded).unwrap(),
            request
        );
    }

    #[test]
    fn install_request_preserves_explicit_version_and_name() {
        let request = InstallModpackRequest {
            source: "modrinth".into(),
            pack_id: "example-pack".into(),
            version_id: Some("version-123".into()),
            instance_name: Some("My Pack".into()),
        };
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["version_id"], "version-123");
        assert_eq!(value["instance_name"], "My Pack");
    }
}
