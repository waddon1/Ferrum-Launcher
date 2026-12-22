//! Ferrum Minecraft RPC adapter: Theseus owns installed modpack instances; FME remains for provider and Modpack Studio workflows.
#![recursion_limit = "512"]

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::{Component, Path, PathBuf},
};

use ferrum_minecraft_module::{fme, fme_archive, fme_resolver, mrpack, packwiz_fme};

mod auth;
mod fme_server;
mod skin;
mod ui;
mod installer;
mod loaders;
mod packwiz;
mod packwiz_import;
mod server;
mod theseus_bridge;

const ID: &str = "io.github.waddon1.minecraft";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PROTOCOL: ProtocolVersion = ProtocolVersion { major: 1, minor: 0 };
const MAX_LINE: usize = 1024 * 1024;
const MAX_INSTANCE_METADATA: u64 = 1024 * 1024;

struct InstanceCreationGuard(PathBuf);
impl Drop for InstanceCreationGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct MinecraftPreferences { memory_gb: u32, offline: bool, offline_name: String, sandbox: bool, migration_complete: bool, #[serde(default)] instance_directory: Option<String> }
impl Default for MinecraftPreferences {
    fn default() -> Self { Self { memory_gb: 4, offline: false, offline_name: "Player".into(), sandbox: false, migration_complete: false, instance_directory: None } }
}
fn preferences_path(root: &Path) -> PathBuf { root.join("modules").join(ID).join("preferences.json") }
fn read_preferences(root: &Path) -> Result<Value, String> {
    let path = preferences_path(root);
    let prefs = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => return Err("Minecraft preferences path must be a regular file".into()),
        Ok(meta) if meta.len() > 65536 => return Err("Minecraft preferences file is too large".into()),
        Ok(_) => serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| format!("Invalid Minecraft preferences: {e}"))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => MinecraftPreferences::default(),
        Err(e) => return Err(e.to_string()),
    };
    validate_preferences(&prefs)?;
    serde_json::to_value(prefs).map_err(|e| e.to_string())
}
fn validate_preferences(p: &MinecraftPreferences) -> Result<(), String> {
    if !(1..=32).contains(&p.memory_gb) { return Err("Default memory must be between 1 and 32 GB".into()); }
    if p.offline_name.is_empty() || p.offline_name.len() > 16 || !p.offline_name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("Offline player name must be 1-16 letters, numbers or underscores".into());
    }
    if let Some(directory) = &p.instance_directory {
        let path = Path::new(directory);
        if directory.trim().is_empty() || !path.is_absolute() || directory.len() > 4096 || directory.chars().any(char::is_control) {
            return Err("Instance installation directory must be a valid absolute path".into());
        }
    }
    Ok(())
}
pub(crate) fn instances_directory(root: &Path) -> Result<PathBuf, String> {
    let preferences = read_preferences(root)?;
    let directory = preferences.get("instance_directory").and_then(Value::as_str)
        .map(PathBuf::from).unwrap_or_else(|| root.join("instances"));
    if !directory.is_absolute() {
        return Err("Instance installation directory must be an absolute path".into());
    }
    fs::create_dir_all(&directory).map_err(|error| format!("could not create instance installation directory: {error}"))?;
    let metadata = fs::symlink_metadata(&directory).map_err(|error| format!("could not inspect instance installation directory: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("Instance installation directory must be a real directory, not a symbolic link".into());
    }
    directory.canonicalize().map_err(|error| format!("could not resolve instance installation directory: {error}"))
}
fn update_preferences(root: &Path, params: &Value) -> Result<Value, String> {
    let saved = read_preferences(root)?;
    let mut params = params.clone();
    if let Some(object) = params.as_object_mut() {
        for key in ["memory_gb", "offline", "offline_name", "sandbox"] {
            if object.get(key).and_then(Value::as_str).is_some_and(|text| matches!(text.trim(), "" | "keep current")) {
                let current = &saved[key];
                let text = current.as_str().map(str::to_owned).unwrap_or_else(|| current.to_string());
                object.insert(key.into(), json!(text));
            }
        }
    }
    let params = &params;
    let memory_gb = params.get("memory_gb").and_then(Value::as_str).ok_or("memory_gb must be a number")?.parse::<u32>().map_err(|_| "memory_gb must be a whole number")?;
    let parse_bool = |key: &str| -> Result<bool, String> { match params.get(key).and_then(Value::as_str) {
        Some("true") => Ok(true), Some("false") => Ok(false), _ => Err(format!("{key} must be true or false"))
    }};
    let mut instance_directory = params.get("instance_directory").and_then(Value::as_str)
        .map(str::trim).filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| saved.get("instance_directory").and_then(Value::as_str).map(str::to_owned));
    if let Some(directory) = instance_directory.as_mut() {
        let path = PathBuf::from(&*directory);
        if !path.is_absolute() { return Err("Instance installation directory must be an absolute path".into()); }
        fs::create_dir_all(&path).map_err(|error| format!("could not create instance installation directory: {error}"))?;
        let metadata = fs::symlink_metadata(&path).map_err(|error| format!("could not inspect instance installation directory: {error}"))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("Instance installation directory must be a real directory, not a symbolic link".into());
        }
        *directory = path.canonicalize().map_err(|error| format!("could not resolve instance installation directory: {error}"))?
            .to_string_lossy().into_owned();
    }
    let prefs = MinecraftPreferences {
        memory_gb, offline: parse_bool("offline")?,
        offline_name: params.get("offline_name").and_then(Value::as_str).ok_or("offline_name is required")?.trim().to_string(),
        sandbox: parse_bool("sandbox")?, migration_complete: true, instance_directory,
    };
    validate_preferences(&prefs)?;
    let path = preferences_path(root);
    let dir = path.parent().ok_or("Invalid preferences path")?;
    fs::create_dir_all(dir).map_err(|e| format!("Could not create settings directory: {e}"))?;
    let tmp = dir.join(format!(".preferences-{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        serde_json::to_writer_pretty(&mut file, &prefs).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    })();
    if result.is_err() { let _ = fs::remove_file(&tmp); }
    result?;
    serde_json::to_value(prefs).map_err(|e| e.to_string())
}


#[derive(Deserialize)]
struct InitializeRequest {
    module_id: String,
    module_version: String,
    supported_protocols: Vec<ProtocolRange>,
}

#[derive(Clone, Copy, Deserialize)]
struct ProtocolRange {
    major: u16,
    min_minor: u16,
    max_minor: u16,
}

#[derive(Serialize)]
struct InitializeResponse {
    module_id: String,
    module_version: String,
    protocol: ProtocolVersion,
    capabilities: Vec<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct ProtocolVersion {
    major: u16,
    minor: u16,
}

#[derive(Deserialize)]
struct Request {
    protocol: ProtocolVersion,
    id: u64,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct Response {
    protocol: ProtocolVersion,
    id: u64,
    outcome: Outcome,
}

#[derive(Serialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
enum Outcome {
    Success(Value),
    Error(ProtocolError),
}

#[derive(Serialize)]
struct ProtocolError {
    code: String,
    message: String,
}

#[derive(Deserialize)]
struct InstanceMetadata {
    name: String,
    #[serde(default)]
    pack_name: String,
    #[serde(default)]
    pack_version: String,
    #[serde(default)]
    mc_version: String,
    version_id: String,
    #[serde(default)]
    loader: String,
    #[serde(default)]
    loader_version: Option<String>,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    source_version: Option<String>,
    #[serde(default)]
    source_provider: Option<String>,
    #[serde(default)]
    icon_url: Option<String>,
}

fn write_fme_manifest_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| format!("could not inspect FME manifest: {e}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("FME manifest must be a regular file".into());
    }
    let parent = path.parent().ok_or("FME manifest has no parent directory")?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?.as_nanos();
    let temporary = parent.join(format!(".fme-manifest-{}-{nonce}.tmp", std::process::id()));
    let backup = parent.join(format!(".fme-manifest-{}-{nonce}.bak", std::process::id()));
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)
        .map_err(|e| format!("could not create temporary FME manifest: {e}"))?;
    if let Err(error) = output.write_all(bytes).and_then(|_| output.sync_all()) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("could not write temporary FME manifest: {error}"));
    }
    drop(output);
    fs::rename(path, &backup).map_err(|e| {
        let _ = fs::remove_file(&temporary);
        format!("could not stage previous FME manifest: {e}")
    })?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::rename(&backup, path);
        let _ = fs::remove_file(&temporary);
        return Err(format!("could not publish updated FME manifest: {error}"));
    }
    let _ = fs::remove_file(backup);
    Ok(())
}

fn publish_fme_reconciliation(
    project_path: &Path,
    staging_path: &Path,
    previous_lock: &fme::Lockfile,
    next_lock: &fme::Lockfile,
) -> Result<(), String> {
    use std::path::Component;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?.as_nanos();
    let backup = project_path.join(format!(".fme-update-backup-{}-{nonce}", std::process::id()));
    fs::create_dir(&backup).map_err(|error| format!("could not create FME update backup: {error}"))?;
    let old_paths = previous_lock.entries.iter().map(|entry| entry.path.clone()).collect::<std::collections::BTreeSet<_>>();
    let new_paths = next_lock.entries.iter().map(|entry| entry.path.clone()).collect::<std::collections::BTreeSet<_>>();
    let mut backed_up = Vec::<(PathBuf, PathBuf)>::new();
    let mut published = Vec::<PathBuf>::new();

    let operation = (|| -> Result<(), String> {
        for entry in &next_lock.entries {
            let relative = Path::new(&entry.path);
            if relative.is_absolute() || relative.components().any(|part| !matches!(part, Component::Normal(_))) || entry.path.contains('\\') {
                return Err(format!("unsafe FME update destination: {}", entry.path));
            }
            let source = staging_path.join(relative);
            let source_meta = fs::symlink_metadata(&source)
                .map_err(|error| format!("staged artifact {} is missing: {error}", entry.path))?;
            if source_meta.file_type().is_symlink() || !source_meta.is_file() {
                return Err(format!("staged artifact {} is not a regular file", entry.path));
            }
            let destination = project_path.join(relative);
            let mut parent = project_path.to_path_buf();
            let components = relative.components().collect::<Vec<_>>();
            for component in &components[..components.len().saturating_sub(1)] {
                if let Component::Normal(name) = component {
                    parent.push(name);
                    match fs::symlink_metadata(&parent) {
                        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() =>
                            return Err(format!("unsafe FME destination directory: {}", parent.display())),
                        Ok(_) => {}
                        Err(error) if error.kind() == io::ErrorKind::NotFound =>
                            fs::create_dir(&parent).map_err(|error| format!("could not create FME destination directory: {error}"))?,
                        Err(error) => return Err(format!("could not inspect FME destination directory: {error}")),
                    }
                }
            }
            match fs::symlink_metadata(&destination) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        return Err(format!("FME destination is not a regular file: {}", entry.path));
                    }
                    if !old_paths.contains(&entry.path) {
                        return Err(format!("refusing to overwrite an unmanaged file: {}", entry.path));
                    }
                    let backup_file = backup.join(relative);
                    if let Some(parent) = backup_file.parent() {
                        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                    }
                    fs::rename(&destination, &backup_file)
                        .map_err(|error| format!("could not back up previous managed file {}: {error}", entry.path))?;
                    backed_up.push((backup_file, destination.clone()));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("could not inspect FME destination {}: {error}", entry.path)),
            }
            fs::rename(&source, &destination)
                .map_err(|error| format!("could not publish updated artifact {}: {error}", entry.path))?;
            published.push(destination);
        }

        // Remove only obsolete paths recorded in the previous lock, and only after
        // their old hashes were verified by the caller.
        for entry in &previous_lock.entries {
            if new_paths.contains(&entry.path) { continue; }
            let relative = Path::new(&entry.path);
            let destination = project_path.join(relative);
            match fs::symlink_metadata(&destination) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() =>
                    return Err(format!("obsolete managed path is no longer a regular file: {}", entry.path)),
                Ok(_) => {
                    let backup_file = backup.join(relative);
                    if let Some(parent) = backup_file.parent() {
                        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                    }
                    fs::rename(&destination, &backup_file)
                        .map_err(|error| format!("could not stage obsolete managed file {}: {error}", entry.path))?;
                    backed_up.push((backup_file, destination));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Err(format!("previously managed file disappeared before update: {}", entry.path));
                }
                Err(error) => return Err(format!("could not inspect obsolete managed file {}: {error}", entry.path)),
            }
        }

        let lock_path = project_path.join(fme::LOCK_FILE);
        let staged_lock = staging_path.join(fme::LOCK_FILE);
        let lock_meta = fs::symlink_metadata(&lock_path)
            .map_err(|error| format!("could not inspect previous FME lockfile: {error}"))?;
        if lock_meta.file_type().is_symlink() || !lock_meta.is_file() {
            return Err("previous FME lockfile is not a regular file".into());
        }
        let lock_backup = backup.join(fme::LOCK_FILE);
        fs::rename(&lock_path, &lock_backup)
            .map_err(|error| format!("could not back up previous FME lockfile: {error}"))?;
        backed_up.push((lock_backup, lock_path.clone()));
        fs::rename(&staged_lock, &lock_path)
            .map_err(|error| format!("could not publish updated FME lockfile: {error}"))?;
        published.push(lock_path);
        Ok(())
    })();

    if let Err(error) = operation {
        for path in published.iter().rev() { let _ = fs::remove_file(path); }
        for (saved, original) in backed_up.iter().rev() {
            if let Some(parent) = original.parent() { let _ = fs::create_dir_all(parent); }
            let _ = fs::rename(saved, original);
        }
        let _ = fs::remove_dir_all(&backup);
        return Err(error);
    }
    fs::remove_file(project_path.join(".ferrum-modpack.previous.toml"))
        .map_err(|error| format!("update installed but previous manifest snapshot could not be removed: {error}"))?;
    fs::remove_dir_all(&backup).map_err(|error| format!("update installed but backup cleanup failed: {error}"))?;
    Ok(())
}

fn mutate_fme_project<F>(project_path: &Path, mutate: F) -> Result<fme::Manifest, String>
where
    F: FnOnce(&mut fme::Manifest) -> Result<(), String>,
{
    let metadata = fs::symlink_metadata(project_path)
        .map_err(|error| format!("could not inspect FME project directory: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("FME project path must be a real directory".into());
    }
    let manifest_path = project_path.join(fme::MANIFEST_FILE);
    let manifest_meta = fs::symlink_metadata(&manifest_path)
        .map_err(|error| format!("could not inspect FME manifest: {error}"))?;
    if manifest_meta.file_type().is_symlink() || !manifest_meta.is_file() || manifest_meta.len() > 1024 * 1024 {
        return Err("FME manifest must be a regular file no larger than 1 MiB".into());
    }
    let bytes = fs::read(&manifest_path).map_err(|error| error.to_string())?;
    let contents = std::str::from_utf8(&bytes).map_err(|_| "FME manifest is not UTF-8".to_owned())?;
    let mut manifest = fme::Manifest::parse(contents).map_err(|issues| issues.into_iter()
        .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
    mutate(&mut manifest)?;
    let issues = manifest.validate();
    if !issues.is_empty() {
        return Err(issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message))
            .collect::<Vec<_>>().join("; "));
    }
    // Preflight the lockfile before changing the manifest so an unsafe lock path
    // cannot leave a half-applied edit.
    let lock_path = project_path.join(fme::LOCK_FILE);
    let lock_exists = match fs::symlink_metadata(&lock_path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Err("FME lockfile must be a regular file before the manifest can be edited".into());
        }
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(format!("could not inspect FME lockfile: {error}")),
    };
    let updated = toml::to_string_pretty(&manifest)
        .map_err(|error| format!("could not serialize FME manifest: {error}"))?;

    // Preserve the exact manifest that produced the current lock. This snapshot
    // lets FME verify ownership of old artifacts before an update removes/replaces them.
    if lock_exists {
        let previous_path = project_path.join(".ferrum-modpack.previous.toml");
        match fs::symlink_metadata(&previous_path) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 1024 * 1024 => {
                return Err("previous FME manifest snapshot is not a safe regular file".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut snapshot = fs::OpenOptions::new().write(true).create_new(true).open(&previous_path)
                    .map_err(|error| format!("could not preserve previous FME manifest: {error}"))?;
                if let Err(error) = snapshot.write_all(&bytes).and_then(|_| snapshot.sync_all()) {
                    let _ = fs::remove_file(&previous_path);
                    return Err(format!("could not write previous FME manifest snapshot: {error}"));
                }
            }
            Err(error) => return Err(format!("could not inspect previous FME manifest snapshot: {error}")),
        }
    }
    write_fme_manifest_atomic(&manifest_path, updated.as_bytes())?;
    // Keep the previous lock alongside its exact manifest snapshot. It remains
    // authoritative only for files that still pass hash verification.
    Ok(manifest)
}

fn create_fme_project(
    project_path: &Path,
    name: &str,
    minecraft_version: &str,
    loader_name: &str,
    loader_version: Option<&str>,
    author: Option<&str>,
) -> Result<fme::Manifest, String> {
    if name.trim().is_empty() || minecraft_version.trim().is_empty() {
        return Err("project name and Minecraft version are required".into());
    }
    fs::create_dir_all(project_path).map_err(|error| format!("could not create FME project directory: {error}"))?;
    let metadata = fs::symlink_metadata(project_path).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("FME project path must be a real directory".into());
    }
    let loader = match loader_name.to_ascii_lowercase().as_str() {
        "vanilla" => fme::Loader::Vanilla,
        "neoforge" => fme::Loader::NeoForge,
        "fabric" => fme::Loader::Fabric,
        "forge" => fme::Loader::Forge,
        "quilt" => fme::Loader::Quilt,
        _ => return Err(format!("unsupported FME loader: {loader_name}")),
    };
    let mut id = String::new();
    let mut separator = false;
    for character in name.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            id.push(character);
            separator = false;
        } else if !separator && !id.is_empty() {
            id.push('-');
            separator = true;
        }
        if id.len() >= 96 { break; }
    }
    while id.ends_with('-') { id.pop(); }
    if id.is_empty() { id = "ferrum-pack".into(); }
    let manifest = fme::Manifest {
        schema: fme::MANIFEST_SCHEMA,
        pack: fme::PackMetadata {
            id,
            name: name.trim().to_owned(),
            version: "1.0.0".into(),
            summary: None,
            authors: author.filter(|value| !value.trim().is_empty()).map(|value| vec![value.trim().to_owned()]).unwrap_or_default(),
        },
        minecraft: fme::MinecraftTarget {
            version: minecraft_version.trim().to_owned(),
            loader,
            loader_version: loader_version.map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned),
        },
        mods: Vec::new(),
    };
    let issues = manifest.validate();
    if !issues.is_empty() {
        return Err(issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message))
            .collect::<Vec<_>>().join("; "));
    }
    let mut entries = fs::read_dir(project_path).map_err(|error| error.to_string())?;
    if entries.next().is_some() {
        return Err("new FME project destination must be empty".into());
    }
    let path = project_path.join(fme::MANIFEST_FILE);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&path)
        .map_err(|error| format!("could not create FME manifest (destination may already be a project): {error}"))?;
    let contents = toml::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    file.write_all(contents.as_bytes()).and_then(|_| file.sync_all())
        .map_err(|error| format!("could not write FME manifest: {error}"))?;
    Ok(manifest)
}

fn default_root() -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("WADDON1_LAUNCHER_DIR")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("RUSTLAUNCH_DIR").filter(|value| !value.is_empty()))
    {
        return Ok(path.into());
    }

    #[cfg(target_os = "windows")]
    {
        let base = env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Ok(base.join("Waddon1Launcher"))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        let current = base.join("waddon1-launcher");
        let legacy = base.join("rustlaunch");
        if !current.exists() && legacy.exists() {
            let _ = fs::rename(&legacy, &current);
        }
        Ok(current)
    }
}

fn data_root() -> Result<PathBuf, String> {
    let mut args = env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => default_root(),
        (Some(flag), Some(path), None) if flag == "--data-root" => Ok(path.into()),
        _ => Err("usage: ferrum-minecraft-module [--data-root PATH]".into()),
    }
}


/// Resolve the module data root for module-owned account and skin storage.
pub(crate) fn module_root() -> PathBuf {
    data_root().unwrap_or_else(|_| PathBuf::from("."))
}

fn valid_instance_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name == name.trim()
        && name == name.trim_end_matches(['.', ' '])
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
}

fn remove_instance(root: &Path, name: &str) -> Result<Value, String> {
    if !valid_instance_name(name)
        || name
            .chars()
            .any(|character| matches!(character, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        || name.ends_with('.')
        || name.ends_with(' ')
    {
        return Err("invalid instance identifier".into());
    }
    let instances = instances_directory(root)?;
    let root_metadata = fs::symlink_metadata(&instances)
        .map_err(|error| format!("could not inspect instances directory: {error}"))?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        return Err("instances path must be a real directory, not a symbolic link".into());
    }
    let target = instances.join(name);
    let target_metadata = fs::symlink_metadata(&target).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            "instance does not exist".to_owned()
        } else {
            format!("could not inspect instance directory: {error}")
        }
    })?;
    if target_metadata.file_type().is_symlink() || !target_metadata.is_dir() {
        return Err("instance path must be a real directory".into());
    }
    let metadata_path = target.join("instance.json");
    let metadata = fs::symlink_metadata(&metadata_path)
        .map_err(|error| format!("could not inspect instance metadata: {error}"))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAX_INSTANCE_METADATA
    {
        return Err("instance metadata is not a safe regular file".into());
    }
    let bytes = fs::read(&metadata_path)
        .map_err(|error| format!("could not read instance metadata: {error}"))?;
    let instance: InstanceMetadata =
        serde_json::from_slice(&bytes).map_err(|_| "instance metadata is invalid".to_owned())?;
    if instance.name != name {
        return Err("instance metadata name does not match its directory".into());
    }
    fs::remove_dir_all(&target).map_err(|error| format!("could not remove instance: {error}"))?;
    Ok(json!({ "removed": name }))
}

fn rename_instance(root: &Path, old_name: &str, new_name: &str) -> Result<Value, String> {
    if !valid_instance_name(old_name)
        || !valid_instance_name(new_name)
        || [old_name, new_name].iter().any(|name| {
            name.chars()
                .any(|character| matches!(character, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
                || name.ends_with('.')
                || name.ends_with(' ')
                || matches!(
                    name.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON"
                        | "PRN"
                        | "AUX"
                        | "NUL"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        })
    {
        return Err("invalid instance identifier".into());
    }
    if old_name == new_name {
        return Err("new instance name is unchanged".into());
    }
    let instances = instances_directory(root)?;
    let root_metadata = fs::symlink_metadata(&instances)
        .map_err(|error| format!("could not inspect instances directory: {error}"))?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        return Err("instances path must be a real directory, not a symbolic link".into());
    }
    let source = instances.join(old_name);
    let target = instances.join(new_name);
    let source_metadata = fs::symlink_metadata(&source).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            "instance does not exist".to_owned()
        } else {
            format!("could not inspect instance directory: {error}")
        }
    })?;
    if source_metadata.file_type().is_symlink() || !source_metadata.is_dir() {
        return Err("instance path must be a real directory".into());
    }
    if fs::symlink_metadata(&target).is_ok() {
        return Err("an instance with the requested name already exists".into());
    }
    let metadata_path = source.join("instance.json");
    let metadata_info = fs::symlink_metadata(&metadata_path)
        .map_err(|error| format!("could not inspect instance metadata: {error}"))?;
    if metadata_info.file_type().is_symlink()
        || !metadata_info.is_file()
        || metadata_info.len() > MAX_INSTANCE_METADATA
    {
        return Err("instance metadata is not a safe regular file".into());
    }
    let bytes = fs::read(&metadata_path)
        .map_err(|error| format!("could not read instance metadata: {error}"))?;
    let mut metadata: Value =
        serde_json::from_slice(&bytes).map_err(|_| "instance metadata is invalid".to_owned())?;
    if metadata.get("name").and_then(Value::as_str) != Some(old_name) {
        return Err("instance metadata name does not match its directory".into());
    }
    let object = metadata
        .as_object_mut()
        .ok_or_else(|| "instance metadata must be a JSON object".to_owned())?;
    object.insert("name".into(), Value::String(new_name.into()));

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let suffix = format!("{}.{}", std::process::id(), nonce);
    let temporary = source.join(format!(".instance.json.rename-{suffix}.tmp"));
    let backup = source.join(format!(".instance.json.rename-{suffix}.bak"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("could not stage updated metadata: {error}"))?;
    let staged = (|| -> Result<(), String> {
        serde_json::to_writer_pretty(&mut file, &metadata).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        fs::rename(&metadata_path, &backup)
            .map_err(|error| format!("could not stage original metadata: {error}"))?;
        if let Err(error) = fs::rename(&temporary, &metadata_path) {
            let _ = fs::rename(&backup, &metadata_path);
            return Err(format!("could not publish updated metadata: {error}"));
        }
        if let Err(error) = fs::rename(&source, &target) {
            let _ = fs::remove_file(&metadata_path);
            let _ = fs::rename(&backup, &metadata_path);
            return Err(format!("could not rename instance directory: {error}"));
        }
        let _ = fs::remove_file(target.join(backup.file_name().unwrap_or_default()));
        Ok(())
    })();
    if staged.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    staged?;
    Ok(json!({ "old_name": old_name, "new_name": new_name }))
}

fn initialise_instance_fme_project(
    game_dir: &Path,
    instance_name: &str,
    minecraft_version: &str,
    loader: &str,
    loader_version: Option<&str>,
) -> Result<(), String> {
    let loader = match loader {
        "vanilla" => fme::Loader::Vanilla,
        "neoforge" => fme::Loader::NeoForge,
        "fabric" => fme::Loader::Fabric,
        "quilt" => fme::Loader::Quilt,
        "forge" => fme::Loader::Forge,
        _ => return Err(format!("unsupported FME instance loader: {loader}")),
    };
    let mut id = String::new();
    let mut previous_separator = false;
    for character in instance_name.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            id.push(character);
            previous_separator = false;
        } else if !previous_separator && !id.is_empty() {
            id.push('-');
            previous_separator = true;
        }
        if id.len() >= 96 { break; }
    }
    while id.ends_with('-') { id.pop(); }
    if id.is_empty() { id = "minecraft-instance".into(); }

    let manifest = fme::Manifest {
        schema: fme::MANIFEST_SCHEMA,
        pack: fme::PackMetadata {
            id,
            name: instance_name.to_owned(),
            version: "1.0.0".into(),
            summary: Some("Ferrum Minecraft instance managed by FME.".into()),
            authors: Vec::new(),
        },
        minecraft: fme::MinecraftTarget {
            version: minecraft_version.to_owned(),
            loader,
            loader_version: loader_version.map(str::to_owned),
        },
        mods: Vec::new(),
    };
    let issues = manifest.validate();
    if !issues.is_empty() {
        return Err(issues.into_iter()
            .map(|issue| format!("{}: {}", issue.field, issue.message))
            .collect::<Vec<_>>().join("; "));
    }
    let contents = toml::to_string_pretty(&manifest)
        .map_err(|error| format!("could not serialise initial FME manifest: {error}"))?;
    let path = game_dir.join(fme::MANIFEST_FILE);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("could not create the instance FME manifest: {error}"))?;
    file.write_all(contents.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("could not write the instance FME manifest: {error}"))?;
    Ok(())
}

async fn create_instance(root: &Path, params: &Value) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "name must be a string".to_owned())?;
    let minecraft_version = params
        .get("minecraft_version")
        .and_then(Value::as_str)
        .ok_or_else(|| "minecraft_version must be a string".to_owned())?;
    let version_id = params
        .get("version_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "version_id must be a string".to_owned())?;
    let loader = params
        .get("loader")
        .and_then(Value::as_str)
        .unwrap_or("vanilla");
    let loader_version = params.get("loader_version").and_then(Value::as_str);
    if !valid_instance_name(name)
        || name
            .chars()
            .any(|character| matches!(character, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        || name.ends_with('.')
        || name.ends_with(' ')
        || matches!(
            name.split('.')
                .next()
                .unwrap_or("")
                .to_ascii_uppercase()
                .as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    {
        return Err("invalid instance name".into());
    }
    for (field, value) in [
        ("minecraft_version", minecraft_version),
        ("version_id", version_id),
    ] {
        if value.is_empty() || value.len() > 128 || value.chars().any(char::is_control) {
            return Err(format!("{field} must be 1-128 non-control characters"));
        }
    }
    if !matches!(loader, "vanilla" | "fabric" | "quilt" | "forge" | "neoforge") {
        return Err(format!("unsupported Minecraft loader: {loader}"));
    }
    if loader != "vanilla" && loader_version.is_none() {
        return Err(format!("{loader} version is required"));
    }
    if loader_version.is_some_and(|value| {
        value.is_empty() || value.len() > 128 || value.chars().any(char::is_control)
    }) {
        return Err("loader_version must be 1-128 non-control characters".into());
    }
    if !valid_instance_name(version_id)
        || version_id.chars().any(|character| matches!(character, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err("invalid Minecraft version profile ID".into());
    }

    fs::create_dir_all(root).map_err(|error| format!("could not create data root: {error}"))?;
    let root_metadata = fs::symlink_metadata(root)
        .map_err(|error| format!("could not inspect data root: {error}"))?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        return Err("data root must be a real directory, not a symbolic link".into());
    }
    let instances = instances_directory(root)?;
    match fs::create_dir(&instances) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("could not create instances directory: {error}")),
    }
    let root_metadata = fs::symlink_metadata(&instances)
        .map_err(|error| format!("could not inspect instances directory: {error}"))?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        return Err("instances path must be a real directory, not a symbolic link".into());
    }
    let target = instances.join(name);
    match fs::symlink_metadata(&target) {
        Ok(_) => return Err("an instance with the requested name already exists".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("could not inspect target instance path: {error}")),
    }
    // Reserve this instance name across concurrent module requests/processes.
    // create_new is atomic, unlike relying on a later directory rename to detect
    // two installs racing to publish the same destination.
    let creation_lock_path = instances.join(format!(".create-lock-{name}"));
    let _creation_lock = match fs::OpenOptions::new().write(true).create_new(true).open(&creation_lock_path) {
        Ok(file) => {
            drop(file);
            InstanceCreationGuard(creation_lock_path)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists =>
            return Err("an instance with this name is already being created".into()),
        Err(error) => return Err(format!("could not reserve instance name: {error}")),
    };

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let staging = instances.join(format!(".create-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging).map_err(|error| format!("could not stage new instance: {error}"))?;
    let metadata = json!({
        "name": name,
        "pack_name": "",
        "pack_version": "",
        "mc_version": minecraft_version,
        "loader": loader,
        "loader_version": loader_version,
        "version_id": version_id,
        "game_directory": ".minecraft",
        "project": null,
        "source_version": null,
        "icon_url": null,
        "launch": { "java_path": "", "memory_mb": null, "min_memory_mb": null, "jvm_args": "", "game_args": "" },
        "pack_files": []
    });
    let result = async {
        let game_dir = staging.join(".minecraft");
        let base_version_id = if loader == "vanilla" { version_id } else { minecraft_version };
        installer::install_vanilla(&game_dir, &root.join("cache").join("minecraft-shared"), minecraft_version, base_version_id, &mut |_| {}).await?;
        let installed_version_id = if loader == "vanilla" {
            version_id.to_owned()
        } else {
            loaders::install_loader(
                &game_dir,
                loader,
                loader_version,
                minecraft_version,
            ).await?
        };
        // Every newly-created instance is an FME project at its actual game root.
        // This keeps FME-managed mods in .minecraft/mods, where the game loads them.
        initialise_instance_fme_project(
            &game_dir,
            name,
            minecraft_version,
            loader,
            loader_version,
        )?;
        let mut metadata = metadata.clone();
        metadata["modpack_engine"] = json!("fme");
        metadata["version_id"] = json!(installed_version_id);
        let path = staging.join("instance.json");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| format!("could not create instance metadata: {error}"))?;
        serde_json::to_writer_pretty(&mut file, &metadata).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        // Windows cannot rename a directory while a file handle inside it remains open.
        drop(file);
        match fs::symlink_metadata(&target) {
            Ok(_) => return Err("an instance with the requested name already exists".into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("could not recheck instance destination: {error}")),
        }
        fs::rename(&staging, &target)
            .map_err(|error| format!("could not publish new instance: {error}"))?;
        Ok::<String, String>(installed_version_id)
    }.await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    let installed_version_id = result?;
    Ok(json!({
        "instance": {
            "name": name,
            "minecraft_version": minecraft_version,
            "version_id": installed_version_id,
            "game_directory": ".minecraft",
            "loader": loader,
            "loader_version": loader_version
        }
    }))
}



const MAX_ARCHIVE_ENTRIES: usize = 50_000;
const MAX_ARCHIVE_BYTES: u64 = 50 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_COMPRESSED_BYTES: u64 = 50 * 1024 * 1024 * 1024;

fn validate_archive_instance(root: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_instance_name(name) || name.chars().any(|c| matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*')) {
        return Err("invalid instance identifier".into());
    }
    let instances = instances_directory(root)?;
    let root_info = fs::symlink_metadata(&instances).map_err(|e| format!("could not inspect instances directory: {e}"))?;
    if root_info.file_type().is_symlink() || !root_info.is_dir() {
        return Err("instances path must be a real directory".into());
    }
    let source = instances.join(name);
    let info = fs::symlink_metadata(&source).map_err(|e| if e.kind() == io::ErrorKind::NotFound {
        "instance does not exist".to_owned()
    } else { format!("could not inspect instance: {e}") })?;
    if info.file_type().is_symlink() || !info.is_dir() {
        return Err("instance path must be a real directory".into());
    }
    let metadata_path = source.join("instance.json");
    let metadata_info = fs::symlink_metadata(&metadata_path).map_err(|e| format!("could not inspect instance metadata: {e}"))?;
    if metadata_info.file_type().is_symlink() || !metadata_info.is_file() || metadata_info.len() > MAX_INSTANCE_METADATA {
        return Err("instance metadata is not a safe regular file".into());
    }
    let metadata: Value = serde_json::from_slice(&fs::read(&metadata_path).map_err(|e| e.to_string())?)
        .map_err(|_| "instance metadata is invalid".to_owned())?;
    if metadata.get("name").and_then(Value::as_str) != Some(name) {
        return Err("instance metadata name does not match its directory".into());
    }
    Ok(source)
}

fn ensure_archive_tree_safe(path: &Path, entries: &mut usize, bytes: &mut u64) -> Result<(), String> {
    for item in fs::read_dir(path).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        *entries = entries.saturating_add(1);
        if *entries > MAX_ARCHIVE_ENTRIES { return Err("instance contains too many entries to archive".into()); }
        let child = item.path();
        let info = fs::symlink_metadata(&child).map_err(|e| e.to_string())?;
        if info.file_type().is_symlink() { return Err("instance contains a symbolic link; refusing to archive it".into()); }
        if info.is_dir() {
            ensure_archive_tree_safe(&child, entries, bytes)?;
        } else if info.is_file() {
            *bytes = bytes.saturating_add(info.len());
            if *bytes > MAX_ARCHIVE_BYTES { return Err("instance exceeds the 50 GiB archive limit".into()); }
        } else { return Err("instance contains an unsupported filesystem entry".into()); }
    }
    Ok(())
}

fn append_archive_tree<W: Write>(
    archive: &mut tar::Builder<W>,
    source: &Path,
    current: &Path,
) -> Result<(), String> {
    for item in fs::read_dir(current).map_err(|error| error.to_string())? {
        let item = item.map_err(|error| error.to_string())?;
        let path = item.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
        if metadata.file_type().is_symlink() {
            return Err("instance contains a symbolic link; refusing to archive it".into());
        }
        let relative = path.strip_prefix(source).map_err(|_| "instance archive path escaped its root".to_owned())?;
        if relative.as_os_str().is_empty() || relative.components().any(|component| !matches!(component, Component::Normal(_))) {
            return Err("instance contains an unsafe archive path".into());
        }
        if metadata.is_dir() {
            archive.append_dir(relative, &path).map_err(|error| format!("could not add archive directory: {error}"))?;
            append_archive_tree(archive, source, &path)?;
        } else if metadata.is_file() {
            archive.append_path_with_name(&path, relative).map_err(|error| format!("could not add archive file: {error}"))?;
        } else {
            return Err("instance contains an unsupported filesystem entry".into());
        }
    }
    Ok(())
}
fn export_instance(root: &Path, instance_id: &str, archive_path: &str) -> Result<Value, String> {
    let source = validate_archive_instance(root, instance_id)?;
    let destination = PathBuf::from(archive_path);
    if !destination.is_absolute() || destination == source || destination.starts_with(&source) {
        return Err("archive destination must be an absolute path outside the instance".into());
    }
    if !destination.file_name().and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".tar.zst")) {
        return Err("instance exports must use the .tar.zst file extension".into());
    }
    let mut entries = 0usize;
    let mut bytes = 0u64;
    ensure_archive_tree_safe(&source, &mut entries, &mut bytes)?;
    let file = fs::OpenOptions::new().write(true).create_new(true).open(&destination)
        .map_err(|e| format!("could not create archive destination: {e}"))?;
    let encoder = zstd::stream::write::Encoder::new(file, 10)
        .map_err(|e| format!("could not start Zstandard compression: {e}"))?;
    let mut archive = tar::Builder::new(encoder);
    let result = append_archive_tree(&mut archive, &source, &source)
        .and_then(|_| archive.finish().map_err(|e| format!("could not finish instance archive: {e}")));
    if let Err(error) = result {
        let _ = fs::remove_file(&destination);
        return Err(error);
    }
    let encoder = archive.into_inner().map_err(|e| format!("could not finalize Zstandard archive: {e}"))?;
    let output = encoder.finish().map_err(|e| format!("could not finish Zstandard archive: {e}"))?;
    let size = output.metadata().map_err(|e| e.to_string())?.len();
    if size > MAX_ARCHIVE_COMPRESSED_BYTES {
        let _ = fs::remove_file(&destination);
        return Err("compressed archive exceeds the 50 GiB limit".into());
    }
    Ok(json!({"instance_id":instance_id,"archive_path":destination.to_string_lossy(),"archive_bytes":size}))
}

fn import_instance(root: &Path, archive_path: &str, new_name: &str) -> Result<Value, String> {
    if !valid_instance_name(new_name)
        || new_name.chars().any(|c| matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        || new_name.ends_with('.') || new_name.ends_with(' ')
    {
        return Err("invalid destination instance identifier".into());
    }
    let archive_path = PathBuf::from(archive_path);
    if !archive_path.is_absolute() { return Err("archive source must be an absolute path".into()); }
    if !archive_path.file_name().and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".tar.zst")) {
        return Err("instance imports must be a .tar.zst archive".into());
    }
    let archive_info = fs::symlink_metadata(&archive_path).map_err(|e| format!("could not inspect archive: {e}"))?;
    if archive_info.file_type().is_symlink() || !archive_info.is_file() || archive_info.len() > MAX_ARCHIVE_COMPRESSED_BYTES {
        return Err("archive source must be a regular file no larger than 50 GiB".into());
    }
    let instances = instances_directory(root)?;
    fs::create_dir_all(&instances).map_err(|e| format!("could not create instances directory: {e}"))?;
    let instances_info = fs::symlink_metadata(&instances).map_err(|e| e.to_string())?;
    if instances_info.file_type().is_symlink() || !instances_info.is_dir() { return Err("instances path must be a real directory".into()); }
    let target = instances.join(new_name);
    match fs::symlink_metadata(&target) {
        Ok(_) => return Err("an instance with the requested name already exists".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("could not inspect destination: {e}")),
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let staging = instances.join(format!(".import-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging).map_err(|e| format!("could not create import staging directory: {e}"))?;
    let result = (|| -> Result<u64, String> {
        let file = fs::File::open(&archive_path).map_err(|e| format!("could not open archive: {e}"))?;
        let decoder = zstd::stream::read::Decoder::new(file)
            .map_err(|e| format!("invalid Zstandard archive: {e}"))?;
        let mut archive = tar::Archive::new(decoder);
        let items = archive.entries().map_err(|e| format!("invalid tar.zst archive: {e}"))?;
        let mut seen = std::collections::BTreeSet::new();
        let mut count = 0usize;
        let mut total = 0u64;
        for item in items {
            let mut entry = item.map_err(|e| format!("invalid archive entry: {e}"))?;
            count += 1;
            if count > MAX_ARCHIVE_ENTRIES { return Err("archive contains too many entries".into()); }
            let entry_type = entry.header().entry_type();
            if !entry_type.is_file() && !entry_type.is_dir() { return Err("archive contains a link or unsupported filesystem entry".into()); }
            let raw_path = entry.path().map_err(|e| format!("invalid archive path: {e}"))?.into_owned();
            let mut clean = PathBuf::new();
            for component in raw_path.components() {
                match component {
                    Component::CurDir => {}
                    Component::Normal(part) => clean.push(part),
                    _ => return Err("archive contains an unsafe path".into()),
                }
            }
            if clean.as_os_str().is_empty() { continue; }
            if !seen.insert(clean.clone()) { return Err("archive contains duplicate paths".into()); }
            if entry_type.is_file() {
                total = total.saturating_add(entry.size());
                if total > MAX_ARCHIVE_BYTES { return Err("archive expands beyond the 50 GiB limit".into()); }
            }
            let output = staging.join(&clean);
            if !output.starts_with(&staging) { return Err("archive path escapes the staging directory".into()); }
            if let Some(parent) = output.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            if entry_type.is_dir() {
                fs::create_dir_all(&output).map_err(|e| e.to_string())?;
            } else {
                if output.exists() { return Err("archive contains conflicting paths".into()); }
                entry.unpack(&output).map_err(|e| format!("could not extract archive entry: {e}"))?;
            }
        }
        let metadata_path = staging.join("instance.json");
        let info = fs::symlink_metadata(&metadata_path).map_err(|_| "archive does not contain instance.json".to_owned())?;
        if info.file_type().is_symlink() || !info.is_file() || info.len() > MAX_INSTANCE_METADATA {
            return Err("archive instance metadata is not a safe regular file".into());
        }
        let mut metadata: Value = serde_json::from_slice(&fs::read(&metadata_path).map_err(|e| e.to_string())?)
            .map_err(|_| "archive instance metadata is invalid".to_owned())?;
        let parsed: InstanceMetadata = serde_json::from_value(metadata.clone())
            .map_err(|_| "archive instance metadata is missing required fields".to_owned())?;
        if !valid_instance_name(&parsed.name) || parsed.version_id.is_empty() {
            return Err("archive instance metadata contains invalid identifiers".into());
        }
        metadata.as_object_mut().ok_or("archive instance metadata must be a JSON object")?
            .insert("name".into(), Value::String(new_name.into()));
        let mut output = fs::OpenOptions::new().write(true).truncate(true).open(&metadata_path).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut output, &metadata).map_err(|e| e.to_string())?;
        output.sync_all().map_err(|e| e.to_string())?;
        drop(output);
        match fs::symlink_metadata(&target) {
            Ok(_) => return Err("an instance with the requested name already exists".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not inspect destination: {e}")),
        }
        fs::rename(&staging, &target).map_err(|e| format!("could not publish imported instance: {e}"))?;
        Ok(total)
    })();
    if result.is_err() { let _ = fs::remove_dir_all(&staging); }
    let total = result?;
    Ok(json!({"instance_id":new_name,"archive_path":archive_path.to_string_lossy(),"uncompressed_bytes":total}))
}

const MAX_DUPLICATE_ENTRIES: usize = 50_000;
const MAX_DUPLICATE_BYTES: u64 = 50 * 1024 * 1024 * 1024;

fn copy_instance_tree(source: &Path, destination: &Path, entries: &mut usize, bytes: &mut u64) -> Result<(), String> {
    fs::create_dir(destination).map_err(|e| format!("could not create staged directory: {e}"))?;
    for entry in fs::read_dir(source).map_err(|e| format!("could not read source instance: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        *entries = entries.saturating_add(1);
        if *entries > MAX_DUPLICATE_ENTRIES { return Err("instance contains too many filesystem entries to duplicate".into()); }
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let info = fs::symlink_metadata(&from).map_err(|e| e.to_string())?;
        if info.file_type().is_symlink() { return Err("instance contains a symbolic link; refusing to duplicate it".into()); }
        if info.is_dir() {
            copy_instance_tree(&from, &to, entries, bytes)?;
        } else if info.is_file() {
            *bytes = bytes.saturating_add(info.len());
            if *bytes > MAX_DUPLICATE_BYTES { return Err("instance exceeds the 50 GiB duplication limit".into()); }
            fs::copy(&from, &to).map_err(|e| format!("could not copy instance file: {e}"))?;
        } else { return Err("instance contains an unsupported filesystem entry".into()); }
    }
    Ok(())
}

fn duplicate_instance(root: &Path, source_name: &str, new_name: &str) -> Result<Value, String> {
    let valid_portable = |name: &str| {
        valid_instance_name(name)
            && !name.chars().any(|c| matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
            && !name.ends_with('.') && !name.ends_with(' ')
            && !matches!(name.split('.').next().unwrap_or("").to_ascii_uppercase().as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" |
                "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" |
                "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9")
    };
    if !valid_portable(source_name) || !valid_portable(new_name) || source_name == new_name {
        return Err("invalid source or destination instance identifier".into());
    }
    let instances = instances_directory(root)?;
    let root_info = fs::symlink_metadata(&instances).map_err(|e| if e.kind() == io::ErrorKind::NotFound {
        "instance does not exist".to_owned()
    } else { format!("could not inspect instances directory: {e}") })?;
    if root_info.file_type().is_symlink() || !root_info.is_dir() { return Err("instances path must be a real directory".into()); }
    let source = instances.join(source_name);
    let source_info = fs::symlink_metadata(&source).map_err(|e| if e.kind() == io::ErrorKind::NotFound {
        "instance does not exist".to_owned()
    } else { format!("could not inspect source instance: {e}") })?;
    if source_info.file_type().is_symlink() || !source_info.is_dir() { return Err("source instance must be a real directory".into()); }
    let target = instances.join(new_name);
    match fs::symlink_metadata(&target) {
        Ok(_) => return Err("an instance with the requested name already exists".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("could not inspect destination: {e}")),
    }
    let metadata_path = source.join("instance.json");
    let metadata_info = fs::symlink_metadata(&metadata_path).map_err(|e| format!("could not inspect instance metadata: {e}"))?;
    if metadata_info.file_type().is_symlink() || !metadata_info.is_file() || metadata_info.len() > MAX_INSTANCE_METADATA {
        return Err("instance metadata is not a safe regular file".into());
    }
    let metadata_bytes = fs::read(&metadata_path).map_err(|e| e.to_string())?;
    let mut metadata: Value = serde_json::from_slice(&metadata_bytes).map_err(|_| "instance metadata is invalid".to_owned())?;
    if metadata.get("name").and_then(Value::as_str) != Some(source_name) {
        return Err("instance metadata name does not match its directory".into());
    }
    metadata.as_object_mut().ok_or("instance metadata must be a JSON object")?
        .insert("name".into(), Value::String(new_name.into()));
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let staging = instances.join(format!(".duplicate-{}-{nonce}", std::process::id()));
    let result = (|| -> Result<(), String> {
        let mut entries = 0usize;
        let mut bytes = 0u64;
        copy_instance_tree(&source, &staging, &mut entries, &mut bytes)?;
        let staged_metadata = staging.join("instance.json");
        let mut file = fs::OpenOptions::new().write(true).truncate(true).open(&staged_metadata)
            .map_err(|e| format!("could not update duplicated metadata: {e}"))?;
        serde_json::to_writer_pretty(&mut file, &metadata).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        match fs::symlink_metadata(&target) {
            Ok(_) => return Err("an instance with the requested name already exists".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not inspect destination: {e}")),
        }
        fs::rename(&staging, &target).map_err(|e| format!("could not publish duplicated instance: {e}"))?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_dir_all(&staging); }
    result?;
    Ok(json!({ "source_instance_id": source_name, "instance_id": new_name }))
}

fn read_instance_metadata(root: &Path, name: &str) -> Result<(PathBuf, Value), String> {
    if !valid_instance_name(name) { return Err("invalid instance identifier".into()); }
    let instances = instances_directory(root)?;
    let im = fs::symlink_metadata(&instances).map_err(|e| if e.kind() == io::ErrorKind::NotFound { "instance does not exist".to_owned() } else { format!("could not inspect instances directory: {e}") })?;
    if im.file_type().is_symlink() || !im.is_dir() { return Err("instances path must be a real directory".into()); }
    let directory = instances.join(name);
    let dm = fs::symlink_metadata(&directory).map_err(|e| if e.kind() == io::ErrorKind::NotFound { "instance does not exist".to_owned() } else { format!("could not inspect instance directory: {e}") })?;
    if dm.file_type().is_symlink() || !dm.is_dir() { return Err("instance path must be a real directory".into()); }
    let path = directory.join("instance.json");
    let meta = fs::symlink_metadata(&path).map_err(|e| format!("could not inspect instance metadata: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_INSTANCE_METADATA { return Err("instance metadata is not a safe regular file".into()); }
    let bytes = fs::read(&path).map_err(|e| format!("could not read instance metadata: {e}"))?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "instance metadata is invalid".to_owned())?;
    if value.get("name").and_then(Value::as_str) != Some(name) { return Err("instance metadata name does not match its directory".into()); }
    Ok((path, value))
}

fn validate_launch_settings(settings: &Value) -> Result<(), String> {
    let object = settings.as_object().ok_or("settings must be a JSON object")?;
    const ALLOWED: [&str; 5] = ["java_path", "memory_mb", "min_memory_mb", "jvm_args", "game_args"];
    if object.keys().any(|key| !ALLOWED.contains(&key.as_str())) {
        return Err("settings contain an unsupported field".into());
    }
    let java_path = object.get("java_path").and_then(Value::as_str)
        .ok_or("java_path must be a string")?;
    let jvm_args = object.get("jvm_args").and_then(Value::as_str)
        .ok_or("jvm_args must be a string")?;
    let game_args = object.get("game_args").and_then(Value::as_str)
        .ok_or("game_args must be a string")?;
    if java_path.len() > 4096 || jvm_args.len() > 16384 || game_args.len() > 16384
        || [java_path, jvm_args, game_args].iter().any(|v| v.chars().any(char::is_control)) {
        return Err("Java path and launch arguments contain invalid or oversized values".into());
    }
    for key in ["memory_mb", "min_memory_mb"] {
        if let Some(value) = object.get(key).filter(|v| !v.is_null()) {
            let memory = value.as_u64().ok_or_else(|| format!("{key} must be an integer or null"))?;
            if !(256..=131072).contains(&memory) { return Err(format!("{key} must be between 256 and 131072 MiB")); }
        }
    }
    let max = object.get("memory_mb").and_then(Value::as_u64);
    let min = object.get("min_memory_mb").and_then(Value::as_u64);
    if max.zip(min).is_some_and(|(max, min)| min > max) { return Err("minimum memory cannot exceed maximum memory".into()); }
    Ok(())
}

fn get_instance_settings(root: &Path, name: &str) -> Result<Value, String> {
    let (_, metadata) = read_instance_metadata(root, name)?;
    let settings = metadata.get("launch").cloned().unwrap_or_else(|| json!({
        "java_path": "", "memory_mb": null, "min_memory_mb": null, "jvm_args": "", "game_args": ""
    }));
    validate_launch_settings(&settings)?;
    let show = |key: &str| match settings.get(key) {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => "default".to_owned(),
    };
    let message = format!("Max memory: {} MiB, min memory: {} MiB, Java: {}, JVM args: {}, game args: {}",
        show("memory_mb"), show("min_memory_mb"), show("java_path"), show("jvm_args"), show("game_args"));
    Ok(json!({ "instance_id": name, "settings": settings, "message": message }))
}

/// Applies text-box input over saved settings: blank keeps a value, "-" clears it.
fn patched_settings(root: &Path, name: &str, patch: &Value) -> Result<Value, String> {
    let mut settings = get_instance_settings(root, name)?["settings"].take();
    let object = settings.as_object_mut().ok_or("settings must be a JSON object")?;
    for key in ["memory_mb", "min_memory_mb", "java_path", "jvm_args", "game_args"] {
        let text = patch.get(key).and_then(Value::as_str).unwrap_or("").trim();
        let numeric = key.ends_with("_mb");
        let value = match text {
            "" => continue,
            "-" if numeric => Value::Null,
            "-" => json!(""),
            _ if numeric => json!(text.parse::<u64>().map_err(|_| format!("{key} must be a whole number"))?),
            _ => json!(text),
        };
        object.insert(key.into(), value);
    }
    Ok(settings)
}

fn update_instance_settings(root: &Path, name: &str, settings: &Value) -> Result<Value, String> {
    validate_launch_settings(settings)?;
    let (metadata_path, mut metadata) = read_instance_metadata(root, name)?;
    metadata.as_object_mut().ok_or("instance metadata must be a JSON object")?.insert("launch".into(), settings.clone());
    let directory = metadata_path.parent().ok_or("invalid instance metadata path")?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let suffix = format!("{}.{}", std::process::id(), nonce);
    let temporary = directory.join(format!(".instance.json.settings-{suffix}.tmp"));
    let backup = directory.join(format!(".instance.json.settings-{suffix}.bak"));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|e| format!("could not stage instance settings: {e}"))?;
    let result = (|| -> Result<(), String> {
        serde_json::to_writer_pretty(&mut file, &metadata).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&metadata_path, &backup).map_err(|e| format!("could not stage existing instance metadata: {e}"))?;
        if let Err(e) = fs::rename(&temporary, &metadata_path) {
            let _ = fs::rename(&backup, &metadata_path);
            return Err(format!("could not publish instance settings: {e}"));
        }
        let _ = fs::remove_file(&backup);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
        if backup.exists() && !metadata_path.exists() { let _ = fs::rename(&backup, &metadata_path); }
    }
    result?;
    Ok(json!({ "instance_id": name, "settings": settings, "message": "Settings saved." }))
}

fn instance_packwiz_path(root:&Path, instance_id:&str)->Result<PathBuf,String> {
    if !valid_instance_name(instance_id) || instance_id.chars().any(|c|matches!(c,':'|'<'|'>'|'"'|'|'|'?'|'*')) {
        return Err("invalid instance_id".into());
    }
    let directory=instances_directory(root)?.join(instance_id);
    let metadata_path=directory.join("instance.json");
    let dir_meta=fs::symlink_metadata(&directory).map_err(|e|if e.kind()==io::ErrorKind::NotFound{"instance does not exist".to_owned()}else{e.to_string()})?;
    if dir_meta.file_type().is_symlink()||!dir_meta.is_dir(){return Err("instance directory is not a regular directory".into())}
    let meta=fs::symlink_metadata(&metadata_path).map_err(|e|e.to_string())?;
    if meta.file_type().is_symlink()||!meta.is_file()||meta.len()>MAX_INSTANCE_METADATA{return Err("instance metadata is invalid".into())}
    let value:Value=serde_json::from_slice(&fs::read(&metadata_path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    if value.get("name").and_then(Value::as_str)!=Some(instance_id){return Err("instance metadata identity does not match its directory".into())}
    let relative=value.get("packwiz_project").and_then(Value::as_str).unwrap_or("packwiz");
    if relative!="packwiz"{return Err("instance Packwiz project path is not supported".into())}
    let project=directory.join(relative);
    match fs::symlink_metadata(&project) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Err("instance Packwiz project is not a regular directory".into()),
        Ok(_) => {},
        Err(error) if error.kind()==io::ErrorKind::NotFound => {
            let mc=value.get("mc_version").and_then(Value::as_str).ok_or("instance Minecraft version is missing")?;
            let loader=value.get("loader").and_then(Value::as_str).unwrap_or("vanilla");
            let loader_version=value.get("loader_version").and_then(Value::as_str);
            let loader_info=if loader=="vanilla"{None}else{Some((loader,loader_version.ok_or("instance loader version is missing")?))};
            packwiz::create(&project,instance_id,mc,loader_info,None).map_err(|e|format!("could not initialise Packwiz project for this instance: {e:#}"))?;
            let source_mods=directory.join(".minecraft").join("mods");
            if let Ok(source_meta)=fs::symlink_metadata(&source_mods) {
                if source_meta.file_type().is_symlink()||!source_meta.is_dir(){return Err("instance mods directory is not a regular directory".into())}
                let target_mods=project.join("mods");
                fs::create_dir_all(&target_mods).map_err(|e|e.to_string())?;
                for entry in fs::read_dir(&source_mods).map_err(|e|e.to_string())? {
                    let entry=entry.map_err(|e|e.to_string())?;
                    let kind=entry.file_type().map_err(|e|e.to_string())?;
                    if kind.is_symlink(){return Err("instance mods directory contains a symbolic link".into())}
                    if kind.is_file(){fs::copy(entry.path(),target_mods.join(entry.file_name())).map_err(|e|format!("could not import existing instance mod: {e}"))?;}
                }
            }
            packwiz::refresh(&project).map_err(|e|format!("could not index existing instance mods: {e:#}"))?;
        },
        Err(error)=>return Err(error.to_string()),
    }
    Ok(project)
}

fn instance_fme_path(root: &Path, instance_id: &str) -> Result<PathBuf, String> {
    let (_, metadata) = read_instance_metadata(root, instance_id)?;
    let directory = instances_directory(root)?.join(instance_id);
    let game_directory = metadata.get("game_directory").and_then(Value::as_str).unwrap_or(".minecraft");
    if game_directory != ".minecraft" {
        return Err("instance has an unsupported game directory layout".into());
    }
    let game_dir = directory.join(game_directory);
    let game_meta = fs::symlink_metadata(&game_dir)
        .map_err(|error| format!("could not inspect instance game directory: {error}"))?;
    if game_meta.file_type().is_symlink() || !game_meta.is_dir() {
        return Err("instance game directory must be a real directory".into());
    }
    let manifest_path = game_dir.join(fme::MANIFEST_FILE);
    match fs::symlink_metadata(&manifest_path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_INSTANCE_METADATA => {
            return Err("instance FME manifest must be a regular file no larger than 1 MiB".into());
        }
        Ok(_) => {
            let bytes = fs::read(&manifest_path).map_err(|error| error.to_string())?;
            let contents = std::str::from_utf8(&bytes).map_err(|_| "instance FME manifest is not UTF-8".to_owned())?;
            fme::Manifest::parse(contents).map_err(|issues| issues.into_iter()
                .map(|issue| format!("{}: {}", issue.field, issue.message))
                .collect::<Vec<_>>().join("; "))?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let minecraft_version = metadata.get("mc_version").and_then(Value::as_str)
                .ok_or("instance Minecraft version is missing")?;
            let loader = metadata.get("loader").and_then(Value::as_str).unwrap_or("vanilla");
            let loader_version = metadata.get("loader_version").and_then(Value::as_str);
            initialise_instance_fme_project(&game_dir, instance_id, minecraft_version, loader, loader_version)?;
        }
        Err(error) => return Err(format!("could not inspect instance FME manifest: {error}")),
    }
    Ok(game_dir)
}

fn scan_resource_packs(game_dir: &Path, manifest: &fme::Manifest) -> Result<Vec<Value>, String> {
    use std::collections::HashSet;
    let mut packs = Vec::new();
    let mut seen = HashSet::new();

    // Include declared FME resource packs even if not installed yet, so the
    // manager can show missing managed assets and their expected destinations.
    for dependency in manifest.mods.iter().filter(|item|
        fme::asset_type_for_path(&item.path) == "resource_pack") {
        seen.insert(dependency.path.to_ascii_lowercase());
        packs.push(json!({
            "name": dependency.path.rsplit('/').next().unwrap_or(&dependency.path),
            "path": dependency.path,
            "provider": match &dependency.provider {
                fme::Provider::Modrinth => "modrinth",
                fme::Provider::CurseForge => "curseforge",
                fme::Provider::Direct => "direct"
            },
            "project_id": dependency.project_id,
            "version_id": dependency.version_id,
            "managed": true,
            "enabled": dependency.enabled,
            "installed": fs::symlink_metadata(game_dir.join(&dependency.path))
                .is_ok_and(|meta| meta.is_file() && !meta.file_type().is_symlink())
        }));
    }

    let root = game_dir.join("resourcepacks");
    match fs::symlink_metadata(&root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(packs),
        Err(error) => return Err(format!("could not inspect resource packs directory: {error}")),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() =>
            return Err("resourcepacks path must be a real directory, not a symbolic link".into()),
        Ok(_) => {}
    }
    for entry in fs::read_dir(&root).map_err(|error| format!("could not read resource packs directory: {error}"))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_symlink() { continue; }
        let path = entry.path();
        let relative = format!("resourcepacks/{}", entry.file_name().to_string_lossy());
        let is_pack = if file_type.is_file() {
            path.extension().and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case("zip"))
        } else if file_type.is_dir() {
            let metadata = path.join("pack.mcmeta");
            fs::symlink_metadata(&metadata).is_ok_and(|meta|
                meta.is_file() && !meta.file_type().is_symlink())
        } else {
            false
        };
        if !is_pack || !seen.insert(relative.to_ascii_lowercase()) { continue; }
        packs.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "path": relative,
            "provider": "local",
            "managed": false,
            "enabled": null,
            "installed": true
        }));
    }
    packs.sort_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
    Ok(packs)
}

fn managed_asset_value(dependency: &fme::ModDependency, instance_id: Option<&str>) -> Value {
    let mut value = serde_json::to_value(dependency).unwrap_or_else(|_| json!({}));
    if let Some(object) = value.as_object_mut() {
        object.insert("asset_type".into(), json!(fme::asset_type_for_path(&dependency.path)));
        object.insert("name".into(), json!(dependency.path.rsplit('/').next().unwrap_or(&dependency.path)));
        if let Some(instance_id) = instance_id {
            object.insert("instance_id".into(), json!(instance_id));
        }
        object.insert("provider".into(), json!(match &dependency.provider {
            fme::Provider::Modrinth => "modrinth",
            fme::Provider::CurseForge => "curseforge",
            fme::Provider::Direct => "direct",
        }));
        object.insert("side".into(), json!(match &dependency.side {
            fme::ModSide::Both => "both",
            fme::ModSide::Client => "client",
            fme::ModSide::Server => "server",
        }));
    }
    value
}

fn inspect_instance_fme(root: &Path, instance_id: &str) -> Result<Value, String> {
    let game_dir = instance_fme_path(root, instance_id)?;
    let manifest_path = game_dir.join(fme::MANIFEST_FILE);
    let manifest_bytes = fs::read(&manifest_path).map_err(|error| error.to_string())?;
    let manifest_text = std::str::from_utf8(&manifest_bytes)
        .map_err(|_| "instance FME manifest is not UTF-8".to_owned())?;
    let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| issues.into_iter()
        .map(|issue| format!("{}: {}", issue.field, issue.message))
        .collect::<Vec<_>>().join("; "))?;
    let lock_path = game_dir.join(fme::LOCK_FILE);
    let lock = match fs::symlink_metadata(&lock_path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 16 * 1024 * 1024 => {
            return Err("instance FME lockfile must be a regular file no larger than 16 MiB".into());
        }
        Ok(_) => {
            let contents = fs::read_to_string(&lock_path).map_err(|error| error.to_string())?;
            let lock = fme::Lockfile::parse(&contents).map_err(|issues| issues.into_iter()
                .map(|issue| format!("{}: {}", issue.field, issue.message))
                .collect::<Vec<_>>().join("; "))?;
            let mut issues = lock.validate_against(&manifest, manifest_text.as_bytes());
            if issues.is_empty() { issues.extend(lock.verify_files(&game_dir)); }
            Some((lock.entries.len(), issues))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("could not inspect instance FME lockfile: {error}")),
    };
    let (locked_file_count, lock_valid, lock_issues) = match lock {
        Some((count, issues)) => (count, issues.is_empty(), issues.into_iter()
            .map(|issue| json!({"field":issue.field,"message":issue.message})).collect::<Vec<_>>()),
        None => (0, false, Vec::new()),
    };
    let managed_files = manifest.mods.iter().map(|dependency| managed_asset_value(dependency, Some(instance_id))).collect::<Vec<_>>();
    let mods = manifest.mods.iter().filter(|dependency|
        fme::asset_type_for_path(&dependency.path) == "mod")
        .map(|dependency| managed_asset_value(dependency, Some(instance_id))).collect::<Vec<_>>();
    let resource_packs = scan_resource_packs(&game_dir, &manifest)?;
    let managed_resource_packs = manifest.mods.iter()
        .filter(|dependency| fme::asset_type_for_path(&dependency.path) == "resource_pack")
        .map(|dependency| managed_asset_value(dependency, Some(instance_id)))
        .collect::<Vec<_>>();
    let resource_pack_count = resource_packs.len();
    let shader_packs = manifest.mods.iter()
        .filter(|dependency| fme::asset_type_for_path(&dependency.path) == "shader_pack")
        .map(|dependency| managed_asset_value(dependency, Some(instance_id)))
        .collect::<Vec<_>>();
    let mod_count = manifest.mods.iter().filter(|dependency|
        fme::asset_type_for_path(&dependency.path) == "mod").count();
    Ok(json!({
        "instance_id": instance_id,
        "engine": "fme",
        "manifest": manifest_text,
        "pack": manifest.pack,
        "minecraft": manifest.minecraft,
        "mods": mods,
        "managed_files": managed_files,
        "mod_count": mod_count,
        "dependency_count": manifest.mods.len(),
        "resource_packs": resource_packs,
        "managed_resource_packs": managed_resource_packs,
        "resource_pack_count": resource_pack_count,
        "shader_packs": shader_packs,
        "shader_pack_count": shader_packs.len(),
        "locked_file_count": locked_file_count,
        "lock_valid": lock_valid,
        "lock_issues": lock_issues,
        "dependency_options": manifest.mods.iter().map(|dependency| format!("{}:{}", match &dependency.provider {
            fme::Provider::Modrinth => "modrinth",
            fme::Provider::CurseForge => "curseforge",
            fme::Provider::Direct => "direct",
        }, dependency.project_id)).collect::<Vec<_>>()
    }))
}

fn is_modpack_instance(item: &Value) -> bool {
    let pack_name = item.get("pack_name").and_then(Value::as_str).unwrap_or("").trim();
    !pack_name.is_empty() && pack_name != "Custom instance"
}

fn list_instances(root: &Path) -> Result<Value, String> {
    let directory = instances_directory(root)?;
    let directory_metadata = match fs::symlink_metadata(&directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(json!({ "instances": [] }));
        }
        Err(error) => return Err(format!("could not inspect instances directory: {error}")),
    };
    if directory_metadata.file_type().is_symlink() || !directory_metadata.is_dir() {
        return Err("instances path must be a real directory, not a symbolic link".into());
    }
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(json!({ "instances": [] }));
        }
        Err(error) => return Err(format!("could not read instances directory: {error}")),
    };

    let mut instances = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }

        let metadata_path = entry.path().join("instance.json");
        let metadata_type = match fs::symlink_metadata(&metadata_path) {
            Ok(metadata) => metadata.file_type(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        };
        if !metadata_type.is_file() || metadata_type.is_symlink() {
            continue;
        }
        let metadata_info = match fs::metadata(&metadata_path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata_info.len() > MAX_INSTANCE_METADATA {
            continue;
        }

        let bytes = match fs::read(&metadata_path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let metadata: InstanceMetadata = match serde_json::from_slice(&bytes) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        let folder_name = entry.file_name().to_string_lossy().into_owned();
        if !valid_instance_name(&metadata.name) || metadata.name != folder_name {
            continue;
        }

        let game_directory = entry.path().join(".minecraft");
        let fme_manifest = game_directory.join(fme::MANIFEST_FILE);
        let fme_manifest_present = matches!(
            fs::symlink_metadata(&game_directory),
            Ok(game_meta) if !game_meta.file_type().is_symlink() && game_meta.is_dir()
        ) && matches!(
            fs::symlink_metadata(&fme_manifest),
            Ok(manifest_meta) if !manifest_meta.file_type().is_symlink() && manifest_meta.is_file()
        );
        instances.push(json!({
            "id": metadata.name,
            "name": metadata.name,
            "minecraft_version": metadata.mc_version,
            "version_id": metadata.version_id,
            "loader": metadata.loader,
            "loader_version": metadata.loader_version,
            "pack_name": metadata.pack_name,
            "pack_version": metadata.pack_version.clone(),
            "pack_summary": format!("{} {}", metadata.pack_name, metadata.pack_version).trim(),
            "project": metadata.project,
            "source_version": metadata.source_version,
            "source_provider": metadata.source_provider,
            "icon_url": metadata.icon_url,
            "modpack_engine": if fme_manifest_present { "fme" } else { "legacy" },
            "fme_manifest": fme_manifest_present
        }));
    }

    instances.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let instance_ids = instances.iter().map(|item| item["id"].clone()).collect::<Vec<_>>();
    let modpacks = instances.iter()
        .filter(|item| is_modpack_instance(item))
        .cloned()
        .collect::<Vec<_>>();
    let modpack_ids = modpacks.iter().map(|item| item["id"].clone()).collect::<Vec<_>>();
    Ok(json!({
        "instances": instances,
        "instance_ids": instance_ids,
        "modpacks": modpacks,
        "modpack_ids": modpack_ids
    }))
}

fn read_bounded_line(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if bytes.is_empty() {
                return Ok(None);
            }
            break;
        }
        let count = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |index| index + 1);
        if bytes.len().saturating_add(count) > MAX_LINE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "protocol line exceeds 1 MiB",
            ));
        }
        let has_newline = available[count - 1] == b'\n';
        bytes.extend_from_slice(&available[..count]);
        reader.consume(count);
        if has_newline {
            break;
        }
    }

    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn write_line(writer: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let root = data_root().map_err(io::Error::other)?;
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let first_line = read_bounded_line(&mut input)?.ok_or("host closed stdin before handshake")?;
    let initialize: InitializeRequest = serde_json::from_str(&first_line)?;

    if initialize.module_id != ID || initialize.module_version != VERSION {
        return Err("host requested a different module identity or version".into());
    }
    let compatible = initialize.supported_protocols.iter().any(|range| {
        range.major == PROTOCOL.major
            && range.min_minor <= PROTOCOL.minor
            && range.max_minor >= PROTOCOL.minor
    });
    if !compatible {
        return Err("host does not support protocol 1.0".into());
    }

    let stdout = io::stdout();
    let mut output = stdout.lock();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    write_line(
        &mut output,
        &InitializeResponse {
            module_id: ID.into(),
            module_version: VERSION.into(),
            protocol: PROTOCOL,
            capabilities: vec![
                "module.describe".into(),
                "fme.project.create".into(),
                "fme.provider.search".into(),
                "fme.provider.versions".into(),
                "fme.project.inspect".into(),
                "fme.server.install".into(),
                "fme.mods.add".into(),
                "fme.mods.remove".into(),
                "fme.mods.set_policy".into(),
                "fme.manifest.validate".into(),
                "fme.resolve.modrinth".into(),
                "fme.install.modrinth".into(),
                "fme.install.project".into(),
                "fme.import.mrpack".into(),
                "fme.import.packwiz".into(),
                "fme.import.curseforge".into(),
                "fme.export.mrpack".into(),
                "fme.export.curseforge".into(),
                "fme.lock.validate".into(),
                "fme.lock.verify_files".into(),
                "module.ui.describe".into(),
                "minecraft.account.status".into(),
                "minecraft.account.launch_session".into(),
                "minecraft.account.begin_login".into(),
                "minecraft.account.complete_login".into(),
                "minecraft.account.logout".into(),
                "minecraft.skin.profile".into(),
                "minecraft.skin.library.list".into(),
                "minecraft.skin.library.import_url".into(),
                "minecraft.skin.library.import_username".into(),
                "minecraft.skin.library.upload".into(),
                "minecraft.skin.upload".into(),
                "minecraft.skin.reset".into(),
                "minecraft.skin.preview_assets".into(),
                "minecraft.skin.remove_cape".into(),
                "minecraft.skin.set_cape".into(),
                "minecraft.skin.set_cape".into(),
                "minecraft.skin.remove_cape".into(),
                "minecraft.skin.preview_assets".into(),
                "minecraft.theseus.health".into(),
                "minecraft.theseus.instances.list".into(),
                "minecraft.theseus.instances.rename".into(),
                "minecraft.theseus.instances.settings.update".into(),
                "minecraft.theseus.instances.remove".into(),
                "minecraft.theseus.instances.duplicate".into(),
                "minecraft.theseus.instances.path".into(),
                "minecraft.theseus.instances.launch".into(),
                "minecraft.theseus.instances.stop".into(),
                "minecraft.theseus.processes.list".into(),
                "minecraft.theseus.processes.kill".into(),
                "minecraft.theseus.account.begin_login".into(),
                "minecraft.theseus.account.finish_login".into(),
                "minecraft.theseus.account.users".into(),
                "minecraft.theseus.account.default_user".into(),
                "minecraft.theseus.account.set_default_user".into(),
                "minecraft.theseus.account.remove_user".into(),
                "minecraft.theseus.instances.content.search".into(),
                "minecraft.theseus.instances.content.list".into(),
                "minecraft.theseus.instances.content.toggle".into(),
                "minecraft.theseus.instances.content.remove".into(),
                "minecraft.theseus.instances.content.preview_install".into(),
                "minecraft.theseus.instances.content.install".into(),
                "minecraft.theseus.instances.modpack.info".into(),
                "minecraft.theseus.modpacks.preview".into(),
                "minecraft.theseus.modpacks.install".into(),
                "minecraft.theseus.modpacks.update_existing".into(),
                "minecraft.theseus.jobs.list".into(),
                "minecraft.theseus.jobs.get".into(),
                "minecraft.theseus.jobs.cancel".into(),
                "minecraft.theseus.jobs.pause".into(),
                "minecraft.theseus.jobs.resume".into(),
                "minecraft.theseus.jobs.retry".into(),
                "minecraft.modpacks.search_modrinth".into(),
                "minecraft.versions.available".into(),
                "minecraft.loaders.available_versions".into(),
                "minecraft.studio.ui.describe".into(),
                "minecraft.studio.project.open".into(),
                "minecraft.studio.project.create".into(),
                "minecraft.studio.project.validate".into(),
                "minecraft.studio.server.inspect".into(),
                "minecraft.studio.server.export".into(),
                "minecraft.studio.project.refresh".into(),
                "minecraft.studio.project.update_metadata".into(),
                "minecraft.studio.mods.list".into(),
                "minecraft.studio.modrinth.search".into(),
                "minecraft.studio.modrinth.versions".into(),
                "minecraft.studio.modrinth.check_updates".into(),
                "minecraft.studio.modrinth.apply_update".into(),
                "minecraft.studio.modrinth.set_pin".into(),
                "minecraft.studio.modrinth.add".into(),
                "minecraft.studio.curseforge.search".into(),
                "minecraft.studio.curseforge.versions".into(),
                "minecraft.studio.curseforge.add".into(),
                "minecraft.studio.curseforge.check_updates".into(),
                "minecraft.studio.curseforge.apply_update".into(),
                "minecraft.studio.curseforge.set_pin".into(),
                "minecraft.studio.direct_url.apply_update".into(),
                "minecraft.studio.export.packwiz_archive".into(),
            ],
        },
    )?;

    while let Some(line) = read_bounded_line(&mut input)? {
        if line.trim().is_empty() {
            continue;
        }
        let request: Request = serde_json::from_str(&line)?;
        if request.protocol.major != PROTOCOL.major || request.protocol.minor != PROTOCOL.minor {
            return Err("request protocol changed after handshake".into());
        }

        let outcome = match request.method.as_str() {
            "minecraft.theseus.health" => match runtime.block_on(theseus_bridge::request(&root, "runtime.health", json!({}))) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_runtime_unavailable".into(), message }),
            },
            "minecraft.theseus.instances.launch" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                if instance_id.is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id is required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.launch", json!({"instance_id": instance_id}))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_launch_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.instances.stop" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                if instance_id.is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id is required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.stop", json!({"instance_id": instance_id}))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_stop_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.processes.list" => match runtime.block_on(theseus_bridge::request(&root, "processes.list", json!({}))) {
                Ok(value) => Outcome::Success(json!({"processes": value})),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_process_list_failed".into(), message }),
            },
            "minecraft.theseus.processes.kill" => match runtime.block_on(theseus_bridge::request(&root, "processes.kill", request.params.clone())) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_process_kill_failed".into(), message }),
            },
            "minecraft.theseus.account.begin_login" => match runtime.block_on(theseus_bridge::request(&root, "auth.begin_login", json!({}))) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_login_begin_failed".into(), message }),
            },
            "minecraft.theseus.account.finish_login" => match runtime.block_on(theseus_bridge::request(&root, "auth.finish_login", request.params.clone())) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_login_finish_failed".into(), message }),
            },
            "minecraft.theseus.account.users" => match runtime.block_on(theseus_bridge::request(&root, "auth.users", json!({}))) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_account_list_failed".into(), message }),
            },
            "minecraft.theseus.account.default_user" => match runtime.block_on(theseus_bridge::request(&root, "auth.default_user", json!({}))) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_default_account_failed".into(), message }),
            },
            "minecraft.theseus.account.set_default_user" => match runtime.block_on(theseus_bridge::request(&root, "auth.set_default_user", request.params.clone())) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_set_default_account_failed".into(), message }),
            },
            "minecraft.theseus.account.remove_user" => match runtime.block_on(theseus_bridge::request(&root, "auth.remove_user", request.params.clone())) {
                Ok(value) => Outcome::Success(value),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_remove_account_failed".into(), message }),
            },
            "minecraft.theseus.instances.rename" | "minecraft.theseus.instances.settings.update"
            | "minecraft.theseus.instances.remove" | "minecraft.theseus.instances.duplicate"
            | "minecraft.theseus.instances.path" => {
                let method = match request.method.as_str() {
                    "minecraft.theseus.instances.rename" => "instances.rename",
                    "minecraft.theseus.instances.settings.update" => "instances.settings.update",
                    "minecraft.theseus.instances.remove" => "instances.remove",
                    "minecraft.theseus.instances.duplicate" => "instances.duplicate",
                    _ => "instances.path",
                };
                match runtime.block_on(theseus_bridge::request(&root, method, request.params.clone())) {
                    Ok(value) => Outcome::Success(value),
                    Err(message) => Outcome::Error(ProtocolError { code: "theseus_instance_operation_failed".into(), message }),
                }
            },
            "minecraft.theseus.instances.list" => match runtime.block_on(theseus_bridge::request(&root, "instances.list", json!({}))) {
                Ok(value) => {
                    let all = value.as_array().cloned().unwrap_or_default();
                    let modpacks = all.into_iter().filter_map(|metadata| {
                        let link = metadata.get("link")?;
                        let is_modpack = link.get("modrinth_modpack").is_some()
                            || link.get("server_project_modpack").is_some()
                            || link.get("imported_modpack").is_some()
                            || link.get("shared_instance").is_some();
                        if !is_modpack { return None; }
                        let instance = metadata.get("instance")?;
                        let content = metadata.get("applied_content_set")?;
                        let id = instance.get("id")?.as_str()?;
                        let name = instance.get("name")?.as_str()?;
                        let game_version = content.get("game_version").and_then(Value::as_str).unwrap_or("Unknown");
                        let loader = content.get("loader").and_then(Value::as_str).unwrap_or("vanilla");
                        let loader_version = content.get("loader_version").and_then(Value::as_str).unwrap_or("");
                        let install_stage = instance.get("install_stage").cloned().unwrap_or(Value::Null);
                        Some(json!({
                            "id": id, "name": name,
                            "minecraft_version": game_version,
                            "loader": loader,
                            "loader_version": loader_version,
                            "pack_summary": format!("{game_version} · {loader} {loader_version}").trim(),
                            "install_stage": install_stage,
                            "link": link,
                            "launch_blocked": metadata.get("launch_blocked").and_then(Value::as_bool).unwrap_or(false)
                        }))
                    }).collect::<Vec<_>>();
                    let modpack_ids = modpacks.iter().filter_map(|item| item.get("id").cloned()).collect::<Vec<_>>();
                    Outcome::Success(json!({"instances": modpacks, "modpacks": modpacks, "modpack_ids": modpack_ids, "backend": "theseus"}))
                },
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_instance_list_failed".into(), message }),
            },
            "minecraft.theseus.instances.modpack.info" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                if instance_id.is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id is required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.linked_modpack_info", json!({"instance_id": instance_id}))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_modpack_update_info_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.instances.content.toggle" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                let project_path = request.params.get("project_path").and_then(Value::as_str).unwrap_or("");
                let enabled = request.params.get("enabled").and_then(Value::as_bool);
                if instance_id.is_empty() || project_path.is_empty() || enabled.is_none() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id, project_path and enabled are required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.content.toggle", json!({
                        "instance_id": instance_id, "project_path": project_path, "enabled": enabled
                    }))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_content_toggle_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.instances.content.remove" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                let project_path = request.params.get("project_path").and_then(Value::as_str).unwrap_or("");
                if instance_id.is_empty() || project_path.is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and project_path are required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.content.remove", json!({
                        "instance_id": instance_id, "project_path": project_path
                    }))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_content_remove_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.instances.content.preview_install" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                let mut install_request = request.params.get("install_request").cloned().unwrap_or(Value::Null);
                if let Some(fields) = install_request.as_object_mut() {
                    if fields.get("version_id").and_then(Value::as_str).map(str::trim).unwrap_or("").is_empty() {
                        fields.remove("version_id");
                    }
                }
                if instance_id.is_empty() || install_request.is_null()
                    || install_request.get("project_id").and_then(Value::as_str).map(str::trim).unwrap_or("").is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and a valid install_request with project_id are required".into() })
                } else if install_request.get("content_type").and_then(Value::as_str) != Some("mod") {
                    Outcome::Error(ProtocolError { code: "unsupported_content_type".into(), message: "Only Modrinth mods can be previewed for an instance through this operation".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.content.preview_install", json!({
                        "instance_id": instance_id, "install_request": install_request
                    }))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_content_preview_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.instances.content.install" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                let install_request = request.params.get("install_request").cloned().unwrap_or(Value::Null);
                if instance_id.is_empty() || install_request.is_null() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and a valid install_request with project_id are required".into() })
                } else if install_request.get("content_type").and_then(Value::as_str) != Some("mod") {
                    Outcome::Error(ProtocolError { code: "unsupported_content_type".into(), message: "Only Modrinth mods can be added to an instance through this operation".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.content.install", json!({
                        "instance_id": instance_id, "install_request": install_request
                    }))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_content_install_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.instances.content.search" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                let query = request.params.get("query").and_then(Value::as_str).unwrap_or("").trim();
                if instance_id.is_empty() || query.is_empty() || query.len() > 200 || query.chars().any(char::is_control) {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and a valid search query are required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.list", json!({}))) {
                        Ok(instances) => {
                            let selected = instances.as_array().and_then(|items| items.iter().find(|item|
                                item.get("instance").and_then(|instance| instance.get("id")).and_then(Value::as_str) == Some(instance_id)
                            ));
                            match selected {
                                Some(metadata) => {
                                    let content = metadata.get("applied_content_set");
                                    let game_version = content.and_then(|value| value.get("game_version")).and_then(Value::as_str).unwrap_or("");
                                    let loader = content.and_then(|value| value.get("loader")).and_then(Value::as_str).unwrap_or("vanilla");
                                    if game_version.is_empty() {
                                        Outcome::Error(ProtocolError { code: "instance_version_missing".into(), message: "The selected instance has no resolved Minecraft version yet".into() })
                                    } else {
                                        let mut facets = vec![vec!["project_type:mod".to_owned()], vec![format!("versions:{game_version}")]];
                                        if matches!(loader, "fabric" | "forge" | "neoforge" | "quilt") {
                                            facets.push(vec![format!("categories:{loader}")]);
                                        }
                                        let facets = serde_json::to_string(&facets).unwrap_or_else(|_| "[]".into());
                                        let result = runtime.block_on(async {
                                            reqwest::Client::builder().user_agent("Ferrum-Launcher/1.0")
                                                .timeout(std::time::Duration::from_secs(12)).build()
                                                .map_err(|error| error.to_string())?
                                                .get("https://api.modrinth.com/v2/search")
                                                .query(&[("query", query), ("facets", facets.as_str()), ("limit", "30")])
                                                .send().await.map_err(|error| format!("Could not contact Modrinth: {error}"))?
                                                .error_for_status().map_err(|error| format!("Modrinth search failed: {error}"))?
                                                .json::<Value>().await.map_err(|error| format!("Invalid Modrinth response: {error}"))
                                        });
                                        match result {
                                            Ok(body) => {
                                                let results = body.get("hits").and_then(Value::as_array).into_iter().flatten().filter_map(|hit| {
                                                    let project_id = hit.get("project_id").and_then(Value::as_str)?;
                                                    let slug = hit.get("slug").and_then(Value::as_str)?;
                                                    let title = hit.get("title").and_then(Value::as_str)?;
                                                    let latest_version = hit.get("latest_version").and_then(Value::as_str).unwrap_or("");
                                                    let versions = if latest_version.is_empty() { Vec::<String>::new() } else {
                                                        vec![latest_version.to_owned()]
                                                    };
                                                    Some(json!({
                                                        "project_id": project_id, "slug": slug, "title": title,
                                                        "description": hit.get("description").and_then(Value::as_str).unwrap_or(""),
                                                        "downloads": hit.get("downloads").and_then(Value::as_u64).unwrap_or(0),
                                                        "icon_url": hit.get("icon_url").cloned().unwrap_or(Value::Null),
                                                        "project_url": format!("https://modrinth.com/mod/{slug}"),
                                                        "versions": versions,
                                                        "default_version": latest_version
                                                    }))
                                                }).collect::<Vec<_>>();
                                                let count = results.len();
                                                Outcome::Success(json!({"results": results, "count": count, "minecraft_version": game_version, "loader": loader}))
                                            }
                                            Err(message) => Outcome::Error(ProtocolError { code: "theseus_mod_search_failed".into(), message }),
                                        }
                                    }
                                }
                                None => Outcome::Error(ProtocolError { code: "instance_not_found".into(), message: "The selected Theseus instance was not found".into() })
                            }
                        }
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_instance_list_failed".into(), message })
                    }
                }
            },
            "minecraft.theseus.instances.content.list" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                if instance_id.is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id is required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "instances.content.list", json!({"instance_id": instance_id}))) {
                        Ok(value) => Outcome::Success(json!({"items": value, "backend": "theseus"})),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_content_list_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.modpacks.preview" => {
                let location = request.params.get("location").cloned().unwrap_or(Value::Null);
                match runtime.block_on(theseus_bridge::request(&root, "packs.preview", json!({"location": location}))) {
                    Ok(value) => Outcome::Success(value),
                    Err(message) => Outcome::Error(ProtocolError { code: "theseus_modpack_preview_failed".into(), message }),
                }
            },
            "minecraft.theseus.modpacks.update_existing" => {
                let instance_id = request.params.get("instance_id").and_then(Value::as_str).unwrap_or("");
                let location = request.params.get("location").cloned().unwrap_or(Value::Null);
                let post_install_edit = request.params.get("post_install_edit").cloned().unwrap_or(Value::Null);
                if instance_id.is_empty() {
                    Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id is required".into() })
                } else {
                    match runtime.block_on(theseus_bridge::request(&root, "packs.update_existing", json!({
                        "instance_id": instance_id,
                        "location": location,
                        "post_install_edit": post_install_edit
                    }))) {
                        Ok(value) => Outcome::Success(value),
                        Err(message) => Outcome::Error(ProtocolError { code: "theseus_modpack_update_failed".into(), message }),
                    }
                }
            },
            "minecraft.theseus.modpacks.install" => {
                let location = request.params.get("location").cloned().unwrap_or(Value::Null);
                let post_install_edit = request.params.get("post_install_edit").cloned().unwrap_or(Value::Null);
                match runtime.block_on(theseus_bridge::request(&root, "packs.install_modrinth", json!({
                    "location": location,
                    "post_install_edit": post_install_edit
                }))) {
                    Ok(value) => Outcome::Success(value),
                    Err(message) => Outcome::Error(ProtocolError { code: "theseus_modpack_install_failed".into(), message }),
                }
            },
            "minecraft.theseus.jobs.list" => match runtime.block_on(theseus_bridge::request(&root, "jobs.list", request.params.clone())) {
                Ok(value) => Outcome::Success(json!({"jobs": value})),
                Err(message) => Outcome::Error(ProtocolError { code: "theseus_jobs_list_failed".into(), message }),
            },
            "minecraft.theseus.jobs.get" | "minecraft.theseus.jobs.cancel"
            | "minecraft.theseus.jobs.pause" | "minecraft.theseus.jobs.resume"
            | "minecraft.theseus.jobs.retry" => {
                let method = match request.method.as_str() {
                    "minecraft.theseus.jobs.get" => "jobs.get",
                    "minecraft.theseus.jobs.cancel" => "jobs.cancel",
                    "minecraft.theseus.jobs.pause" => "jobs.pause",
                    "minecraft.theseus.jobs.resume" => "jobs.resume",
                    _ => "jobs.retry",
                };
                match runtime.block_on(theseus_bridge::request(&root, method, request.params.clone())) {
                    Ok(value) => Outcome::Success(value),
                    Err(message) => Outcome::Error(ProtocolError { code: "theseus_job_operation_failed".into(), message }),
                }
            },
            
            "fme.project.create" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let name = request.params.get("name").and_then(Value::as_str);
                let minecraft = request.params.get("minecraft_version").and_then(Value::as_str);
                let loader = request.params.get("loader").and_then(Value::as_str).unwrap_or("neoforge");
                let loader_version = request.params.get("loader_version").and_then(Value::as_str);
                let author = request.params.get("author").and_then(Value::as_str);
                match (path, name, minecraft) {
                    (Some(path), Some(name), Some(minecraft)) => match create_fme_project(
                        Path::new(path), name, minecraft, loader, loader_version, author
                    ) {
                        Ok(manifest) => Outcome::Success(json!({"created":true,"engine":"fme","manifest":manifest,"manifest_file":fme::MANIFEST_FILE})),
                        Err(message) => Outcome::Error(ProtocolError { code:"fme_project_create_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path, name and minecraft_version are required".into() }),
                }
            },
            "fme.project.inspect" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) if path.trim().is_empty() || matches!(path.trim(), "." | "./") => {
                        Outcome::Success(json!({
                            "engine":"fme",
                            "project_selected":false,
                            "message":"Choose an FME project folder or create a new project to inspect it.",
                            "mods":[],
                            "managed_files":[],
                            "resource_packs":[],
                            "managed_resource_packs":[],
                            "resource_pack_count":0,
                            "shader_packs":[],
                            "shader_pack_count":0,
                            "mod_count":0,
                            "dependency_count":0,
                            "lock_present":false,
                            "lock_valid":false
                        }))
                    }
                    Some(path) => {
                        let root = Path::new(path);
                        let result = (|| -> Result<Value, String> {
                            let meta = fs::symlink_metadata(root).map_err(|e| {
                                if e.kind() == io::ErrorKind::NotFound {
                                    format!("FME project directory does not exist: {}. Create a project or select an existing project folder.", root.display())
                                } else {
                                    format!("could not inspect FME project directory: {e}")
                                }
                            })?;
                            if meta.file_type().is_symlink() || !meta.is_dir() { return Err("FME project path must be a real directory".into()); }
                            let manifest_path = root.join(fme::MANIFEST_FILE);
                            let bytes = fs::read(&manifest_path).map_err(|e| {
                                if e.kind() == io::ErrorKind::NotFound {
                                    format!("No FME manifest was found in {}. Select a folder containing {} or create a new FME project.", root.display(), fme::MANIFEST_FILE)
                                } else {
                                    format!("could not read FME manifest: {e}")
                                }
                            })?;
                            let contents = std::str::from_utf8(&bytes).map_err(|_| "FME manifest is not UTF-8".to_owned())?;
                            let manifest = fme::Manifest::parse(contents).map_err(|issues| issues.into_iter()
                                .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                            let lock_path = root.join(fme::LOCK_FILE);
                            let lock_valid = match fs::symlink_metadata(&lock_path) {
                                Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 16 * 1024 * 1024 => false,
                                Ok(_) => fs::read_to_string(&lock_path).ok().and_then(|text| fme::Lockfile::parse(&text).ok())
                                    .is_some_and(|lock| lock.validate_against(&manifest, &bytes).is_empty() && lock.verify_files(root).is_empty()),
                                Err(_) => false,
                            };
                            let dependencies = manifest.mods.iter().map(|dependency| managed_asset_value(dependency, None)).collect::<Vec<_>>();
                            let mods = manifest.mods.iter().filter(|dependency| fme::asset_type_for_path(&dependency.path) == "mod").map(|dependency| managed_asset_value(dependency, None)).collect::<Vec<_>>();
                            let mod_count = mods.len();
                            let resource_packs = scan_resource_packs(root, &manifest)?;
                            let managed_resource_packs = manifest.mods.iter().filter(|dependency|
                                fme::asset_type_for_path(&dependency.path) == "resource_pack")
                                .map(|dependency| managed_asset_value(dependency, None)).collect::<Vec<_>>();
                            let resource_pack_count = resource_packs.len();
                            let shader_packs = manifest.mods.iter().filter(|dependency| fme::asset_type_for_path(&dependency.path) == "shader_pack").map(|dependency| managed_asset_value(dependency, None)).collect::<Vec<_>>();
                            let shader_pack_count = shader_packs.len();
                            Ok(json!({"engine":"fme","manifest":contents,"pack":manifest.pack,"minecraft":manifest.minecraft,"mods":mods,"managed_files":dependencies,"mod_count":mod_count,"dependency_count":manifest.mods.len(),"resource_packs":resource_packs,"managed_resource_packs":managed_resource_packs,"resource_pack_count":resource_pack_count,"shader_packs":shader_packs,"shader_pack_count":shader_pack_count,"dependency_options":manifest.mods.iter().map(|dependency| { let provider = match &dependency.provider { fme::Provider::Modrinth => "modrinth", fme::Provider::CurseForge => "curseforge", fme::Provider::Direct => "direct" }; format!("{provider}:{}", dependency.project_id) }).collect::<Vec<_>>(),"lock_valid":lock_valid,"lock_present":lock_path.is_file()}))
                        })();
                        match result {
                            Ok(value) => Outcome::Success(value),
                            Err(message) => Outcome::Error(ProtocolError { code:"fme_project_inspect_failed".into(), message }),
                        }
                    }
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path is required".into() }),
                }
            },
            "fme.provider.search" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str).unwrap_or("modrinth");
                let query = request.params.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).clamp(1, 50) as u32;
                let result = (|| -> Result<Vec<Value>, String> {
                    let path = path.ok_or_else(|| "project_path is required".to_owned())?;
                    let root = Path::new(path);
                    let meta = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
                    if meta.file_type().is_symlink() || !meta.is_dir() { return Err("FME project path must be a real directory".into()); }
                    let contents = fs::read_to_string(root.join(fme::MANIFEST_FILE)).map_err(|e| format!("could not read FME manifest: {e}"))?;
                    let manifest = fme::Manifest::parse(&contents).map_err(|issues| issues.into_iter().map(|issue| format!("{}: {}",issue.field,issue.message)).collect::<Vec<_>>().join("; "))?;
                    match provider {
                        "modrinth" => runtime.block_on(fme_resolver::search_modrinth_projects(query, &manifest, limit)).map_err(|e|e.to_string()),
                        "curseforge" => {
                            let key = auth::curseforge_api_key().map_err(|e| format!("CurseForge API key is required: {e}"))?;
                            runtime.block_on(fme_resolver::search_curseforge_projects(query, &manifest, &key, limit)).map_err(|e|e.to_string())
                        },
                        _ => Err("provider must be modrinth or curseforge".into())
                    }
                })();
                match result {
                    Ok(results) => Outcome::Success(json!({"provider":provider,"results":results})),
                    Err(message) => Outcome::Error(ProtocolError { code:"fme_provider_search_failed".into(), message }),
                }
            },
            "fme.provider.versions" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str).unwrap_or("modrinth");
                let project_id = request.params.get("project_id").and_then(Value::as_str).unwrap_or("");
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(30).clamp(1, 100) as u32;
                let result = (|| -> Result<Vec<Value>, String> {
                    let path = path.ok_or_else(|| "project_path is required".to_owned())?;
                    let root = Path::new(path);
                    let meta = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
                    if meta.file_type().is_symlink() || !meta.is_dir() { return Err("FME project path must be a real directory".into()); }
                    let contents = fs::read_to_string(root.join(fme::MANIFEST_FILE)).map_err(|e| format!("could not read FME manifest: {e}"))?;
                    let manifest = fme::Manifest::parse(&contents).map_err(|issues| issues.into_iter().map(|issue| format!("{}: {}",issue.field,issue.message)).collect::<Vec<_>>().join("; "))?;
                    match provider {
                        "modrinth" => runtime.block_on(fme_resolver::list_modrinth_project_versions(project_id, &manifest, limit)).map_err(|e|e.to_string()),
                        "curseforge" => {
                            let key = auth::curseforge_api_key().map_err(|e| format!("CurseForge API key is required: {e}"))?;
                            runtime.block_on(fme_resolver::list_curseforge_project_versions(project_id, &manifest, &key, limit)).map_err(|e|e.to_string())
                        },
                        _ => Err("provider must be modrinth or curseforge".into())
                    }
                })();
                match result {
                    Ok(versions) => Outcome::Success(json!({"provider":provider,"project_id":project_id,"versions":versions})),
                    Err(message) => Outcome::Error(ProtocolError { code:"fme_provider_versions_failed".into(), message }),
                }
            },
            "fme.mods.add" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let version_id = request.params.get("version_id").and_then(Value::as_str);
                let destination = request.params.get("path").and_then(Value::as_str);
                let side = request.params.get("side").and_then(Value::as_str).unwrap_or("both");
                let required = request.params.get("required").and_then(Value::as_bool).unwrap_or(true);
                match (path, provider, project_id, version_id, destination) {
                    (Some(path), Some(provider), Some(project_id), Some(version_id), Some(destination)) => {
                        let result = mutate_fme_project(Path::new(path), |manifest| {
                            let provider = match provider {
                                "modrinth" => fme::Provider::Modrinth,
                                "curseforge" => fme::Provider::CurseForge,
                                "direct" => fme::Provider::Direct,
                                _ => return Err("provider must be modrinth, curseforge or direct".into()),
                            };
                            let side = match side {
                                "both" => fme::ModSide::Both,
                                "client" => fme::ModSide::Client,
                                "server" => fme::ModSide::Server,
                                _ => return Err("side must be both, client or server".into()),
                            };
                            manifest.mods.push(fme::ModDependency {
                                enabled:true, provider, project_id:project_id.trim().to_owned(), version_id:version_id.trim().to_owned(),
                                path:destination.trim().to_owned(), direct_url:None, expected_size:None, expected_hashes:Default::default(), side, required, pinned:false
                            });
                            Ok(())
                        });
                        match result {
                            Ok(manifest) => Outcome::Success(json!({"added":true,"engine":"fme","mod_count":manifest.mods.len(),"mods":manifest.mods})),
                            Err(message) => Outcome::Error(ProtocolError { code:"fme_mod_add_failed".into(), message }),
                        }
                    }
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path, provider, project_id, version_id and path are required".into() }),
                }
            },
            "fme.mods.remove" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                match (path, provider, project_id) {
                    (Some(path), Some(provider), Some(project_id)) => {
                        let result = mutate_fme_project(Path::new(path), |manifest| {
                            let before = manifest.mods.len();
                            manifest.mods.retain(|dependency| {
                                let provider_matches = match (&dependency.provider, provider) {
                                    (fme::Provider::Modrinth,"modrinth") => true,
                                    (fme::Provider::CurseForge,"curseforge") => true,
                                    (fme::Provider::Direct,"direct") => true,
                                    _ => false,
                                };
                                !(provider_matches && dependency.project_id == project_id)
                            });
                            if before == manifest.mods.len() { return Err("no matching managed mod was found".into()); }
                            Ok(())
                        });
                        match result {
                            Ok(manifest) => Outcome::Success(json!({"removed":true,"mod_count":manifest.mods.len(),"mods":manifest.mods,"note":"The old artifact is now unmanaged and was left on disk. Reinstall or clean it up separately."})),
                            Err(message) => Outcome::Error(ProtocolError { code:"fme_mod_remove_failed".into(), message }),
                        }
                    }
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path, provider and project_id are required".into() }),
                }
            },
            "fme.mods.set_policy" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let dependency_key = request.params.get("dependency").and_then(Value::as_str);
                let (selected_provider, selected_project_id) = dependency_key
                    .and_then(|value| value.split_once(':'))
                    .map(|(provider, project_id)| (Some(provider), Some(project_id)))
                    .unwrap_or((None, None));
                let provider = request.params.get("provider").and_then(Value::as_str).or(selected_provider);
                let project_id = request.params.get("project_id").and_then(Value::as_str).or(selected_project_id);
                let pinned = request.params.get("pinned").and_then(Value::as_bool);
                let required = request.params.get("required").and_then(Value::as_bool);
                match (path, provider, project_id) {
                    (Some(path), Some(provider), Some(project_id)) if pinned.is_some() || required.is_some() => {
                        let result = mutate_fme_project(Path::new(path), |manifest| {
                            let mut found = false;
                            for dependency in &mut manifest.mods {
                                let matches = match (&dependency.provider, provider) {
                                    (fme::Provider::Modrinth,"modrinth") => true,
                                    (fme::Provider::CurseForge,"curseforge") => true,
                                    (fme::Provider::Direct,"direct") => true,
                                    _ => false,
                                } && dependency.project_id == project_id;
                                if matches {
                                    found = true;
                                    if let Some(value) = pinned { dependency.pinned = value; }
                                    if let Some(value) = required { dependency.required = value; }
                                }
                            }
                            if !found { return Err("no matching managed mod was found".into()); }
                            Ok(())
                        });
                        match result {
                            Ok(manifest) => Outcome::Success(json!({"updated":true,"mods":manifest.mods,"note":"Manifest changed; the previous lockfile was invalidated. Resolve and install the project again."})),
                            Err(message) => Outcome::Error(ProtocolError { code:"fme_mod_policy_failed".into(), message }),
                        }
                    }
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path, a dependency selection (or provider and project_id), and at least one of pinned or required are required".into() }),
                }
            },
            "fme.manifest.validate" => {
                match request.params.get("contents").and_then(Value::as_str) {
                    Some(contents) => match fme::Manifest::parse(contents) {
                        Ok(manifest) => Outcome::Success(json!({
                            "valid": true,
                            "schema": manifest.schema,
                            "pack": manifest.pack,
                            "minecraft": manifest.minecraft,
                            "mod_count": manifest.mods.len(),
                            "manifest_file": fme::MANIFEST_FILE
                        })),
                        Err(issues) => Outcome::Success(json!({
                            "valid": false,
                            "issues": issues.into_iter().map(|issue| json!({
                                "field": issue.field,
                                "message": issue.message
                            })).collect::<Vec<_>>()
                        })),
                    },
                    None => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "contents must be a TOML string".into(),
                    }),
                }
            }
            "fme.export.mrpack" => {
                let project_path = request.params.get("project_path").and_then(Value::as_str);
                let destination_path = request.params.get("destination_path").and_then(Value::as_str);
                match (project_path, destination_path) {
                    (Some(project_path), Some(destination_path)) => match fme_archive::export_mrpack(
                        Path::new(project_path), Path::new(destination_path)
                    ) {
                        Ok(summary) => Outcome::Success(json!(summary)),
                        Err(message) => Outcome::Error(ProtocolError { code: "fme_mrpack_export_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "project_path and destination_path must be strings".into() }),
                }
            }
            "fme.export.curseforge" => {
                let project_path = request.params.get("project_path").and_then(Value::as_str);
                let destination_path = request.params.get("destination_path").and_then(Value::as_str);
                match (project_path, destination_path) {
                    (Some(project_path), Some(destination_path)) => match fme_archive::export_curseforge(
                        Path::new(project_path), Path::new(destination_path)
                    ) {
                        Ok(summary) => Outcome::Success(json!(summary)),
                        Err(message) => Outcome::Error(ProtocolError { code: "fme_curseforge_export_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "project_path and destination_path must be strings".into() }),
                }
            }
            "fme.import.packwiz" => {
                let source_path = request.params.get("source_path").and_then(Value::as_str);
                let project_path = request.params.get("project_path").and_then(Value::as_str);
                match (source_path, project_path) {
                    (Some(source), Some(project)) => match packwiz_fme::import(Path::new(source), Path::new(project)) {
                        Ok(summary) => Outcome::Success(json!(summary)),
                        Err(message) => Outcome::Error(ProtocolError { code: "fme_packwiz_import_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "source_path and project_path must be strings".into() }),
                }
            }
            "fme.import.curseforge" => {
                let archive_path = request.params.get("archive_path").and_then(Value::as_str);
                let project_path = request.params.get("project_path").and_then(Value::as_str);
                match (archive_path, project_path) {
                    (Some(archive_path), Some(project_path)) => {
                        let api_key = auth::curseforge_api_key().ok();
                        match runtime.block_on(fme_archive::import_curseforge(
                            Path::new(archive_path), Path::new(project_path), api_key.as_deref()
                        )) {
                            Ok(summary) => Outcome::Success(json!(summary)),
                            Err(message) => Outcome::Error(ProtocolError {
                                code: "fme_curseforge_import_failed".into(),
                                message,
                            }),
                        }
                    }
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "archive_path and project_path must be strings".into(),
                    }),
                }
            }
            "fme.import.mrpack" => {
                let archive_path = request.params.get("archive_path").and_then(Value::as_str);
                let project_path = request.params.get("project_path").and_then(Value::as_str);
                match (archive_path, project_path) {
                    (Some(archive_path), Some(project_path)) => {
                        match runtime.block_on(fme_archive::import_mrpack(
                            Path::new(archive_path), Path::new(project_path)
                        )) {
                            Ok(summary) => Outcome::Success(json!(summary)),
                            Err(message) => Outcome::Error(ProtocolError {
                                code: "fme_mrpack_import_failed".into(),
                                message,
                            }),
                        }
                    }
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "archive_path and project_path must be strings".into(),
                    }),
                }
            }
            "fme.resolve.modrinth" => {
                match request.params.get("manifest_contents").and_then(Value::as_str) {
                    Some(contents) => match fme::Manifest::parse(contents) {
                        Ok(manifest) => match runtime.block_on(fme_resolver::resolve_manifest_with_dependencies_and_key(&manifest, auth::curseforge_api_key().ok().as_deref())) {
                            Ok((expanded_manifest, resolution)) => match toml::to_string_pretty(&expanded_manifest) {
                                Ok(expanded_contents) => Outcome::Success(json!({
                                    "resolved": true,
                                    "resolution": resolution,
                                    "expanded_manifest": expanded_contents,
                                    "dependencies_added": expanded_manifest.mods.len().saturating_sub(manifest.mods.len()),
                                    "note": "Required dependencies are resolved to exact provider versions and included in the expanded native manifest."
                                })),
                                Err(error) => Outcome::Error(ProtocolError {
                                    code: "fme_manifest_serialization_failed".into(),
                                    message: error.to_string(),
                                }),
                            },
                            Err(error) => Outcome::Error(ProtocolError {
                                code: "fme_resolution_failed".into(),
                                message: error.to_string(),
                            }),
                        },
                        Err(issues) => Outcome::Error(ProtocolError {
                            code: "invalid_manifest".into(),
                            message: issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("\\n"),
                        }),
                    },
                    None => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "manifest_contents must be a TOML string".into(),
                    }),
                }
            }
            "fme.install.project" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(project_path) => {
                        let root = Path::new(project_path);
                        let manifest_path = root.join(fme::MANIFEST_FILE);
                        let result = (|| -> Result<Value, String> {
                            let root_meta = fs::symlink_metadata(root).map_err(|e| format!("could not inspect FME project: {e}"))?;
                            if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
                                return Err("FME project path must be a real directory".into());
                            }
                            let original_bytes = fs::read(&manifest_path)
                                .map_err(|e| format!("could not read FME manifest: {e}"))?;
                            let original_text = std::str::from_utf8(&original_bytes)
                                .map_err(|_| "FME manifest is not valid UTF-8".to_owned())?;
                            let manifest = fme::Manifest::parse(original_text).map_err(|issues|
                                issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; ")
                            )?;
                            let lock_path = root.join(fme::LOCK_FILE);
                            match fs::symlink_metadata(&lock_path) {
                                Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 16 * 1024 * 1024 => {
                                    return Err("existing FME lockfile is not a safe regular file".into());
                                }
                                Ok(_) => {
                                    let lock_text = fs::read_to_string(&lock_path).map_err(|e| e.to_string())?;
                                    let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| issues.into_iter()
                                        .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                                    let mut issues = lock.validate_against(&manifest, &original_bytes);
                                    if issues.is_empty() { issues.extend(lock.verify_files(root)); }
                                    if !issues.is_empty() {
                                        return Err(format!("existing FME lockfile is invalid: {}", issues.into_iter()
                                            .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; ")));
                                    }
                                    return Ok(json!({
                                        "installed":true,
                                        "already_installed":true,
                                        "verified_file_count":lock.entries.len(),
                                        "lockfile":lock_text,
                                        "manifest":original_text,
                                        "notices":[]
                                    }));
                                }
                                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                                Err(error) => return Err(format!("could not inspect FME lockfile: {error}")),
                            }
                            let api_key = auth::curseforge_api_key().ok();
                            let (expanded_manifest, resolution) = runtime.block_on(
                                fme_resolver::resolve_manifest_with_dependencies_and_key(&manifest, api_key.as_deref())
                            ).map_err(|e| e.to_string())?;
                            let expanded_text = toml::to_string_pretty(&expanded_manifest)
                                .map_err(|e| format!("could not serialize resolved FME manifest: {e}"))?;
                            if expanded_manifest != manifest {
                                write_fme_manifest_atomic(&manifest_path, expanded_text.as_bytes())?;
                            }
                            let manifest_bytes = fs::read(&manifest_path).map_err(|e| e.to_string())?;
                            let lock = runtime.block_on(fme_resolver::download_and_lock(
                                &expanded_manifest, &manifest_bytes, &resolution, root
                            )).map_err(|e| e.to_string())?;
                            Ok(json!({
                                "installed": true,
                                "verified_file_count": lock.entries.len(),
                                "lockfile": lock.to_toml().unwrap_or_default(),
                                "manifest": expanded_text,
                                "notices": resolution.notices
                            }))
                        })();
                        match result {
                            Ok(value) => Outcome::Success(value),
                            Err(message) => Outcome::Error(ProtocolError { code: "fme_project_install_failed".into(), message }),
                        }
                    }
                    None => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "project_path must be a string".into(),
                    }),
                }
            }
            "fme.install.modrinth" => {
                let manifest_contents = request.params.get("manifest_contents").and_then(Value::as_str);
                let instance_path = request.params.get("instance_path").and_then(Value::as_str);
                match (manifest_contents, instance_path) {
                    (Some(contents), Some(instance_path)) => match fme::Manifest::parse(contents) {
                        Ok(manifest) => {
                            let expanded = runtime.block_on(fme_resolver::resolve_manifest_with_dependencies(&manifest));
                            match expanded {
                                Ok((expanded_manifest, resolution)) => {
                                    let expanded_contents = toml::to_string_pretty(&expanded_manifest)
                                        .map_err(|error| format!("could not serialize expanded FME manifest: {error}"));
                                    match expanded_contents {
                                        Ok(expanded_contents) => match runtime.block_on(fme_resolver::download_and_lock(
                                            &expanded_manifest, expanded_contents.as_bytes(), &resolution, Path::new(instance_path)
                                        )) {
                                            Ok(lock) => Outcome::Success(json!({
                                                "installed": true,
                                                "verified_file_count": lock.entries.len(),
                                                "lockfile": lock.to_toml().unwrap_or_default(),
                                                "expanded_manifest": expanded_contents,
                                                "dependencies_added": expanded_manifest.mods.len().saturating_sub(manifest.mods.len()),
                                                "notices": resolution.notices
                                            })),
                                            Err(error) => Outcome::Error(ProtocolError {
                                                code: "fme_install_failed".into(),
                                                message: error.to_string(),
                                            }),
                                        },
                                        Err(message) => Outcome::Error(ProtocolError {
                                            code: "fme_manifest_serialization_failed".into(),
                                            message,
                                        }),
                                    }
                                }
                                Err(error) => Outcome::Error(ProtocolError {
                                    code: "fme_resolution_failed".into(),
                                    message: error.to_string(),
                                }),
                            }
                        }
                        Err(issues) => Outcome::Error(ProtocolError {
                            code: "invalid_manifest".into(),
                            message: issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("\\n"),
                        }),
                    },
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "manifest_contents and instance_path are required".into(),
                    }),
                }
            }
            "fme.lock.validate" => {
                let manifest_contents = request.params.get("manifest_contents").and_then(Value::as_str);
                let lock_contents = request.params.get("lock_contents").and_then(Value::as_str);
                match (manifest_contents, lock_contents) {
                    (Some(manifest_contents), Some(lock_contents)) => {
                        let manifest = fme::Manifest::parse(manifest_contents);
                        let lock = fme::Lockfile::parse(lock_contents);
                        match (manifest, lock) {
                            (Ok(manifest), Ok(lock)) => {
                                let issues = lock.validate_against(&manifest, manifest_contents.as_bytes());
                                Outcome::Success(json!({
                                    "valid": issues.is_empty(),
                                    "locked_file_count": lock.entries.len(),
                                    "manifest_sha256": lock.manifest_sha256,
                                    "issues": issues.into_iter().map(|issue| json!({
                                        "field": issue.field,
                                        "message": issue.message
                                    })).collect::<Vec<_>>()
                                }))
                            }
                            (manifest, lock) => {
                                let mut issues = Vec::new();
                                if let Err(items) = manifest {
                                    issues.extend(items.into_iter().map(|issue| json!({"field":issue.field,"message":issue.message})));
                                }
                                if let Err(items) = lock {
                                    issues.extend(items.into_iter().map(|issue| json!({"field":issue.field,"message":issue.message})));
                                }
                                Outcome::Success(json!({"valid":false,"issues":issues}))
                            }
                        }
                    }
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "manifest_contents and lock_contents must both be TOML strings".into(),
                    }),
                }
            }
            "fme.lock.verify_files" => {
                let lock_contents = request.params.get("lock_contents").and_then(Value::as_str);
                let instance_path = request.params.get("instance_path").and_then(Value::as_str);
                match (lock_contents, instance_path) {
                    (Some(lock_contents), Some(instance_path)) => match fme::Lockfile::parse(lock_contents) {
                        Ok(lock) => {
                            let issues = lock.verify_files(Path::new(instance_path));
                            Outcome::Success(json!({
                                "valid": issues.is_empty(),
                                "verified_file_count": if issues.is_empty() { lock.entries.len() } else { 0 },
                                "issues": issues.into_iter().map(|issue| json!({
                                    "field": issue.field,
                                    "message": issue.message
                                })).collect::<Vec<_>>()
                            }))
                        }
                        Err(issues) => Outcome::Success(json!({
                            "valid": false,
                            "issues": issues.into_iter().map(|issue| json!({
                                "field": issue.field,
                                "message": issue.message
                            })).collect::<Vec<_>>()
                        })),
                    },
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "lock_contents and instance_path are required".into(),
                    }),
                }
            }
            
            "minecraft.settings.preferences.get" => match read_preferences(&root) { Ok(v) => Outcome::Success(v), Err(message) => Outcome::Error(ProtocolError { code: "preferences_read_failed".into(), message }) },
            "minecraft.settings.preferences.update" => match update_preferences(&root, &request.params) { Ok(v) => Outcome::Success(v), Err(message) => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message }) },
            "minecraft.instances.settings.get" => {
                match request.params.get("instance_id").and_then(Value::as_str) {
                    Some(name) => match get_instance_settings(&root, name) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError {
                            code: if message == "instance does not exist" { "not_found" } else { "invalid_argument" }.into(),
                            message,
                        }),
                    },
                    None => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id must be a string".into() }),
                }
            }
            "minecraft.instances.settings.update" => {
                let name = request.params.get("instance_id").and_then(Value::as_str);
                let settings = match (name, request.params.get("patch")) {
                    (Some(name), Some(patch)) => patched_settings(&root, name, patch).map(Some),
                    _ => Ok(request.params.get("settings").cloned()),
                };
                match (name, settings) {
                    (_, Err(message)) => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message }),
                    (Some(name), Ok(Some(settings))) => match update_instance_settings(&root, name, &settings) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError {
                            code: if message == "instance does not exist" { "not_found" } else { "invalid_argument" }.into(),
                            message,
                        }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and settings are required".into() }),
                }
            },

            "module.ui.describe" | "minecraft.studio.ui.describe" => {
                let (featured_nodes, minecraft_versions, installed_pack_nodes) = runtime.block_on(ui_data(&root));
                Outcome::Success(ui::describe(ID, featured_nodes, minecraft_versions, installed_pack_nodes))
            },
            "minecraft.studio.project.import_mrpack" => {
                let archive = request.params.get("archive_path").and_then(Value::as_str);
                let project = request.params.get("project_path").and_then(Value::as_str);
                match (archive, project) {
                    (Some(archive), Some(project)) => match packwiz_import::import_as_packwiz(Path::new(archive), Path::new(project)) {
                        Ok(summary) => Outcome::Success(json!({
                            "name": summary.name,
                            "version": summary.version_id,
                            "minecraft_version": summary.minecraft_version,
                            "loader": summary.loader,
                            "loader_version": summary.loader_version,
                            "mod_count": summary.distributable_files,
                            "override_files": summary.override_files,
                            "project_path": project,
                            "message": "Imported MRPACK as an editable Packwiz project. Mod files remain source-linked and will download when a Packwiz client installs the project."
                        })),
                        Err(message) => Outcome::Error(ProtocolError { code: "mrpack_import_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "archive_path and project_path must be strings".into(),
                    }),
                }
            },
            "minecraft.studio.project.open" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) => match packwiz::open(Path::new(path)) {
                        Ok(pack) => {
                            let (loader, loader_version) = [
                                ("neoforge", pack.versions.neoforge),
                                ("fabric", pack.versions.fabric),
                                ("forge", pack.versions.forge),
                                ("quilt", pack.versions.quilt),
                                ("liteloader", pack.versions.liteloader),
                            ].into_iter().find_map(|(name, version)| version.map(|v| (name.to_string(), v))).unwrap_or_default();
                            let count = packwiz::validate(Path::new(path)).unwrap_or(0);
                            Outcome::Success(json!({
                                "name": pack.name, "pack_format": pack.pack_format,
                                "minecraft_version": pack.versions.minecraft,
                                "loader": if loader.is_empty() { None } else { Some(loader) },
                                "loader_version": if loader_version.is_empty() { None } else { Some(loader_version) },
                                "author": pack.author, "description": pack.description,
                                "version": pack.version, "mod_count": count
                            }))
                        },
                        Err(error) => Outcome::Error(ProtocolError { code: "invalid_project".into(), message: format!("{error:#}") }),
                    },
                    None => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "project_path must be a string".into() }),
                }
            },
            "minecraft.studio.project.create" => {
                let path=request.params.get("project_path").and_then(Value::as_str);
                let name=request.params.get("name").and_then(Value::as_str);
                let mc=request.params.get("minecraft_version").and_then(Value::as_str);
                let loader=request.params.get("loader").and_then(Value::as_str);
                let loader_version=request.params.get("loader_version").and_then(Value::as_str);
                let author=request.params.get("author").and_then(Value::as_str);
                match (path,name,mc) {
                    (Some(path),Some(name),Some(mc)) => match packwiz::create(Path::new(path),name,mc,loader.zip(loader_version),author) {
                        Ok(()) => match packwiz::open(Path::new(path)) {
                            Ok(pack) => {
                                let (loader, loader_version) = [
                                    ("neoforge", pack.versions.neoforge),
                                    ("fabric", pack.versions.fabric),
                                    ("forge", pack.versions.forge),
                                    ("quilt", pack.versions.quilt),
                                    ("liteloader", pack.versions.liteloader),
                                ].into_iter().find_map(|(name, version)| version.map(|v| (name.to_string(), v))).unwrap_or_default();
                                Outcome::Success(json!({
                                    "name":pack.name,"pack_format":pack.pack_format,
                                    "minecraft_version":pack.versions.minecraft,
                                    "loader":if loader.is_empty(){None}else{Some(loader)},
                                    "loader_version":if loader_version.is_empty(){None}else{Some(loader_version)},
                                    "author":pack.author,"description":pack.description,
                                    "version":pack.version,"mod_count":0
                                }))
                            },
                            Err(error) => Outcome::Error(ProtocolError { code:"project_create_failed".into(),message:format!("{error:#}") }),
                        },
                        Err(error) => Outcome::Error(ProtocolError { code:"project_create_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, name and minecraft_version are required".into() }),
                }
            },
            "minecraft.studio.project.update_metadata" => {
                let path=request.params.get("project_path").and_then(Value::as_str);
                let name=request.params.get("name").and_then(Value::as_str);
                let mc=request.params.get("minecraft_version").and_then(Value::as_str);
                let loader=request.params.get("loader").and_then(Value::as_str);
                let loader_version=request.params.get("loader_version").and_then(Value::as_str);
                let author=request.params.get("author").and_then(Value::as_str);
                let description=request.params.get("description").and_then(Value::as_str);
                let version=request.params.get("version").and_then(Value::as_str);
                match (path,name,mc) {
                    (Some(path),Some(name),Some(mc)) => {
                        let loader_pair=match (loader,loader_version) {
                            (None,None)=>Ok(None),
                            (Some(kind),Some(ver))=>Ok(Some((kind,ver))),
                            _=>Err("loader and loader_version must both be supplied or both be null".to_owned()),
                        };
                        match loader_pair {
                            Ok(loader_pair)=>match packwiz::update_metadata(Path::new(path),name,mc,loader_pair,author,description,version) {
                                Ok(())=>match packwiz::open(Path::new(path)) {
                                    Ok(pack)=>{
                                        let (loader,loader_version)=[
                                            ("fabric",pack.versions.fabric),("quilt",pack.versions.quilt),
                                            ("forge",pack.versions.forge),("neoforge",pack.versions.neoforge),
                                            ("liteloader",pack.versions.liteloader),
                                        ].into_iter().find_map(|(kind,value)|value.map(|v|(kind.to_owned(),v))).unwrap_or_default();
                                        Outcome::Success(json!({
                                            "name":pack.name,"pack_format":pack.pack_format,
                                            "minecraft_version":pack.versions.minecraft,
                                            "loader":if loader.is_empty(){None}else{Some(loader)},
                                            "loader_version":if loader_version.is_empty(){None}else{Some(loader_version)},
                                            "author":pack.author,"description":pack.description,
                                            "version":pack.version,"mod_count":packwiz::validate(Path::new(path)).unwrap_or(0)
                                        }))
                                    },
                                    Err(error)=>Outcome::Error(ProtocolError{code:"project_update_failed".into(),message:format!("{error:#}")}),
                                },
                                Err(error)=>Outcome::Error(ProtocolError{code:"project_update_failed".into(),message:format!("{error:#}")}),
                            },
                            Err(message)=>Outcome::Error(ProtocolError{code:"invalid_argument".into(),message}),
                        }
                    },
                    _=>Outcome::Error(ProtocolError{code:"invalid_argument".into(),message:"project_path, name and minecraft_version are required".into()}),
                }
            },
            "fme.server.install" => {
                let project = request.params.get("project_path").and_then(Value::as_str);
                let destination = request.params.get("destination_path").and_then(Value::as_str);
                match (project, destination) {
                    (Some(project), Some(destination)) => {
                        let curseforge_key = auth::curseforge_api_key().ok();
                        match runtime.block_on(fme_server::build_fme_server(
                            Path::new(project), Path::new(destination), curseforge_key.as_deref()
                        )) {
                        Ok((path, installed, excluded)) => Outcome::Success(json!({
                            "success": true,
                            "server_path": path,
                            "installed_mod_count": installed,
                            "excluded_client_mod_count": excluded,
                            "message": format!("Native FME NeoForge server deployed with {installed} verified mods; {excluded} client-only mods excluded. Review eula.txt before starting.")
                        })),
                        Err(error) => Outcome::Error(ProtocolError { code:"fme_server_install_failed".into(), message:format!("{error:#}") }),
                        }
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path and destination_path are required".into() }),
                }
            },
            "minecraft.studio.server.export" => {
                let project = request.params.get("project_path").and_then(Value::as_str);
                let destination = request.params.get("destination_path").and_then(Value::as_str);
                match (project, destination) {
                    (Some(project), Some(destination)) => match runtime.block_on(server::build_packwiz_server(Path::new(project), Path::new(destination))) {
                        Ok((path, files, excluded)) => Outcome::Success(json!({
                            "success": true,
                            "archive_path": path,
                            "file_count": files,
                            "excluded_mod_count": excluded,
                            "message": format!("Server ZIP created with {files} files. {excluded} mods were excluded or require manual review.")
                        })),
                        Err(error) => Outcome::Error(ProtocolError { code:"server_export_failed".into(), message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path and destination_path are required".into() }),
                }
            },
            "minecraft.studio.server.inspect" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) => match packwiz::server_mod_inventory(Path::new(path)) {
                        Ok(mods) => {
                            let included = mods.iter().filter(|item| item.included).count();
                            let excluded = mods.len().saturating_sub(included);
                            Outcome::Success(json!({
                                "mods": mods,
                                "included_count": included,
                                "excluded_count": excluded,
                                "message": format!("{included} mods are eligible for the server; {excluded} are excluded or need manual review.")
                            }))
                        },
                        Err(error) => Outcome::Error(ProtocolError { code:"server_inventory_failed".into(), message:format!("{error:#}") }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path must be a string".into() }),
                }
            },
            "minecraft.studio.project.validate" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) => match packwiz::validate(Path::new(path)) {
                        Ok(count) => Outcome::Success(json!({"valid":true,"indexed_file_count":count,"message":null})),
                        Err(error) => Outcome::Success(json!({"valid":false,"indexed_file_count":0,"message":format!("{error:#}")})),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path must be a string".into() }),
                }
            },
            "minecraft.studio.modrinth.versions" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).min(50) as u32;
                match (path, project_id) {
                    (Some(path), Some(project_id)) => match runtime.block_on(packwiz::list_modrinth_versions(Path::new(path), project_id, limit)) {
                        Ok(versions) => Outcome::Success(json!({"versions":versions})),
                        Err(error) => Outcome::Error(ProtocolError { code:"modrinth_versions_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path and project_id are required".into() }),
                }
            },
            "minecraft.studio.modrinth.check_updates" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) => match runtime.block_on(packwiz::check_modrinth_updates(Path::new(path))) {
                        Ok(updates) => Outcome::Success(json!({"updates":updates})),
                        Err(error) => Outcome::Error(ProtocolError { code:"modrinth_update_check_failed".into(),message:format!("{error:#}") }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path must be a string".into() }),
                }
            },
            "minecraft.studio.modrinth.apply_update" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let metafile = request.params.get("metafile_path").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let version_id = request.params.get("version_id").and_then(Value::as_str);
                match (path, metafile, project_id, version_id) {
                    (Some(path), Some(metafile), Some(project_id), Some(version_id)) =>
                        match runtime.block_on(packwiz::apply_modrinth_update(Path::new(path), metafile, project_id, version_id)) {
                            Ok((previous, updated)) => Outcome::Success(json!({
                                "message": format!("Updated {metafile} from {previous} to {updated}."),
                                "previous_version_id": previous,
                                "updated_version_id": updated
                            })),
                            Err(error) => Outcome::Error(ProtocolError { code:"modrinth_update_apply_failed".into(),message:format!("{error:#}") }),
                        },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, metafile_path, project_id and version_id are required".into() }),
                }
            },
            "minecraft.studio.modrinth.set_pin" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let metafile = request.params.get("metafile_path").and_then(Value::as_str);
                let pinned = request.params.get("pinned").and_then(Value::as_bool);
                match (path, metafile, pinned) {
                    (Some(path), Some(metafile), Some(pinned)) => match packwiz::set_modrinth_pin(Path::new(path), metafile, pinned) {
                        Ok(()) => Outcome::Success(json!({
                            "metafile_path": metafile,
                            "pinned": pinned,
                            "message": if pinned { "Mod pinned; automatic update discovery will skip it." } else { "Mod unpinned; it will be included in update discovery." }
                        })),
                        Err(error) => Outcome::Error(ProtocolError { code:"modrinth_pin_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, metafile_path and pinned are required".into() }),
                }
            },
            "minecraft.studio.curseforge.search" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let query = request.params.get("query").and_then(Value::as_str);
                let key = auth::curseforge_api_key().ok();
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).min(50) as u32;
                match (path, query, key.as_deref()) {
                    (Some(path), Some(query), Some(key)) => match runtime.block_on(packwiz::search_curseforge_mods(Path::new(path), query, limit, key)) {
                        Ok(projects) => Outcome::Success(json!({"projects":projects.into_iter().map(|p|json!({
                            "project_id":p.id,"name":p.name,"summary":p.summary,"downloads":p.downloads,
                            "logo_url":p.logo.and_then(|logo|logo.url)
                        })).collect::<Vec<_>>()})),
                        Err(error) => Outcome::Error(ProtocolError { code:"curseforge_search_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, query and saved CurseForge API key configured in Minecraft Settings are required".into() }),
                }
            },
            "minecraft.studio.curseforge.versions" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_u64);
                let key = auth::curseforge_api_key().ok();
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).min(50) as u32;
                match (path, project_id, key.as_deref()) {
                    (Some(path), Some(project_id), Some(key)) => match runtime.block_on(packwiz::list_curseforge_versions(Path::new(path), project_id, limit, key)) {
                        Ok(versions) => Outcome::Success(json!({"versions":versions.into_iter().map(|v|json!({
                            "file_id":v.id,"display_name":v.display_name.unwrap_or_else(||v.file_name.clone()),
                            "file_name":v.file_name,"release_type":v.release_type,"date_published":v.date_published
                        })).collect::<Vec<_>>()})),
                        Err(error) => Outcome::Error(ProtocolError { code:"curseforge_versions_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, project_id and saved CurseForge API key configured in Minecraft Settings are required".into() }),
                }
            },
            "minecraft.studio.curseforge.add" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_u64);
                let file_id = request.params.get("file_id").and_then(Value::as_u64);
                let key = auth::curseforge_api_key().ok();
                match (path, project_id, file_id, key) {
                    (Some(path), Some(project_id), Some(file_id), Some(key)) =>
                        match runtime.block_on(packwiz::add_curseforge_file(Path::new(path), project_id, file_id, &key)) {
                            Ok(message) => Outcome::Success(json!({"message":message,"project_id":project_id,"file_id":file_id})),
                            Err(error) => Outcome::Error(ProtocolError { code:"curseforge_add_failed".into(),message:format!("{error:#}") }),
                        },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, project_id, file_id and saved CurseForge API key configured in Minecraft Settings are required".into() }),
                }
            },
            "minecraft.studio.export.packwiz_archive" => {
                let project = request.params.get("project_path").and_then(Value::as_str);
                let destination = request.params.get("destination_path").and_then(Value::as_str);
                match (project, destination) {
                    (Some(project), Some(destination)) => match packwiz::export_packwiz_archive(Path::new(project), Path::new(destination)) {
                        Ok((path, count)) => Outcome::Success(json!({
                            "destination_path": path.to_string_lossy(),
                            "exported_file_count": count,
                            "message": format!("Exported Packwiz project archive with {count} indexed files.")
                        })),
                        Err(error) => Outcome::Error(ProtocolError { code:"packwiz_export_failed".into(), message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_path and destination_path are required".into() }),
                }
            },
            "minecraft.studio.direct_url.apply_update" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let metafile = request.params.get("metafile_path").and_then(Value::as_str);
                let expected = request.params.get("expected_current_url").and_then(Value::as_str);
                let replacement = request.params.get("replacement_url").and_then(Value::as_str);
                match (path, metafile, expected, replacement) {
                    (Some(path), Some(metafile), Some(expected), Some(replacement)) =>
                        match packwiz::apply_direct_url_update(Path::new(path), metafile, expected, replacement) {
                            Ok((previous_url, replacement_url)) => Outcome::Success(json!({
                                "metafile_path":metafile,
                                "previous_url":previous_url,
                                "replacement_url":replacement_url,
                                "message":"Updated the selected direct-source URL. The previous download checksum was cleared because it does not apply to the replacement file."
                            })),
                            Err(error) => Outcome::Error(ProtocolError { code:"direct_url_update_failed".into(),message:format!("{error:#}") }),
                        },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, metafile_path, expected_current_url and replacement_url are required".into() }),
                }
            },
            "minecraft.studio.curseforge.set_pin" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let metafile = request.params.get("metafile_path").and_then(Value::as_str);
                let pinned = request.params.get("pinned").and_then(Value::as_bool);
                match (path, metafile, pinned) {
                    (Some(path), Some(metafile), Some(pinned)) => match packwiz::set_curseforge_pin(Path::new(path), metafile, pinned) {
                        Ok(()) => Outcome::Success(json!({
                            "metafile_path":metafile,"pinned":pinned,
                            "message":if pinned {"CurseForge mod pinned; automatic update discovery will skip it."} else {"CurseForge mod unpinned; it will be included in update discovery."}
                        })),
                        Err(error) => Outcome::Error(ProtocolError { code:"curseforge_pin_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, metafile_path and pinned are required".into() }),
                }
            },
            "minecraft.studio.curseforge.check_updates" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let key = auth::curseforge_api_key().ok();
                match (path, key.as_deref()) {
                    (Some(path), Some(key)) => match runtime.block_on(packwiz::check_curseforge_updates(Path::new(path), key)) {
                        Ok(updates) => Outcome::Success(json!({"updates":updates})),
                        Err(error) => Outcome::Error(ProtocolError { code:"curseforge_update_check_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path and saved CurseForge API key configured in Minecraft Settings are required".into() }),
                }
            },
            "minecraft.studio.curseforge.apply_update" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let metafile = request.params.get("metafile_path").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_u64);
                let file_id = request.params.get("file_id").and_then(Value::as_u64);
                let key = auth::curseforge_api_key().ok();
                match (path, metafile, project_id, file_id, key.as_deref()) {
                    (Some(path), Some(metafile), Some(project_id), Some(file_id), Some(key)) =>
                        match runtime.block_on(packwiz::apply_curseforge_update(Path::new(path), metafile, project_id, file_id, key)) {
                            Ok(previous) => Outcome::Success(json!({
                                "message":format!("Updated {metafile} from CurseForge file {previous} to {file_id}."),
                                "previous_file_id":previous,
                                "updated_file_id":file_id
                            })),
                            Err(error) => Outcome::Error(ProtocolError { code:"curseforge_update_apply_failed".into(),message:format!("{error:#}") }),
                        },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path, metafile_path, project_id, file_id and saved CurseForge API key configured in Minecraft Settings are required".into() }),
                }
            },
            "minecraft.studio.modrinth.add" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let version_id = request.params.get("version_id").and_then(Value::as_str);
                match (path, project_id) {
                    (Some(path), Some(project_id)) => match runtime.block_on(packwiz::add_modrinth_project(Path::new(path), project_id, version_id)) {
                        Ok(message) => Outcome::Success(json!({"message":message})),
                        Err(error) => Outcome::Error(ProtocolError { code:"modrinth_install_failed".into(),message:format!("{error:#}") }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path and project_id are required".into() }),
                }
            },
            "minecraft.studio.modrinth.search" => {
                let path = request.params.get("project_path").and_then(Value::as_str);
                let query = request.params.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).min(50) as u32;
                match path {
                    Some(path) => match runtime.block_on(packwiz::search_modrinth_mods(Path::new(path), query, limit)) {
                        Ok(results) => Outcome::Success(json!({"results":results})),
                        Err(error) => Outcome::Error(ProtocolError { code:"modrinth_search_failed".into(),message:format!("{error:#}") }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path must be a string".into() }),
                }
            },
            "minecraft.studio.mods.list" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) => match packwiz::list_mods(Path::new(path)) {
                        Ok(entries) => Outcome::Success(json!({"mods":entries})),
                        Err(error) => Outcome::Error(ProtocolError { code:"studio_inventory_failed".into(),message:format!("{error:#}") }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path must be a string".into() }),
                }
            },
            "minecraft.studio.project.refresh" => {
                match request.params.get("project_path").and_then(Value::as_str) {
                    Some(path) => match packwiz::refresh(Path::new(path)) {
                        Ok(count) => Outcome::Success(json!({"updated_file_count":count,"message":"Packwiz index refreshed"})),
                        Err(error) => Outcome::Error(ProtocolError { code:"project_refresh_failed".into(),message:format!("{error:#}") }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"project_path must be a string".into() }),
                }
            },
            "minecraft.modpacks.install" => {
                let path = request.params.get("archive_path").and_then(Value::as_str);
                let name = request.params.get("instance_name").and_then(Value::as_str);
                match (path, name) {
                    (Some(path), Some(name)) => {
                        let request_id = request.id;
                        let result = runtime.block_on(installer::install_modrinth_pack(
                            &root, Path::new(path), name,
                            &mut |progress| {
                                let message = json!({
                                    "type":"progress", "protocol":PROTOCOL, "id":request_id, "progress":progress
                                });
                                let _ = write_line(&mut output, &message);
                            },
                            None
                        ));
                        match result {
                            Ok(result) => Outcome::Success(result),
                            Err(message) => Outcome::Error(ProtocolError {
                                code: if message.contains("already exists") { "already_exists" } else { "modpack_install_failed" }.into(),
                                message,
                            }),
                        }
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "archive_path and instance_name must be strings".into() }),
                }
            },
            "minecraft.modpacks.install_modrinth" => {
                let slug = request.params.get("project_slug").and_then(Value::as_str);
                let name = request.params.get("instance_name").and_then(Value::as_str);
                match (slug, name) {
                    (Some(slug), Some(name)) => {
                        let request_id = request.id;
                        let selected_version = request.params.get("version_number").and_then(Value::as_str);
                        let result = runtime.block_on(installer::install_modrinth_project(
                            &root, slug, name, selected_version,
                            &mut |progress| {
                                let message = json!({
                                    "type":"progress", "protocol":PROTOCOL, "id":request_id, "progress":progress
                                });
                                let _ = write_line(&mut output, &message);
                            }
                        ));
                        match result {
                            Ok(result) => Outcome::Success(result),
                            Err(message) => Outcome::Error(ProtocolError {
                                code: if message.contains("already exists") { "already_exists" } else { "modpack_install_failed" }.into(),
                                message,
                            }),
                        }
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "project_slug and instance_name must be strings".into() }),
                }
            },
            "minecraft.modpacks.install_curseforge" => {
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let selected_file = request.params.get("file_id").and_then(Value::as_str);
                let name = request.params.get("instance_name").and_then(Value::as_str);
                match (project_id, selected_file, name) {
                    (Some(project_id), Some(selected_file), Some(name)) => {
                        let file_id = selected_file.rsplit_once('(')
                            .map(|(_, id)| id.trim_end_matches(')').trim())
                            .unwrap_or(selected_file);
                        let request_id = request.id;
                        let result = runtime.block_on(installer::install_curseforge_project(
                            &root, project_id, file_id, name,
                            &mut |progress| {
                                let message = json!({"type":"progress","protocol":PROTOCOL,"id":request_id,"progress":progress});
                                let _ = write_line(&mut output, &message);
                            }
                        ));
                        match result {
                            Ok(result) => Outcome::Success(result),
                            Err(message) => Outcome::Error(ProtocolError {
                                code: if message.contains("already exists") { "already_exists" } else { "modpack_install_failed" }.into(),
                                message,
                            }),
                        }
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"project_id, file_id and instance_name are required".into() }),
                }
            },
            "minecraft.modpacks.inspect" => {
                match request.params.get("archive_path").and_then(Value::as_str) {
                    Some(path) => match mrpack::inspect_file(Path::new(path)) {
                        Ok(summary) => Outcome::Success(serde_json::to_value(summary)?),
                        Err(message) => Outcome::Error(ProtocolError {
                            code: "invalid_mrpack".into(),
                            message,
                        }),
                    },
                    None => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "archive_path must be a string".into(),
                    }),
                }
            },
            "minecraft.instances.export" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let path = request.params.get("archive_path").and_then(Value::as_str);
                match (id, path) {
                    (Some(id), Some(path)) => match export_instance(&root, id, path) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and archive_path must be strings".into() }),
                }
            },
            "minecraft.instances.import" => {
                let path = request.params.get("archive_path").and_then(Value::as_str);
                let name = request.params.get("new_name").and_then(Value::as_str);
                match (path, name) {
                    (Some(path), Some(name)) => match import_instance(&root, path, name) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError {
                            code: if message.contains("already exists") { "already_exists" } else { "invalid_argument" }.into(),
                            message,
                        }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "archive_path and new_name must be strings".into() }),
                }
            },
            "minecraft.instances.duplicate" => {
                let source = request.params.get("instance_id").and_then(Value::as_str);
                let destination = request.params.get("new_name").and_then(Value::as_str);
                match (source, destination) {
                    (Some(source), Some(destination)) => match duplicate_instance(&root, source, destination) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError {
                            code: (if message == "instance does not exist" { "not_found" }
                                else if message.contains("already exists") { "already_exists" }
                                else { "invalid_argument" }).into(),
                            message,
                        }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "instance_id and new_name must be strings".into() }),
                }
            },
            "minecraft.settings.curseforge.save" => match request.params.get("api_key").and_then(Value::as_str) {
                Some(key) => match auth::set_curseforge_api_key(key) {
                    Ok(result) => Outcome::Success(result),
                    Err(message) => Outcome::Error(ProtocolError { code: "credential_error".into(), message }),
                },
                None => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "api_key must be a string".into() }),
            },
            "minecraft.settings.curseforge.remove" => match auth::delete_curseforge_api_key() {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "credential_error".into(), message }),
            },
            "minecraft.account.launch_session" => match runtime.block_on(auth::launch_session()) {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "authentication_error".into(), message }),
            },
            "minecraft.account.status" => match auth::status() {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "account_error".into(), message }),
            },
            "minecraft.account.begin_login" => match runtime.block_on(auth::begin_login()) {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "authentication_error".into(), message }),
            },
            "minecraft.account.complete_login" => match runtime.block_on(auth::complete_login()) {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "authentication_error".into(), message }),
            },
            "minecraft.account.logout" => match auth::logout() {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "account_error".into(), message }),
            },
            "minecraft.skin.library.list" => match skin::list_library() {
                Ok(result)=>Outcome::Success(result),
                Err(message)=>Outcome::Error(ProtocolError {code:"skin_library_error".into(),message}),
            },
            "minecraft.skin.library.import_url" => {
                let url=request.params.get("url").and_then(Value::as_str);
                let name=request.params.get("name").and_then(Value::as_str);
                match (url,name) {
                    (Some(url),Some(name)) => match runtime.block_on(skin::import_url(url,name)) {
                        Ok(result)=>Outcome::Success(result),
                        Err(message)=>Outcome::Error(ProtocolError {code:"skin_library_error".into(),message}),
                    },
                    _=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message:"url and name are required".into()}),
                }
            },
            "minecraft.skin.library.import_username" => match request.params.get("username").and_then(Value::as_str) {
                Some(username)=>match runtime.block_on(skin::import_username(username)) {
                    Ok(result)=>Outcome::Success(result),
                    Err(message)=>Outcome::Error(ProtocolError {code:"skin_library_error".into(),message}),
                },
                None=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message:"username is required".into()}),
            },
            "minecraft.skin.profile" => match runtime.block_on(skin::profile()) {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError { code: "skin_error".into(), message }),
            },
            "minecraft.skin.upload" => {
                let path=request.params.get("path").and_then(Value::as_str);
                let model=request.params.get("model").and_then(Value::as_str).unwrap_or("CLASSIC");
                match path {
                    Some(path) if model=="CLASSIC" || model=="SLIM" => match runtime.block_on(skin::upload(path,model=="SLIM")) {
                        Ok(result)=>Outcome::Success(result),
                        Err(message)=>Outcome::Error(ProtocolError {code:"skin_error".into(),message}),
                    },
                    _=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message:"path and a CLASSIC or SLIM model are required".into()}),
                }
            },
            "minecraft.skin.set_cape" => match request.params.get("cape_id").and_then(Value::as_str) {
                Some(cape_id) => match runtime.block_on(skin::set_cape(cape_id)) {
                    Ok(result)=>Outcome::Success(result),
                    Err(message)=>Outcome::Error(ProtocolError {code:"cape_error".into(),message}),
                },
                None=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message:"cape_id must be a string".into()}),
            },
            "minecraft.skin.remove_cape" => match runtime.block_on(skin::remove_cape()) {
                Ok(result)=>Outcome::Success(result),
                Err(message)=>Outcome::Error(ProtocolError {code:"cape_error".into(),message}),
            },
            "minecraft.skin.preview_assets" => match runtime.block_on(skin::preview_assets()) {
                Ok(result)=>Outcome::Success(result),
                Err(message)=>Outcome::Error(ProtocolError {code:"skin_preview_error".into(),message}),
            },
            "minecraft.skin.reset" => match runtime.block_on(skin::reset()) {
                Ok(result)=>Outcome::Success(result),
                Err(message)=>Outcome::Error(ProtocolError {code:"skin_error".into(),message}),
            },
            "minecraft.versions.available" => {
                match runtime.block_on(available_minecraft_versions()) {
                    Ok(versions) => Outcome::Success(json!({"versions":versions,"count":versions.len()})),
                    Err(message) => Outcome::Error(ProtocolError { code:"version_lookup_failed".into(), message }),
                }
            },
            "minecraft.loaders.available_versions" => {
                let loader = request.params.get("loader").and_then(Value::as_str);
                let minecraft_version = request.params.get("minecraft_version").and_then(Value::as_str);
                match (loader, minecraft_version) {
                    (Some(loader), Some(minecraft_version)) => match runtime.block_on(loaders::available_versions(loader, minecraft_version)) {
                        Ok(versions) => Outcome::Success(json!({
                            "loader": loader,
                            "minecraft_version": minecraft_version,
                            "versions": versions,
                            "count": versions.len()
                        })),
                        Err(message) => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code: "invalid_argument".into(), message: "loader and minecraft_version must be strings".into() }),
                }
            },
            "minecraft.instances.create" => match runtime.block_on(create_instance(&root, &request.params)) {
                Ok(result) => Outcome::Success(result),
                Err(message) => Outcome::Error(ProtocolError {
                    code: if message.contains("already exists") {
                        "already_exists"
                    } else {
                        "invalid_argument"
                    }
                    .into(),
                    message,
                }),
            },
            "minecraft.instances.rename" => {
                let old_name = request.params.get("instance_id").and_then(Value::as_str);
                let new_name = request.params.get("new_name").and_then(Value::as_str);
                match (old_name, new_name) {
                    (Some(old_name), Some(new_name)) => {
                        match rename_instance(&root, old_name, new_name) {
                            Ok(result) => Outcome::Success(result),
                            Err(message) => Outcome::Error(ProtocolError {
                                code: if message == "instance does not exist" {
                                    "not_found"
                                } else {
                                    "invalid_argument"
                                }
                                .into(),
                                message,
                            }),
                        }
                    }
                    _ => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "instance_id and new_name must be strings".into(),
                    }),
                }
            }
            "minecraft.instances.remove" => {
                match request.params.get("instance_id").and_then(Value::as_str) {
                    Some(instance_id) => match remove_instance(&root, instance_id) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError {
                            code: if message == "instance does not exist" {
                                "not_found"
                            } else {
                                "invalid_argument"
                            }
                            .into(),
                            message,
                        }),
                    },
                    None => Outcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "instance_id must be a string".into(),
                    }),
                }
            }
            "module.describe" => Outcome::Success(json!({
                "id": ID,
                "name": "Ferrum Minecraft",
                "version": VERSION,
                "game_ids": ["minecraft"],
                "capabilities": [
                    "fme.project.create",
                    "fme.provider.search",
                    "fme.provider.versions",
                    "fme.project.inspect",
                    "fme.mods.add",
                    "fme.mods.remove",
                    "fme.mods.set_policy",
                    "fme.manifest.validate",
                    "fme.resolve.modrinth",
                    "fme.install.modrinth",
                    "fme.lock.validate",
                    "fme.lock.verify_files",
                    "fme.install.project",
                    "fme.import.mrpack",
                    "fme.import.packwiz",
                    "fme.import.curseforge",
                    "fme.export.mrpack",
                    "fme.export.curseforge",
                    "minecraft.instances.fme.inspect",
                    "minecraft.instances.fme.install",
                    "minecraft.instances.fme.mods.remove",
                    "minecraft.instances.fme.mods.set_policy",
                    "minecraft.instances.fme.mods.set_enabled",
                    "minecraft.instances.list",
                    "minecraft.instances.modpack.check_updates",
                    "minecraft.instances.remove",
                    "minecraft.instances.rename",
                    "minecraft.instances.create",
                    "minecraft.instances.settings.get",
                    "minecraft.instances.settings.update",
                    "minecraft.instances.duplicate",
                    "minecraft.instances.export",
                    "minecraft.instances.import",
                    "minecraft.modpacks.inspect"
                ,
                    "minecraft.studio.project.open",
                    "minecraft.studio.project.create",
                    "minecraft.studio.project.validate",
                    "minecraft.studio.project.refresh",
                    "minecraft.studio.project.update_metadata",
                    "minecraft.studio.mods.list",
                    "minecraft.studio.modrinth.search",
                    "minecraft.studio.modrinth.versions",
                    "minecraft.studio.modrinth.check_updates",
                    "minecraft.studio.modrinth.apply_update",
                    "minecraft.studio.modrinth.set_pin",
                    "minecraft.studio.modrinth.add",
                    "minecraft.studio.curseforge.search",
                    "minecraft.studio.curseforge.versions",
                    "minecraft.studio.curseforge.add",
                    "minecraft.studio.curseforge.check_updates",
                    "minecraft.studio.curseforge.apply_update",
                    "minecraft.studio.curseforge.set_pin",
                    "minecraft.studio.direct_url.apply_update",
                    "minecraft.account.status",
                    "minecraft.account.launch_session",
                    "minecraft.account.begin_login",
                    "minecraft.account.complete_login",
                    "minecraft.account.logout",
                    "minecraft.skin.profile",
                    "minecraft.skin.upload",
                    "minecraft.skin.reset",
                    "minecraft.skin.set_cape",
                    "minecraft.skin.remove_cape",
                    "minecraft.skin.preview_assets",
                    "minecraft.loaders.available_versions",]
            })),
            "minecraft.instances.list"
                if request.params.is_object() || request.params.is_null() =>
            {
                match list_instances(&root) {
                    Ok(instances) => Outcome::Success(instances),
                    Err(message) => Outcome::Error(ProtocolError {
                        code: "instance_discovery_failed".into(),
                        message,
                    }),
                }
            }
            "minecraft.instances.fme.mods.remove" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let chosen = request.params.get("dependency").and_then(Value::as_str).and_then(|key| key.split_once(':'));
                let provider = provider.or(chosen.map(|pair| pair.0));
                let project_id = project_id.or(chosen.map(|pair| pair.1));
                match (id, provider, project_id) {
                    (Some(id), Some(provider), Some(project_id)) => match instance_fme_path(&root, id) {
                        Ok(project_path) => {
                            let result = mutate_fme_project(&project_path, |manifest| {
                                let provider = match provider {
                                    "modrinth" => fme::Provider::Modrinth,
                                    "curseforge" => fme::Provider::CurseForge,
                                    "direct" => fme::Provider::Direct,
                                    _ => return Err("provider must be modrinth, curseforge or direct".into()),
                                };
                                let before = manifest.mods.len();
                                manifest.mods.retain(|dependency| !(dependency.provider == provider && dependency.project_id == project_id));
                                if before == manifest.mods.len() { return Err("no matching FME dependency was found".into()); }
                                Ok(())
                            });
                            match result {
                                Ok(manifest) => Outcome::Success(json!({"removed":true,"instance_id":id,"mod_count":manifest.mods.len(),"mods":manifest.mods,"note":"The removed artifact remains on disk as an unmanaged file; the next verified FME update can remove it safely."})),
                                Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_remove_failed".into(), message }),
                            }
                        }
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_remove_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"instance_id, provider and project_id are required".into() }),
                }
            },
            "minecraft.instances.fme.mods.set_enabled" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                match (id, provider, project_id) {
                    (Some(id), Some(provider), Some(project_id)) => match instance_fme_path(&root, id) {
                        Ok(project_path) => {
                            let result = mutate_fme_project(&project_path, |manifest| {
                                let provider = match provider {
                                    "modrinth" => fme::Provider::Modrinth,
                                    "curseforge" => fme::Provider::CurseForge,
                                    "direct" => fme::Provider::Direct,
                                    _ => return Err("provider must be modrinth, curseforge or direct".into()),
                                };
                                let mut found = false;
                                for dependency in &mut manifest.mods {
                                    if dependency.provider == provider && dependency.project_id == project_id {
                                        dependency.enabled = !dependency.enabled;
                                        found = true;
                                    }
                                }
                                if !found { return Err("no matching FME dependency was found".into()); }
                                Ok(())
                            });
                            match result {
                                Ok(manifest) => {
                                    let selected_provider = match provider { "modrinth" => fme::Provider::Modrinth, "curseforge" => fme::Provider::CurseForge, _ => fme::Provider::Direct };
                                    let enabled = manifest.mods.iter().find(|dependency| dependency.provider == selected_provider && dependency.project_id == project_id).map(|dependency| dependency.enabled).unwrap_or(false);
                                    Outcome::Success(json!({"instance_id":id,"provider":provider,"project_id":project_id,"enabled":enabled,"message":if enabled {"Mod enabled. Apply FME changes to install it."} else {"Mod disabled. Apply FME changes to remove its managed files."}}))
                                },
                                Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_toggle_failed".into(), message }),
                            }
                        }
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_toggle_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"instance_id, provider and project_id are required".into() }),
                }
            },
            "minecraft.instances.fme.mods.set_policy" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let pinned = request.params.get("pinned").and_then(|value| value.as_bool().or_else(|| value.as_str().and_then(|text| match text { "pinned" | "true" => Some(true), "unpin" | "false" => Some(false), _ => None })));
                let required = request.params.get("required").and_then(|value| value.as_bool().or_else(|| value.as_str().and_then(|text| match text { "required" | "true" => Some(true), "optional" | "false" => Some(false), _ => None })));
                match (id, provider, project_id) {
                    (Some(id), Some(provider), Some(project_id)) if pinned.is_some() || required.is_some() => match instance_fme_path(&root, id) {
                        Ok(project_path) => {
                            let result = mutate_fme_project(&project_path, |manifest| {
                                let provider = match provider {
                                    "modrinth" => fme::Provider::Modrinth,
                                    "curseforge" => fme::Provider::CurseForge,
                                    "direct" => fme::Provider::Direct,
                                    _ => return Err("provider must be modrinth, curseforge or direct".into()),
                                };
                                let mut found = false;
                                for dependency in &mut manifest.mods {
                                    if dependency.provider == provider && dependency.project_id == project_id {
                                        found = true;
                                        if let Some(value) = pinned { dependency.pinned = value; }
                                        if let Some(value) = required { dependency.required = value; }
                                    }
                                }
                                if !found { return Err("no matching FME dependency was found".into()); }
                                Ok(())
                            });
                            match result {
                                Ok(manifest) => Outcome::Success(json!({"updated":true,"instance_id":id,"mod_count":manifest.mods.len(),"mods":manifest.mods})),
                                Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_policy_failed".into(), message }),
                            }
                        }
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_policy_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"instance_id, provider, project_id and at least one policy value are required".into() }),
                }
            },
            "minecraft.instances.fme.provider.search" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str).unwrap_or("modrinth");
                let query = request.params.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).clamp(1, 50) as u32;
                let result = (|| -> Result<Vec<Value>, String> {
                    let id = id.ok_or_else(|| "instance_id is required".to_owned())?;
                    let project_path = instance_fme_path(&root, id)?;
                    let contents = fs::read_to_string(project_path.join(fme::MANIFEST_FILE))
                        .map_err(|error| format!("could not read instance FME manifest: {error}"))?;
                    let manifest = fme::Manifest::parse(&contents).map_err(|issues| issues.into_iter()
                        .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                    match provider {
                        "modrinth" => runtime.block_on(fme_resolver::search_modrinth_projects(query, &manifest, limit)).map_err(|error| error.to_string()),
                        "curseforge" => {
                            let key = auth::curseforge_api_key().map_err(|error| format!("CurseForge API key is required: {error}"))?;
                            runtime.block_on(fme_resolver::search_curseforge_projects(query, &manifest, &key, limit)).map_err(|error| error.to_string())
                        }
                        _ => Err("provider must be modrinth or curseforge".into())
                    }
                })();
                match result {
                    Ok(results) => Outcome::Success(json!({"instance_id":id,"provider":provider,"results":results})),
                    Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_provider_search_failed".into(), message }),
                }
            },
            "minecraft.instances.fme.provider.versions" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str).unwrap_or("modrinth");
                let project_id = request.params.get("project_id").and_then(Value::as_str).unwrap_or("");
                let limit = request.params.get("limit").and_then(Value::as_u64).unwrap_or(30).clamp(1, 100) as u32;
                let result = (|| -> Result<Vec<Value>, String> {
                    let id = id.ok_or_else(|| "instance_id is required".to_owned())?;
                    let project_path = instance_fme_path(&root, id)?;
                    let contents = fs::read_to_string(project_path.join(fme::MANIFEST_FILE))
                        .map_err(|error| format!("could not read instance FME manifest: {error}"))?;
                    let manifest = fme::Manifest::parse(&contents).map_err(|issues| issues.into_iter()
                        .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                    match provider {
                        "modrinth" => runtime.block_on(fme_resolver::list_modrinth_project_versions(project_id, &manifest, limit)).map_err(|error| error.to_string()),
                        "curseforge" => {
                            let key = auth::curseforge_api_key().map_err(|error| format!("CurseForge API key is required: {error}"))?;
                            runtime.block_on(fme_resolver::list_curseforge_project_versions(project_id, &manifest, &key, limit)).map_err(|error| error.to_string())
                        }
                        _ => Err("provider must be modrinth or curseforge".into())
                    }
                })();
                match result {
                    Ok(versions) => Outcome::Success(json!({"instance_id":id,"provider":provider,"project_id":project_id,"versions":versions})),
                    Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_provider_versions_failed".into(), message }),
                }
            },
            "minecraft.instances.fme.update" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let result = (|| -> Result<Value, String> {
                    let id = id.ok_or_else(|| "instance_id is required".to_owned())?;
                    let project_path = instance_fme_path(&root, id)?;
                    let manifest_path = project_path.join(fme::MANIFEST_FILE);
                    let manifest_bytes = fs::read(&manifest_path).map_err(|error| error.to_string())?;
                    let manifest_text = std::str::from_utf8(&manifest_bytes).map_err(|_| "instance FME manifest is not UTF-8".to_owned())?;
                    let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| issues.into_iter()
                        .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                    let lock_path = project_path.join(fme::LOCK_FILE);
                    let lock_meta = fs::symlink_metadata(&lock_path)
                        .map_err(|error| format!("cannot check updates until the instance has a valid FME installation: {error}"))?;
                    if lock_meta.file_type().is_symlink() || !lock_meta.is_file() || lock_meta.len() > 16 * 1024 * 1024 {
                        return Err("instance FME lockfile must be a regular file no larger than 16 MiB".into());
                    }
                    let lock_text = fs::read_to_string(&lock_path)
                        .map_err(|error| format!("could not read instance FME lockfile: {error}"))?;
                    let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| issues.into_iter()
                        .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                    let mut lock_issues = lock.validate_against(&manifest, &manifest_bytes);
                    if lock_issues.is_empty() { lock_issues.extend(lock.verify_files(&project_path)); }
                    if !lock_issues.is_empty() {
                        return Err(format!("refusing update check because the installed FME state is not verified: {}",
                            lock_issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; ")));
                    }

                    let needs_curseforge = manifest.mods.iter().any(|dependency|
                        dependency.enabled && !dependency.pinned && dependency.provider == fme::Provider::CurseForge);
                    let curseforge_key = if needs_curseforge {
                        Some(auth::curseforge_api_key().map_err(|error| format!("CurseForge API key is required: {error}"))?)
                    } else { None };
                    let mut changes = Vec::<(fme::Provider, String, String, String)>::new();
                    for dependency in manifest.mods.iter().filter(|dependency| dependency.enabled && !dependency.pinned) {
                        let versions = match &dependency.provider {
                            fme::Provider::Modrinth => runtime.block_on(fme_resolver::list_modrinth_project_versions(
                                &dependency.project_id, &manifest, 100
                            )).map_err(|error| error.to_string())?,
                            fme::Provider::CurseForge => runtime.block_on(fme_resolver::list_curseforge_project_versions(
                                &dependency.project_id, &manifest, curseforge_key.as_deref().unwrap_or(""), 100
                            )).map_err(|error| error.to_string())?,
                            fme::Provider::Direct => continue,
                        };
                        let selected = match &dependency.provider {
                            fme::Provider::Modrinth => versions.iter()
                                .find(|version| version.get("version_type").and_then(Value::as_str) == Some("release"))
                                .or_else(|| versions.iter().find(|version| version.get("version_type").and_then(Value::as_str) == Some("beta")))
                                .or_else(|| versions.first()),
                            fme::Provider::CurseForge => versions.iter()
                                .find(|version| version.get("release_type").and_then(Value::as_u64) == Some(1))
                                .or_else(|| versions.iter().find(|version| version.get("release_type").and_then(Value::as_u64) == Some(2))),
                            fme::Provider::Direct => None,
                        };
                        if let Some(version) = selected {
                            let version_id = version.get("version_id").and_then(Value::as_str).unwrap_or("");
                            let install_path = version.get("install_path").and_then(Value::as_str).unwrap_or("");
                            if !version_id.is_empty() && !install_path.is_empty()
                                && (version_id != dependency.version_id || install_path != dependency.path) {
                                changes.push((dependency.provider.clone(), dependency.project_id.clone(),
                                    version_id.to_owned(), install_path.to_owned()));
                            }
                        }
                    }
                    if changes.is_empty() {
                        return Ok(json!({"instance_id":id,"updates_available":0,"changes":[],"pinned_skipped":manifest.mods.iter().filter(|dependency|dependency.enabled && dependency.pinned).count(),"message":"No compatible updates are available for unpinned provider-managed dependencies."}));
                    }
                    let apply = request.params.get("apply").and_then(Value::as_bool).unwrap_or(false);
                    let change_rows = changes.iter().map(|(provider, project_id, version_id, path)| json!({
                        "provider":provider,"project_id":project_id,"version_id":version_id,"path":path
                    })).collect::<Vec<_>>();
                    if !apply {
                        return Ok(json!({
                            "instance_id":id,"updates_available":change_rows.len(),"changes":change_rows,
                            "pinned_skipped":manifest.mods.iter().filter(|dependency|dependency.enabled && dependency.pinned).count(),
                            "applied":false,
                            "message":"Update preview only. Review the proposed compatible versions, then explicitly choose Apply compatible updates."
                        }));
                    }
                    let changed = changes.clone();
                    let updated = mutate_fme_project(&project_path, |current| {
                        for (provider, project_id, version_id, install_path) in &changed {
                            if let Some(dependency) = current.mods.iter_mut().find(|item|
                                item.provider == provider.clone() && item.project_id == *project_id) {
                                if !dependency.pinned {
                                    dependency.version_id = version_id.clone();
                                    dependency.path = install_path.clone();
                                }
                            }
                        }
                        Ok(())
                    })?;
                    Ok(json!({
                        "instance_id":id,"updates_available":change_rows.len(),"changes":change_rows,
                        "pinned_skipped":manifest.mods.iter().filter(|dependency|dependency.pinned).count(),
                        "mod_count":updated.mods.len(),"applied":true,
                        "message":"Approved versions were written to the FME manifest. Run Install / reconcile to download and verify them. The existing installation remains untouched until reconciliation succeeds."
                    }))
                })();
                match result {
                    Ok(value) => Outcome::Success(value),
                    Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_update_failed".into(), message }),
                }
            },
            "minecraft.instances.fme.mods.add" => {
                let id = request.params.get("instance_id").and_then(Value::as_str);
                let provider = request.params.get("provider").and_then(Value::as_str);
                let project_id = request.params.get("project_id").and_then(Value::as_str);
                let version_id = request.params.get("version_id").and_then(Value::as_str);
                let destination = request.params.get("path").and_then(Value::as_str);
                let side = request.params.get("side").and_then(Value::as_str).unwrap_or("both");
                let required = request.params.get("required").and_then(Value::as_bool).unwrap_or(true);
                match (id, provider, project_id, version_id, destination) {
                    (Some(id), Some(provider), Some(project_id), Some(version_id), Some(destination)) => match instance_fme_path(&root, id) {
                        Ok(project_path) => {
                            let result = mutate_fme_project(&project_path, |manifest| {
                                let provider = match provider {
                                    "modrinth" => fme::Provider::Modrinth,
                                    "curseforge" => fme::Provider::CurseForge,
                                    "direct" => fme::Provider::Direct,
                                    _ => return Err("provider must be modrinth, curseforge or direct".into()),
                                };
                                let side = match side {
                                    "both" => fme::ModSide::Both,
                                    "client" => fme::ModSide::Client,
                                    _ => return Err("client instances accept only both or client dependencies".into()),
                                };
                                manifest.mods.push(fme::ModDependency {
                                    enabled:true, provider, project_id:project_id.trim().to_owned(), version_id:version_id.trim().to_owned(),
                                    path:destination.trim().to_owned(), direct_url:None, expected_size:None, expected_hashes:Default::default(), side, required, pinned:false
                                });
                                Ok(())
                            });
                            match result {
                                Ok(manifest) => Outcome::Success(json!({"added":true,"instance_id":id,"engine":"fme","mod_count":manifest.mods.len(),"mods":manifest.mods})),
                                Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_add_failed".into(), message }),
                            }
                        }
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_mod_add_failed".into(), message }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"instance_id, provider, project_id, version_id and path are required".into() }),
                }
            },
            // Transitional legacy FME instance-management handler. Replace with Theseus content APIs, then remove.
            "minecraft.instances.fme.inspect" => {
                match request.params.get("instance_id").and_then(Value::as_str) {
                    Some(id) => match inspect_instance_fme(&root, id) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_inspect_failed".into(), message }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"instance_id is required".into() }),
                }
            },
            "minecraft.instances.fme.install" => {
                match request.params.get("instance_id").and_then(Value::as_str) {
                    Some(id) => match instance_fme_path(&root, id) {
                        Ok(project_path) => {
                            let result = (|| -> Result<Value, String> {
                                let manifest_path = project_path.join(fme::MANIFEST_FILE);
                                let manifest_bytes = fs::read(&manifest_path).map_err(|e| format!("could not read FME manifest: {e}"))?;
                                let manifest_text = std::str::from_utf8(&manifest_bytes).map_err(|_| "FME manifest is not UTF-8".to_owned())?;
                                let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| issues.into_iter()
                                    .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                                let existing_lock_path = project_path.join(fme::LOCK_FILE);
                                let previous_lock = match fs::symlink_metadata(&existing_lock_path) {
                                    Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 16 * 1024 * 1024 => {
                                        return Err("existing FME lockfile is not a safe regular file".into());
                                    }
                                    Ok(_) => {
                                        let lock_text = fs::read_to_string(&existing_lock_path)
                                            .map_err(|e| format!("could not read existing FME lockfile: {e}"))?;
                                        let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| issues.into_iter()
                                            .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                                        let mut current_issues = lock.validate_against(&manifest, manifest_text.as_bytes());
                                        if current_issues.is_empty() { current_issues.extend(lock.verify_files(&project_path)); }
                                        if current_issues.is_empty() {
                                            return Ok(json!({
                                                "installed": true,
                                                "already_installed": true,
                                                "instance_id": id,
                                                "engine": "fme",
                                                "verified_file_count": lock.entries.len(),
                                                "lockfile": lock_text,
                                                "manifest": manifest_text,
                                                "notices": []
                                            }));
                                        }
                                        let previous_path = project_path.join(".ferrum-modpack.previous.toml");
                                        let previous_meta = fs::symlink_metadata(&previous_path)
                                            .map_err(|_| format!(
                                                "existing FME installation is out of date or damaged and has no preserved previous manifest; refusing unsafe reconciliation: {}",
                                                current_issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; ")
                                            ))?;
                                        if previous_meta.file_type().is_symlink() || !previous_meta.is_file() || previous_meta.len() > 1024 * 1024 {
                                            return Err("previous FME manifest snapshot is not a safe regular file".into());
                                        }
                                        let previous_bytes = fs::read(&previous_path)
                                            .map_err(|error| format!("could not read previous FME manifest snapshot: {error}"))?;
                                        let previous_text = std::str::from_utf8(&previous_bytes)
                                            .map_err(|_| "previous FME manifest snapshot is not UTF-8".to_owned())?;
                                        let previous_manifest = fme::Manifest::parse(previous_text).map_err(|issues| issues.into_iter()
                                            .map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))?;
                                        let mut previous_issues = lock.validate_against(&previous_manifest, &previous_bytes);
                                        if previous_issues.is_empty() { previous_issues.extend(lock.verify_files(&project_path)); }
                                        if !previous_issues.is_empty() {
                                            return Err(format!(
                                                "previous FME installation cannot be safely reconciled because its lock or files failed verification: {}",
                                                previous_issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; ")
                                            ));
                                        }
                                        Some(lock)
                                    }
                                    Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                                    Err(error) => return Err(format!("could not inspect existing FME lockfile: {error}")),
                                };
                                let api_key = auth::curseforge_api_key().ok();
                                let (expanded_manifest, resolution) = runtime.block_on(
                                    fme_resolver::resolve_manifest_with_dependencies_and_key(&manifest, api_key.as_deref())
                                ).map_err(|e| e.to_string())?;
                                let expanded_text = toml::to_string_pretty(&expanded_manifest)
                                    .map_err(|e| format!("could not serialize resolved FME manifest: {e}"))?;
                                if expanded_manifest != manifest {
                                    write_fme_manifest_atomic(&manifest_path, expanded_text.as_bytes())?;
                                }
                                let resolved_bytes = fs::read(&manifest_path).map_err(|e| e.to_string())?;
                                let lock = if let Some(previous_lock) = previous_lock {
                                    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                                        .map_err(|error| error.to_string())?.as_nanos();
                                    let staging_path = project_path.join(format!(".fme-update-stage-{}-{nonce}", std::process::id()));
                                    fs::create_dir(&staging_path)
                                        .map_err(|error| format!("could not create FME update staging directory: {error}"))?;
                                    let staged_lock = runtime.block_on(fme_resolver::download_and_lock(
                                        &expanded_manifest, &resolved_bytes, &resolution, &staging_path
                                    )).map_err(|error| {
                                        let _ = fs::remove_dir_all(&staging_path);
                                        error.to_string()
                                    })?;
                                    if let Err(error) = publish_fme_reconciliation(&project_path, &staging_path, &previous_lock, &staged_lock) {
                                        let _ = fs::remove_dir_all(&staging_path);
                                        return Err(error);
                                    }
                                    let _ = fs::remove_dir_all(&staging_path);
                                    staged_lock
                                } else {
                                    runtime.block_on(fme_resolver::download_and_lock(
                                        &expanded_manifest, &resolved_bytes, &resolution, &project_path
                                    )).map_err(|e| e.to_string())?
                                };
                                Ok(json!({
                                    "installed": true,
                                    "instance_id": id,
                                    "engine": "fme",
                                    "verified_file_count": lock.entries.len(),
                                    "lockfile": lock.to_toml().unwrap_or_default(),
                                    "manifest": expanded_text,
                                    "notices": resolution.notices
                                }))
                            })();
                            match result {
                                Ok(value) => Outcome::Success(value),
                                Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_install_failed".into(), message }),
                            }
                        }
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_fme_install_failed".into(), message }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(), message:"instance_id is required".into() }),
                }
            },
            "minecraft.instances.mods.list" => {
                match request.params.get("instance_id").and_then(Value::as_str) {
                    Some(id) => match instance_packwiz_path(&root,id).and_then(|path|packwiz::list_mods(&path).map_err(|e|format!("{e:#}"))) {
                        Ok(mods) => Outcome::Success(json!({"mods":mods})),
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_mod_list_failed".into(),message }),
                    },
                    None => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"instance_id is required".into() }),
                }
            },
            "minecraft.instances.mods.remove" => {
                let id=request.params.get("instance_id").and_then(Value::as_str);
                let file=request.params.get("file").and_then(Value::as_str);
                match (id,file) {
                    (Some(id),Some(file)) => match instance_packwiz_path(&root,id).and_then(|path|packwiz::remove_mod(&path,file).map_err(|e|format!("{e:#}"))) {
                        Ok(()) => Outcome::Success(json!({"removed":file,"message":"Mod removed from the instance Packwiz project. Game-directory synchronisation is not yet enabled."})),
                        Err(message) => Outcome::Error(ProtocolError { code:"instance_mod_remove_failed".into(),message }),
                    },
                    _ => Outcome::Error(ProtocolError { code:"invalid_argument".into(),message:"instance_id and file are required".into() }),
                }
            },
            "minecraft.instances.mods.search_modrinth" => {
                let id=request.params.get("instance_id").and_then(Value::as_str);
                let query=request.params.get("query").and_then(Value::as_str).unwrap_or("");
                let limit=request.params.get("limit").and_then(Value::as_u64).unwrap_or(20).min(50) as u32;
                match id.and_then(|id|instance_packwiz_path(&root,id).ok()) {
                    Some(path) => match runtime.block_on(packwiz::search_modrinth_mods(&path,query,limit)) {
                        Ok(results)=>Outcome::Success(json!({"results":results})),
                        Err(error)=>Outcome::Error(ProtocolError {code:"instance_mod_search_failed".into(),message:format!("{error:#}")}),
                    },
                    None=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message:"instance_id must identify an instance with a Packwiz project".into()}),
                }
            },
            "minecraft.instances.mods.add_modrinth" => {
                let id=request.params.get("instance_id").and_then(Value::as_str);
                let project=request.params.get("project_id").and_then(Value::as_str);
                let version=request.params.get("version_id").and_then(Value::as_str);
                match (id,project) {
                    (Some(id),Some(project))=>match instance_packwiz_path(&root,id) {
                        Ok(path)=>match runtime.block_on(packwiz::add_modrinth_project(&path,project,version)) {
                            Ok(message)=>Outcome::Success(json!({"message":message,"note":"Added to the Packwiz project. Game-directory synchronisation is not yet enabled."})),
                            Err(error)=>Outcome::Error(ProtocolError {code:"instance_mod_add_failed".into(),message:format!("{error:#}")}),
                        },
                        Err(message)=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message}),
                    },
                    _=>Outcome::Error(ProtocolError {code:"invalid_argument".into(),message:"instance_id and project_id are required".into()}),
                }
            },
            // Transitional legacy FME-backed library handler. Switch the Library UI to minecraft.theseus.instances.list, then remove.
            "minecraft.instances.list" => match list_instances(&root) {
                Ok(instances) => Outcome::Success(instances),
                Err(message) => Outcome::Error(ProtocolError {
                    code: "instance_discovery_failed".into(),
                    message,
                }),
            },
            "minecraft.instances.modpack.check_updates" => {
                match list_instances(&root) {
                    Ok(result) => {
                        let mut update_rows = std::collections::HashMap::<String, Value>::new();
                        if let Some(instances) = result.get("instances").and_then(Value::as_array) {
                            for instance in instances {
                                let id = instance.get("id").and_then(Value::as_str).unwrap_or("");
                                let provider = instance.get("source_provider").and_then(Value::as_str);
                                let project = instance.get("project").and_then(Value::as_str);
                                let source_version = instance.get("source_version").and_then(Value::as_str);
                                let minecraft = instance.get("minecraft_version").and_then(Value::as_str).unwrap_or("");
                                let loader = instance.get("loader").and_then(Value::as_str).unwrap_or("vanilla");
                                if id.is_empty() { continue; }
                                let status = match (provider, project, source_version) {
                                    (Some(provider), Some(project), Some(source_version)) => {
                                        match runtime.block_on(installer::check_modpack_release(
                                            provider, project, source_version, minecraft, loader
                                        )) {
                                            Ok(update) => update,
                                            Err(error) => json!({"available":null,"status":"Check failed","error":error}),
                                        }
                                    }
                                    _ => json!({"available":null,"status":"Not linked to an update source"}),
                                };
                                update_rows.insert(id.to_owned(), status);
                            }
                        }
                        Outcome::Success(json!({"updates":update_rows}))
                    }
                    Err(message) => Outcome::Error(ProtocolError {
                        code: "instance_discovery_failed".into(),
                        message,
                    }),
                }
            },
            "minecraft.modpacks.search_modrinth" => {
                let query = request.params.get("query").and_then(Value::as_str).unwrap_or("").trim();
                match runtime.block_on(search_modrinth_modpacks(query)) {
                    Ok(result) => Outcome::Success(result),
                    Err(message) => Outcome::Error(ProtocolError { code: "modrinth_search_failed".into(), message }),
                }
            },
            "minecraft.modpacks.search_curseforge" => {
                let query = request.params.get("query").and_then(Value::as_str).unwrap_or("").trim();
                match auth::curseforge_api_key() {
                    Ok(api_key) => match runtime.block_on(search_curseforge_modpacks(query, &api_key)) {
                        Ok(result) => Outcome::Success(result),
                        Err(message) => Outcome::Error(ProtocolError { code:"curseforge_search_failed".into(), message }),
                    },
                    Err(message) => Outcome::Error(ProtocolError { code:"curseforge_auth_required".into(), message }),
                }
            },
            _ => Outcome::Error(ProtocolError {
                code: "unsupported_method".into(),
                message: "The Minecraft module does not implement this method yet".into(),
            }),
        };

        let mut outcome = outcome;
        if let (Outcome::Success(Value::Object(result)), Some(list)) = (&mut outcome, ui::refreshed_by(&request.method)) {
            result.insert("ui_refresh".into(), json!([list]));
        }

        write_line(
            &mut output,
            &Response {
                protocol: PROTOCOL,
                id: request.id,
                outcome,
            },
        )?;
    }
    Ok(())
}


async fn search_modrinth_modpacks(query: &str) -> Result<Value, String> {
    if query.len() > 200 || query.chars().any(char::is_control) {
        return Err("Search query is invalid or too long".into());
    }
    if query.is_empty() { return Ok(json!({"results": [], "count": 0})); }
    let client = reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/1.0")
        .timeout(std::time::Duration::from_secs(12))
        .build().map_err(|error| error.to_string())?;
    let response = client.get("https://api.modrinth.com/v2/search")
        .query(&[("query", query), ("facets", r#"[["project_type:modpack"]]"#), ("limit", "20")])
        .send().await.map_err(|error| format!("Could not contact Modrinth: {error}"))?
        .error_for_status().map_err(|error| format!("Modrinth search failed: {error}"))?;
    let body: Value = response.json().await.map_err(|error| format!("Invalid Modrinth response: {error}"))?;
    let hits = body.get("hits").and_then(Value::as_array)
        .ok_or("Modrinth response did not contain search results")?;
    let results = hits.iter().filter_map(|hit| {
        let slug = hit.get("slug").and_then(Value::as_str)?;
        let title = hit.get("title").and_then(Value::as_str)?;
        let project_id = hit.get("project_id").and_then(Value::as_str)?;
        let versions = hit.get("versions").and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
            .unwrap_or_default();
        let default_version = hit.get("latest_version").and_then(Value::as_str)
            .or_else(|| versions.first().copied())?;
        Some(json!({
            "project_id": project_id,
            "slug": slug,
            "title": title,
            "description": hit.get("description").and_then(Value::as_str).unwrap_or(""),
            "downloads": hit.get("downloads").and_then(Value::as_u64).unwrap_or(0),
            "icon_url": hit.get("icon_url").and_then(Value::as_str),
            "versions": versions,
            "default_version": default_version,
            "project_url": format!("https://modrinth.com/modpack/{slug}")
        }))
    }).collect::<Vec<_>>();
    let count = results.len();
    Ok(json!({"results": results, "count": count}))
}

async fn search_curseforge_modpacks(query: &str, api_key: &str) -> Result<Value, String> {
    if query.len() > 200 || query.chars().any(char::is_control) {
        return Err("Search query is invalid or too long".into());
    }
    if query.is_empty() { return Ok(json!({"results":[],"count":0})); }
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/1.0").https_only(true)
        .build().map_err(|error| error.to_string())?;
    let response = client.get("https://api.curseforge.com/v1/mods/search")
        .header("x-api-key", api_key)
        .query(&[("gameId","432"),("classId","4471"),("searchFilter",query),("pageSize","20"),("sortField","2"),("sortOrder","desc")])
        .send().await.map_err(|error| format!("Could not contact CurseForge: {error}"))?
        .error_for_status().map_err(|error| format!("CurseForge search failed: {error}"))?;
    let body: Value = response.json().await.map_err(|error| format!("Invalid CurseForge search response: {error}"))?;
    let hits = body.get("data").and_then(Value::as_array)
        .ok_or("CurseForge response did not contain search results")?;
    let mut results = Vec::new();
    for hit in hits {
        let Some(project_id) = hit.get("id").and_then(Value::as_u64) else { continue; };
        let project_id = project_id.to_string();
        let files = hit.get("latestFilesIndexes").and_then(Value::as_array).cloned().unwrap_or_default();
        let versions = files.iter()
            .filter_map(|file| {
                let id = file.get("fileId").and_then(Value::as_u64)?;
                let name = file.get("filename").or_else(||file.get("fileName"))
                    .and_then(Value::as_str).unwrap_or("Modpack release");
                Some(format!("{name} ({id})"))
            })
            .collect::<Vec<_>>();
        if versions.is_empty() { continue; }
        let default_version = files.iter()
            .find(|file| file.get("releaseType").and_then(Value::as_u64)==Some(1))
            .or_else(||files.first())
            .and_then(|file| {
                let id = file.get("fileId").and_then(Value::as_u64)?;
                let name = file.get("filename").or_else(||file.get("fileName"))
                    .and_then(Value::as_str).unwrap_or("Modpack release");
                Some(format!("{name} ({id})"))
            });
        results.push(json!({
            "project_id":project_id,
            "title":hit.get("name").and_then(Value::as_str).unwrap_or(""),
            "slug":hit.get("slug").and_then(Value::as_str).unwrap_or(""),
            "description":hit.get("summary").and_then(Value::as_str).unwrap_or(""),
            "downloads":hit.get("downloadCount").and_then(Value::as_u64).unwrap_or(0),
            "icon_url":hit.get("logo").and_then(|logo|logo.get("url")).and_then(Value::as_str),
            "versions":versions,
            "default_version":default_version,
            "project_url":format!("https://www.curseforge.com/minecraft/modpacks/{}",hit.get("slug").and_then(Value::as_str).unwrap_or(&project_id))
        }));
    }
    let count=results.len();
    Ok(json!({"results":results,"count":count}))
}

async fn available_minecraft_versions() -> Result<Vec<String>, String> {
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/1.0").build()
        .map_err(|e| format!("could not create Minecraft version client: {e}"))?;
    let manifest: Value = client.get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").send().await
        .map_err(|e| format!("could not fetch Minecraft version manifest: {e}"))?
        .error_for_status().map_err(|e| format!("Minecraft version manifest request failed: {e}"))?
        .json().await.map_err(|e| format!("invalid Minecraft version manifest: {e}"))?;
    let versions = manifest.get("versions").and_then(Value::as_array)
        .ok_or_else(|| "Minecraft version manifest contains no versions".to_owned())?;
    let releases = versions.iter()
        .filter(|version| version.get("type").and_then(Value::as_str) == Some("release"))
        .filter_map(|version| version.get("id").and_then(Value::as_str).map(str::to_owned))
        .take(100)
        .collect::<Vec<_>>();
    if releases.is_empty() { return Err("Minecraft version manifest contains no release versions".into()); }
    Ok(releases)
}

const UI_CACHE_SECONDS: u64 = 15 * 60;

/// Network data for the UI, cached because each request runs in a new process.
/// A stale copy is used when the services cannot be reached.
async fn ui_data(root: &Path) -> (Vec<Value>, Vec<String>, Vec<Value>) {
    let path = root.join("modules").join(ID).join("ui-cache.json");
    let cached: Option<(Vec<Value>, Vec<String>)> = fs::read(&path).ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let fresh = fs::metadata(&path).and_then(|meta| meta.modified()).ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age.as_secs() < UI_CACHE_SECONDS);
    if fresh && let Some((nodes, versions)) = cached.clone() {
        let installed = installed_modpack_nodes(root).await;
        return (nodes, versions, installed);
    }

    let (nodes, versions) = futures_util::future::join(featured_modpack_nodes(), available_minecraft_versions()).await;
    let loaded = nodes.iter().any(|node| node["type"] == "modpack_card");
    let (nodes, versions) = match versions {
        Ok(versions) if loaded => {
            if let (Some(dir), Ok(bytes)) = (path.parent(), serde_json::to_vec(&(&nodes, &versions))) {
                let _ = fs::create_dir_all(dir).and_then(|()| fs::write(&path, bytes));
            }
            (nodes, versions)
        }
        versions => cached.unwrap_or_else(|| (nodes, versions.unwrap_or_else(|_| vec!["1.21.11".to_owned()]))),
    };
    let installed = installed_modpack_nodes(root).await;
    (nodes, versions, installed)
}

async fn installed_modpack_nodes(root: &Path) -> Vec<Value> {
    let instances = match theseus_bridge::request(root, "instances.list", json!({})).await {
        Ok(Value::Array(instances)) => instances,
        Ok(_) => return vec![json!({"type":"text","id":"library-load-error","text":"Theseus returned an invalid installed-instance list."})],
        Err(error) => return vec![json!({"type":"text","id":"library-load-error","text":format!("Could not load installed modpacks from Theseus: {error}")})],
    };
    let mut cards = Vec::new();
    for metadata in instances {
        let Some(link) = metadata.get("link") else { continue };
        let is_modpack = link.get("modrinth_modpack").is_some()
            || link.get("server_project_modpack").is_some()
            || link.get("imported_modpack").is_some()
            || link.get("shared_instance").is_some();
        if !is_modpack { continue; }
        let Some(instance) = metadata.get("instance") else { continue };
        let Some(instance_id) = instance.get("id").and_then(Value::as_str) else { continue };
        let title = instance.get("name").and_then(Value::as_str).unwrap_or("Installed modpack");
        let content = metadata.get("applied_content_set");
        let game_version = content.and_then(|value| value.get("game_version")).and_then(Value::as_str).unwrap_or("Unknown Minecraft version");
        let loader = content.and_then(|value| value.get("loader")).and_then(Value::as_str).unwrap_or("Unknown loader");
        let loader_version = content.and_then(|value| value.get("loader_version")).and_then(Value::as_str).unwrap_or("");
        let loader_badge = if loader_version.is_empty() { loader.to_owned() } else { format!("{loader} {loader_version}") };
        let description = format!("Minecraft {game_version} · {loader_badge}");
        let mut badges = vec![format!("Minecraft {game_version}"), loader_badge];
        if instance.get("install_stage").is_some() {
            if let Some(stage) = instance.get("install_stage").and_then(Value::as_str) {
                badges.push(format!("Install: {stage}"));
            }
        }
        cards.push(json!({
            "type": "modpack_card",
            "id": format!("installed-{instance_id}"),
            "title": title,
            "description": description,
            "icon_data": null,
            "badges": badges,
            "versions": [],
            "version_labels": [],
            "action_label": "Play",
            "action": {
                "method": "minecraft.theseus.instances.launch",
                "params": {"instance_id": instance_id}
            }
        }));
    }
    if cards.is_empty() {
        cards.push(json!({"type":"text","id":"library-empty","text":"No installed modpacks yet. Browse Modrinth or install a local .mrpack to get started."}));
    }
    cards
}

async fn featured_modpack_nodes() -> Vec<Value> {
    // Keep the same curated order as the original pre-module Featured page.
    const FEATURED: &[&str] = &[
        "technical-electrical",
        "waddon1sperformancemodpack",
        "waddon1-and-rhysmcs-cobblemon-pack",
        "quantum-freedom",
        "hellminers",
    ];
    let client = match reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(_) => return vec![json!({"type":"text","id":"featured-load-error","text":"Could not initialise the Modrinth connection. Try again later."})],
    };
    let mut nodes = vec![
        json!({"type":"text","id":"featured-intro","text":"Hand-picked modpacks, ready to install"}),
    ];
    let packs = FEATURED.iter().map(|&slug| {
        let client = client.clone();
        async move {
        let mut cards = Vec::new();
        let project_response = match client.get(format!("https://api.modrinth.com/v2/project/{slug}")).send().await {
            Ok(response) => match response.error_for_status() { Ok(response) => response, Err(_) => return Vec::new() },
            Err(_) => return Vec::new(),
        };
        let project: Value = match project_response.json().await { Ok(project) => project, Err(_) => return Vec::new() };
        if project.get("project_type").and_then(Value::as_str) != Some("modpack") { return Vec::new(); }
        let versions_response = match client.get(format!("https://api.modrinth.com/v2/project/{slug}/version?include_changelog=false")).send().await {
            Ok(response) => match response.error_for_status() { Ok(response) => response, Err(_) => return Vec::new() },
            Err(_) => return Vec::new(),
        };
        let all_versions: Value = match versions_response.json().await { Ok(versions) => versions, Err(_) => return Vec::new() };
        let Some(all_versions) = all_versions.as_array() else { return Vec::new() };
        let usable = |version: &&Value| {
            let game_ok = version.get("game_versions").and_then(Value::as_array).is_some_and(|games| {
                games.iter().filter_map(Value::as_str).any(|game| {
                    let parts = game.split('.').map_while(|part| part.parse::<u32>().ok()).collect::<Vec<_>>();
                    !parts.is_empty() && parts.as_slice() >= &[1, 20, 1]
                })
            });
            let loader_ok = version.get("loaders").and_then(Value::as_array).is_some_and(|loaders| {
                loaders.iter().filter_map(Value::as_str).any(|loader| ["fabric","quilt","forge","neoforge"].contains(&loader))
            });
            game_ok && loader_ok
        };
        let supported_versions = all_versions.iter().filter(usable).take(60).collect::<Vec<_>>();
        if supported_versions.is_empty() { return Vec::new(); }
        let default_index = supported_versions.iter().position(|version| {
            version.get("version_type").and_then(Value::as_str) == Some("release")
                && version.get("game_versions").and_then(Value::as_array).is_some_and(|games|
                    games.iter().filter_map(Value::as_str).any(|game| game.starts_with("1.")))
        }).or_else(|| supported_versions.iter().position(|version|
            version.get("version_type").and_then(Value::as_str) == Some("release")))
            .unwrap_or(0);
        let default = supported_versions[default_index];
        let title = project.get("title").and_then(Value::as_str).unwrap_or(slug);
        let description = project.get("description").and_then(Value::as_str).unwrap_or("");
        let downloads = project.get("downloads").and_then(Value::as_u64);
        let latest_release = supported_versions.iter()
            .find(|version| version.get("version_type").and_then(Value::as_str) == Some("release"))
            .and_then(|version| version.get("version_number")).and_then(Value::as_str);
        let mut versions = Vec::new();
        let mut version_labels = Vec::new();
        for version in &supported_versions {
            let Some(number) = version.get("version_number").and_then(Value::as_str) else { continue };
            let games = version.get("game_versions").and_then(Value::as_array).map(|games| {
                games.iter().filter_map(Value::as_str)
                    .filter(|game| {
                        let parts = game.split('.').map_while(|part| part.parse::<u32>().ok()).collect::<Vec<_>>();
                        !parts.is_empty() && parts.as_slice() >= &[1, 20, 1][..]
                    }).collect::<Vec<_>>().join(", ")
            }).unwrap_or_default();
            let loaders = version.get("loaders").and_then(Value::as_array).map(|loaders| {
                loaders.iter().filter_map(Value::as_str).map(|loader| match loader {
                    "neoforge" => "NeoForge", "fabric" => "Fabric", "quilt" => "Quilt",
                    "forge" => "Forge", other => other,
                }).collect::<Vec<_>>().join(", ")
            }).unwrap_or_default();
            versions.push(version.get("id").and_then(Value::as_str).unwrap_or(number).to_owned());
            version_labels.push(format!("{number} - Minecraft {games} - {loaders}"));
        }
        if versions.is_empty() { return Vec::new(); }
        let selected_games = default.get("game_versions").and_then(Value::as_array).map(|games|
            games.iter().filter_map(Value::as_str).filter(|game| {
                let parts = game.split('.').map_while(|part| part.parse::<u32>().ok()).collect::<Vec<_>>();
                !parts.is_empty() && parts.as_slice() >= &[1, 20, 1][..]
            }).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let selected_loaders = default.get("loaders").and_then(Value::as_array).map(|loaders|
            loaders.iter().filter_map(Value::as_str).map(|loader| match loader {
                "neoforge" => "NeoForge", "fabric" => "Fabric", "quilt" => "Quilt",
                "forge" => "Forge", other => other,
            }).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let mut badges = Vec::new();
        if let Some(release) = latest_release { badges.push(format!("Latest release {release}")); }
        if !selected_games.is_empty() { badges.push(format!("Minecraft {selected_games}")); }
        if !selected_loaders.is_empty() { badges.push(selected_loaders); }
        let icon_data = if let Some(icon_url) = project.get("icon_url").and_then(Value::as_str).filter(|url| url.starts_with("https://")) {
            match client.get(icon_url).send().await {
                Ok(response) => match response.error_for_status() {
                    Ok(response) => match response.bytes().await {
                        Ok(bytes) => {
                            use base64::Engine as _;
                            Some(base64::engine::general_purpose::STANDARD.encode(bytes))
                        }
                        Err(_) => None,
                    },
                    Err(_) => None,
                },
                Err(_) => None,
            }
        } else { None };
        let default_version = versions.get(default_index).cloned();
        let mut install_params = json!({"location":{
            "type":"fromVersionId",
            "project_id":project.get("id").and_then(Value::as_str).unwrap_or(""),
            "version_id":default.get("id").and_then(Value::as_str).unwrap_or(""),
            "title":title,
            "icon_url":project.get("icon_url").cloned().unwrap_or(Value::Null)
        }});
        install_params["location"]["version_id"] = json!({"$selected_version":true});
        cards.push(json!({
            "type":"modpack_card",
            "id":format!("featured-{slug}"),
            "title":title,
            "description":description,
            "icon_data":icon_data,
            "downloads":downloads,
            "versions":versions,
            "version_labels":version_labels,
            "badges":badges,
            "default_version":default_version,
            "action":{"method":"minecraft.theseus.modpacks.install","params":install_params}
        }));
        cards.push(json!({
            "type":"link",
            "id":format!("featured-link-{slug}"),
            "label":"Modrinth",
            "url":format!("https://modrinth.com/modpack/{slug}")
        }));
            cards
        }
    });
    nodes.extend(futures_util::future::join_all(packs).await.into_iter().flatten());
    if nodes.len() == 1 {
        nodes.push(json!({"type":"text","id":"featured-empty","text":"Couldn't load the featured packs. Check your connection and reload the Minecraft module page."}));
    }
    nodes
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Ferrum Minecraft module: {error}");
        std::process::exit(1);
    }
}


#[cfg(test)]
mod instance_list_tests {
    use super::*;

    #[test]
    fn library_collection_excludes_vanilla_and_custom_instances() {
        assert!(!is_modpack_instance(&json!({"pack_name": ""})));
        assert!(!is_modpack_instance(&json!({"pack_name": "Custom instance"})));
        assert!(!is_modpack_instance(&json!({"pack_name": "  "})));
        assert!(is_modpack_instance(&json!({"pack_name": "Create: Above and Beyond"})));
    }
}
