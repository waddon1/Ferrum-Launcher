#![forbid(unsafe_code)]

// Shared Ferrum Core API for native frontends. Keep game and module operations
// in the existing Core services; frontends should consume this facade rather
// than reimplementing module lifecycle, permissions, or installation logic.

mod args;
mod auth;
mod backup;
mod events;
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

fn compare_module_versions(left: &str, right: &str) -> std::cmp::Ordering {
    fn parts(version: &str) -> Vec<u64> {
        version.split(['-', '+']).next().unwrap_or(version)
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    }

    let left_parts = parts(left);
    let right_parts = parts(right);
    for index in 0..left_parts.len().max(right_parts.len()) {
        let ordering = left_parts.get(index).copied().unwrap_or(0)
            .cmp(&right_parts.get(index).copied().unwrap_or(0));
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
    }

    match (left.split_once('-'), right.split_once('-')) {
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some((_, left_pre)), Some((_, right_pre))) => left_pre.cmp(right_pre),
        (None, None) => std::cmp::Ordering::Equal,
    }
}

#[cfg(test)]
mod version_order_tests {
    use super::compare_module_versions;
    use std::cmp::Ordering;

    #[test]
    fn module_versions_use_numeric_semver_ordering() {
        assert_eq!(compare_module_versions("0.1.10", "0.1.9"), Ordering::Greater);
        assert_eq!(compare_module_versions("1.0.0", "1.0.0-beta.2"), Ordering::Greater);
        assert_eq!(compare_module_versions("1.0.0-beta.2", "1.0.0-beta.1"), Ordering::Greater);
        assert_eq!(compare_module_versions("1.0.0+build.2", "1.0.0+build.1"), Ordering::Equal);
    }
}

/// One completed module or game operation persisted for Aurora's Downloads workspace.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, Eq, PartialEq)]
pub struct DownloadTaskRecord {
    pub title: String,
    /// One of "installed", "updated", "failed" or "cancelled".
    pub outcome: String,
    pub detail: String,
    pub completed_at_unix: u64,
}

/// Read the newest-first persistent module task history (up to 100 records).
pub fn download_task_history() -> Result<Vec<DownloadTaskRecord>> {
    let path = data_root().join("downloads").join("tasks.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| anyhow::anyhow!("reading download task history {}: {error}", path.display()))?;
    let mut records: Vec<DownloadTaskRecord> = serde_json::from_slice(&bytes)
        .map_err(|error| anyhow::anyhow!("parsing download task history {}: {error}", path.display()))?;
    records.truncate(100);
    Ok(records)
}

/// Persist one completed, failed or cancelled module task and return the updated history.
pub fn record_download_task(title: &str, outcome: &str, detail: &str) -> Result<Vec<DownloadTaskRecord>> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    if !matches!(outcome, "installed" | "updated" | "failed" | "cancelled") {
        anyhow::bail!("unsupported download task outcome");
    }
    static WRITE_ID: AtomicU64 = AtomicU64::new(1);
    let root = data_root().join("downloads");
    std::fs::create_dir_all(&root)
        .map_err(|error| anyhow::anyhow!("creating download history directory: {error}"))?;
    let mut records = download_task_history()?;
    let completed_at_unix = SystemTime::now().duration_since(UNIX_EPOCH)
        .unwrap_or_default().as_secs();
    records.insert(0, DownloadTaskRecord {
        title: title.chars().take(180).collect(),
        outcome: outcome.to_owned(),
        detail: detail.chars().take(600).collect(),
        completed_at_unix,
    });
    records.truncate(100);

    let destination = root.join("tasks.json");
    let temporary = root.join(format!(
        ".tasks-{}-{}.tmp",
        std::process::id(),
        WRITE_ID.fetch_add(1, Ordering::Relaxed),
    ));
    let bytes = serde_json::to_vec_pretty(&records)?;
    let write_result = (|| -> Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, &destination)?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    write_result?;
    Ok(records)
}

/// A stable, renderer-neutral snapshot of one validated installed module.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstalledModuleSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub active: bool,
}

/// Discover validated installed module versions, marking the selected version for each ID.
/// An explicit host selection wins; otherwise the newest installed semantic version is active.
pub fn installed_modules() -> Result<Vec<InstalledModuleSummary>> {
    use std::collections::BTreeMap;

    let root = data_root();
    let report = module_system::manager::installed_modules(&root)?;
    let mut lifecycle = module_system::lifecycle::ModuleLifecycleStore::load(&root)?;

    let mut active_versions = BTreeMap::<String, String>::new();
    for module in &report.modules {
        let id = module.manifest.id.clone();
        let version = module.manifest.version.clone();
        let should_replace = active_versions.get(&id)
            .is_none_or(|current| compare_module_versions(&version, current).is_gt());
        if should_replace {
            active_versions.insert(id, version);
        }
    }

    // Repair stale pins left by manually removed or corrupted module versions.
    let module_ids: Vec<String> = active_versions.keys().cloned().collect();
    for module_id in module_ids {
        if let Some(pinned) = lifecycle.active_version(&module_id)?.map(str::to_owned) {
            if report.modules.iter().any(|module|
                module.manifest.id == module_id && module.manifest.version == pinned
            ) {
                active_versions.insert(module_id, pinned);
            } else {
                lifecycle.clear_active_version(&module_id)?;
            }
        }
    }

    report.modules.into_iter().map(|module| {
        let id = module.manifest.id;
        let version = module.manifest.version;
        let enabled = lifecycle.is_enabled(&id)?;
        let active = active_versions.get(&id).is_some_and(|selected| selected == &version);
        Ok(InstalledModuleSummary {
            id,
            name: module.manifest.name,
            version,
            description: module.manifest.description,
            enabled,
            active,
        })
    }).collect()
}

/// Enable or disable one installed module without deleting its files or user data.
pub fn set_installed_module_enabled(module_id: &str, enabled: bool) -> Result<()> {
    module_system::manager::set_module_enabled(&data_root(), module_id, enabled)
}

/// Select the exact installed module version that Core should load.
pub fn set_installed_module_active_version(module_id: &str, version: &str) -> Result<()> {
    module_system::manager::set_active_module_version(&data_root(), module_id, version)
}

/// Remove one exact module version after revoking its version-scoped permissions.
/// If the removed version was explicitly selected, clear that pin so Core can
/// select another remaining installed version.
pub fn remove_installed_module_version(module_id: &str, version: &str) -> Result<()> {
    let root = data_root();
    let mut permissions = module_system::permissions::PermissionStore::load(&root)?;
    permissions.revoke_module_version(module_id, version, &root)?;
    let mut lifecycle = module_system::lifecycle::ModuleLifecycleStore::load(&root)?;
    if lifecycle.active_version(module_id)? == Some(version) {
        lifecycle.clear_active_version(module_id)?;
    }
    module_system::manager::remove_module_version(&root, module_id, version)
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

/// Query installed Minecraft instances through the native, permission-checked module RPC.
pub async fn minecraft_instances() -> Result<Option<serde_json::Value>> {
    module_system::minecraft_client::list_native_instances(&data_root()).await
}

/// Launch a native Minecraft instance through its permission-checked module RPC.
pub async fn launch_minecraft_instance(instance_name: &str) -> Result<Option<serde_json::Value>> {
    module_system::minecraft_client::launch_native_instance(&data_root(), instance_name).await
}

/// A release and its exact validated manifest, prepared before any package download.
#[derive(Clone, Debug)]
pub struct ModuleInstallReview {
    pub release_metadata_url: String,
    pub release: module_system::release::ModuleRelease,
    pub manifest: module_system::manifest::ModuleManifest,
    pub previous_version: Option<String>,
    pub permissions: Vec<ModulePermissionReviewItem>,
}

/// One manifest-declared capability shown in the install/update consent dialog.
#[derive(Clone, Debug)]
pub struct ModulePermissionReviewItem {
    pub permission: module_system::manifest::ModulePermission,
    pub reason: String,
    pub newly_requested: bool,
}

/// Fetch release metadata and its manifest, validating identity, platform and Core
/// compatibility before the UI asks the user to approve anything.
pub async fn prepare_module_install_review(release_metadata_url: &str) -> Result<ModuleInstallReview> {
    use anyhow::{Context, bail};
    use module_system::manifest::ModulePermission;
    use std::collections::BTreeSet;

    let release = module_system::release::fetch_release_fresh(release_metadata_url).await?;
    let manifest_bytes = util::get_bytes_capped_fresh(&release.manifest_url, 1024 * 1024)
        .await.context("downloading module manifest for permission review")?;
    let manifest: module_system::manifest::ModuleManifest = serde_json::from_slice(&manifest_bytes)
        .context("module manifest is invalid JSON")?;
    manifest.validate().map_err(anyhow::Error::msg)?;
    manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;
    if manifest.id != release.module_id || manifest.version != release.version {
        bail!("release metadata and manifest identity/version do not match");
    }
    let (os, architecture) = module_system::release::current_platform();
    if release.asset_for(os, architecture).is_none()
        || !manifest.targets.iter().any(|target| target.os == os && target.architecture == architecture)
    {
        bail!("module release does not support this platform");
    }

    let installed = module_system::manager::installed_modules(&data_root())?;
    let previous = installed.modules.iter()
        .filter(|module| module.manifest.id == manifest.id)
        .max_by(|a, b| compare_module_versions(&a.manifest.version, &b.manifest.version));
    let previous_version = previous.map(|module| module.manifest.version.clone());
    let previously_declared: BTreeSet<ModulePermission> = previous
        .map(|module| module.manifest.permissions.iter().map(|item| item.permission).collect())
        .unwrap_or_default();
    let permissions = manifest.permissions.iter().map(|item| ModulePermissionReviewItem {
        permission: item.permission,
        reason: item.reason.clone(),
        newly_requested: !previously_declared.contains(&item.permission),
    }).collect();

    Ok(ModuleInstallReview {
        release_metadata_url: release_metadata_url.to_owned(),
        release,
        manifest,
        previous_version,
        permissions,
    })
}

/// Install only the exact release whose complete manifest was shown to the user.
/// A false acceptance value has no side effects.
pub async fn install_reviewed_module(review: &ModuleInstallReview, accepted: bool) -> Result<PathBuf> {
    install_reviewed_module_inner(review, accepted, None, None).await
}

/// Install an explicitly accepted reviewed release and report archive download progress.
pub async fn install_reviewed_module_with_progress(
    review: &ModuleInstallReview,
    accepted: bool,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<PathBuf> {
    install_reviewed_module_inner(review, accepted, Some(progress), None).await
}

/// Install an explicitly accepted release with progress and per-task cancellation.
pub async fn install_reviewed_module_with_progress_and_cancel(
    review: &ModuleInstallReview,
    accepted: bool,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf> {
    install_reviewed_module_inner(review, accepted, Some(progress), Some(cancelled)).await
}

async fn install_reviewed_module_inner(
    review: &ModuleInstallReview,
    accepted: bool,
    progress: Option<&(dyn Fn(u64, u64) + Send + Sync)>,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
) -> Result<PathBuf> {
    use anyhow::{Context, bail};
    use module_system::manifest::ModuleManifest;
    use module_system::permissions::PermissionStore;

    if !accepted {
        bail!("module installation was declined");
    }
    if cancelled.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
        bail!("module installation cancelled");
    }
    let current_release = module_system::release::fetch_release_fresh(&review.release_metadata_url).await?;
    if current_release != review.release {
        bail!("module release metadata changed after permission review; review it again");
    }
    let manifest_bytes = util::get_bytes_capped_fresh(&review.release.manifest_url, 1024 * 1024)
        .await.context("revalidating module manifest after permission review")?;
    let current_manifest: ModuleManifest = serde_json::from_slice(&manifest_bytes)
        .context("module manifest is invalid JSON")?;
    current_manifest.validate().map_err(anyhow::Error::msg)?;
    if current_manifest != review.manifest {
        bail!("module manifest changed after permission review; review it again");
    }

    if cancelled.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
        bail!("module installation cancelled");
    }
    let root = data_root();
    let destination = match (progress, cancelled) {
        (Some(progress), Some(cancelled)) => module_system::installer::install_module_reviewed_with_progress_and_cancel(
            &review.release, &review.manifest, &root, progress, cancelled,
        ).await?,
        (Some(progress), None) => module_system::installer::install_module_reviewed_with_progress(
            &review.release, &review.manifest, &root, progress,
        ).await?,
        _ => module_system::installer::install_module_reviewed(&review.release, &review.manifest, &root).await?,
    };
    let grant_result = (|| -> Result<()> {
        let mut store = PermissionStore::load(&root)?;
        let approved: Vec<_> = review.manifest.permissions.iter().map(|item| item.permission).collect();
        store.set_permissions(&review.manifest, &approved, &root)?;
        Ok(())
    })();
    if let Err(error) = grant_result {
        let _ = module_system::manager::remove_module_version(&root, &review.manifest.id, &review.manifest.version);
        return Err(error).context("saving reviewed module permissions; staged installation was rolled back");
    }
    Ok(destination)
}

/// Retrieve a validated declarative UI contribution from any enabled installed module.
pub async fn module_ui_contribution(
    module_id: &str,
) -> Result<Option<module_system::protocol::UiContribution>> {
    let (registry, _report) =
        module_system::module_client::discover_ui_contributions(&data_root()).await?;
    Ok(registry.get(module_id).cloned())
}

/// Safe account details for account-management screens. Never exposes access or refresh tokens.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MicrosoftAccountStatus {
    pub username: String,
    pub uuid: String,
    pub token_expires_at_unix: u64,
}

/// Read the locally stored Microsoft/Minecraft account without triggering a network refresh.
pub fn microsoft_account_status() -> Result<Option<MicrosoftAccountStatus>> {
    Ok(auth::load()?.map(|account| MicrosoftAccountStatus {
        username: account.username,
        uuid: account.uuid,
        token_expires_at_unix: account.mc_expires_at,
    }))
}

/// Start Microsoft device-code sign-in and report the code for native UI display.
pub async fn microsoft_sign_in_with_device_code<F>(on_device_code: F) -> Result<MicrosoftAccountStatus>
where
    F: FnMut(String, String) + Send,
{
    let account = auth::login_with_device_code(on_device_code).await?;
    Ok(MicrosoftAccountStatus {
        username: account.username,
        uuid: account.uuid,
        token_expires_at_unix: account.mc_expires_at,
    })
}

/// Return a refreshed Minecraft session, updating encrypted local token storage when needed.
pub async fn microsoft_refresh_session() -> Result<MicrosoftAccountStatus> {
    let account = auth::session().await?;
    Ok(MicrosoftAccountStatus {
        username: account.username,
        uuid: account.uuid,
        token_expires_at_unix: account.mc_expires_at,
    })
}

/// Remove the locally stored Microsoft account and encrypted token file.
pub fn microsoft_sign_out() -> Result<bool> {
    auth::logout()
}

/// Retrieve the native Minecraft UI contribution for compatibility with existing frontends.
pub async fn minecraft_ui_contribution() -> Result<Option<module_system::protocol::UiContribution>> {
    module_ui_contribution(module_system::minecraft_client::MINECRAFT_MODULE_ID).await
}

/// Dispatch an action declared by any validated module UI contribution.
pub async fn dispatch_module_ui_action(
    contribution: &module_system::protocol::UiContribution,
    action: &module_system::protocol::UiAction,
) -> Result<serde_json::Value> {
    module_system::module_client::dispatch_ui_action(&data_root(), contribution, action).await
}

/// Dispatch a declared module UI action and forward operation-stage progress.
pub async fn dispatch_module_ui_action_with_progress<F>(
    contribution: &module_system::protocol::UiContribution,
    action: &module_system::protocol::UiAction,
    on_progress: F,
) -> Result<serde_json::Value>
where
    F: FnMut(serde_json::Value),
{
    module_system::module_client::dispatch_ui_action_with_progress(
        &data_root(),
        contribution,
        action,
        on_progress,
    ).await
}

/// Compatibility wrapper for existing Minecraft callers.
pub async fn dispatch_minecraft_ui_action(
    contribution: &module_system::protocol::UiContribution,
    action: &module_system::protocol::UiAction,
) -> Result<serde_json::Value> {
    dispatch_module_ui_action(contribution, action).await
}

/// Compatibility wrapper for existing Minecraft callers.
pub async fn dispatch_minecraft_ui_action_with_progress<F>(
    contribution: &module_system::protocol::UiContribution,
    action: &module_system::protocol::UiAction,
    on_progress: F,
) -> Result<serde_json::Value>
where
    F: FnMut(serde_json::Value),
{
    dispatch_module_ui_action_with_progress(contribution, action, on_progress).await
}

/// Open a validated HTTP(S) link in the operating system's default browser.
pub fn open_external_url(target: &str) -> Result<()> {
    use anyhow::{Context, bail};
    let url = url::Url::parse(target).context("invalid external URL")?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("only absolute HTTP and HTTPS URLs can be opened");
    }
    let target = url.as_str();
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("explorer.exe");
        command.arg(target);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(target);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(target);
        command
    };
    command.spawn().context("could not start the system browser")?;
    Ok(())
}

/// Open the desktop file chooser for supported native Minecraft modpack archives.
pub async fn pick_minecraft_archive() -> Result<Option<String>> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Choose a Minecraft modpack archive")
        .add_filter("Modrinth modpack (.mrpack)", &["mrpack"])
        .add_filter("CurseForge modpack (.zip)", &["zip"])
        .pick_file()
        .await;
    Ok(picked.map(|file| file.path().display().to_string()))
}

/// Open a folder chooser for native Minecraft directory settings.
pub async fn pick_minecraft_folder() -> Result<Option<String>> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Choose a Minecraft folder")
        .pick_folder()
        .await;
    Ok(picked.map(|folder| folder.path().display().to_string()))
}

/// Open a general file chooser for native Minecraft module workflows.
pub async fn pick_minecraft_file() -> Result<Option<String>> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Choose a file")
        .pick_file()
        .await;
    Ok(picked.map(|file| file.path().display().to_string()))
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
