#![forbid(unsafe_code)]

// Shared Ferrum Core API for native frontends. Keep game and module operations
// in the existing Core services; frontends should consume this facade rather
// than reimplementing module lifecycle, permissions, or installation logic.

mod args;
mod auth;
mod backup;
mod events;
mod gui;
mod instance;
pub mod installation_registry;
mod java;
mod launch;
mod loaders;
mod modrinth;
mod mods;
mod mojang;
mod nexus;
mod nexus_download;
mod packwiz;
pub mod module_system;
mod sandbox;
mod secrets;
pub mod settings;
mod storage;
mod updater;
mod util;

use anyhow::Result;
use std::path::PathBuf;

/// Return Ferrum's application data root, honoring existing overrides.
pub fn data_root() -> PathBuf {
    util::root()
}

/// A stable, renderer-neutral snapshot of one validated installed module.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstalledModuleSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
}

/// Discover installed modules through the same validated registry used by Core.
pub fn installed_modules() -> Result<Vec<InstalledModuleSummary>> {
    let report = module_system::manager::installed_modules(&data_root())?;
    Ok(report.modules.into_iter().map(|module| InstalledModuleSummary {
        id: module.manifest.id,
        name: module.manifest.name,
        version: module.manifest.version,
        description: module.manifest.description,
    }).collect())
}

/// Return the validated inventory together with paths that failed discovery.
pub fn installed_module_discovery() -> Result<module_system::registry::DiscoveryReport> {
    module_system::manager::installed_modules(&data_root())
}

/// Fetch the validated official catalogue from the official game-module feeds.
pub async fn official_module_catalogue() -> Result<module_system::catalogue::RepositoryCatalogue> {
    module_system::catalogue::fetch_official_catalogue().await
}

/// Load the same persisted application settings used by the production frontend.
pub fn load_settings() -> settings::Settings {
    settings::Settings::load()
}

/// Persist application settings and return any filesystem or serialization error.
pub fn save_settings(settings: &settings::Settings) -> Result<()> {
    settings.save_checked()
}

/// Query installed Minecraft instances through the permission-checked module client.
pub async fn minecraft_instances() -> Result<Option<module_system::minecraft::ListInstancesResponse>> {
    module_system::minecraft_client::list_instances(&data_root()).await
}

/// Ask the installed Mass Effect module for its declarative UI contribution.
/// The host still validates the module manifest and authorizes the RPC method.
pub async fn mass_effect_ui_screens() -> Result<Vec<String>> {
    let value = module_system::module_client::request_value(
        &data_root(),
        "io.github.waddon1.mass-effect",
        "module.ui.describe",
        serde_json::json!({}),
    ).await?;
    Ok(value.get("screens")
        .and_then(serde_json::Value::as_array)
        .map(|screens| screens.iter()
            .filter_map(|screen| screen.get("title").and_then(serde_json::Value::as_str))
            .map(str::to_owned)
            .collect())
        .unwrap_or_default())
}
