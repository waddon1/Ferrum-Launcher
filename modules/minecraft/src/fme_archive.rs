//! Native archive import adapters for Ferrum Modpack Engine.
//!
//! Imports create a native FME project directly. Packwiz is not used as an
//! intermediate representation.

use crate::fme::{
    Loader, Manifest, ModDependency, ModSide, PackMetadata, Provider, MANIFEST_SCHEMA,
    MANIFEST_FILE,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const MAX_EXPANDED_BYTES: u64 = 10 * 1024 * 1024 * 1024;

#[derive(Serialize)]
pub struct ImportSummary {
    pub format: &'static str,
    pub name: String,
    pub version: String,
    pub minecraft_version: String,
    pub loader: String,
    pub mod_count: usize,
    pub override_files: usize,
    pub project_path: String,
}

fn safe_archive_path(value: &str) -> Result<(), String> {
    if value.is_empty() || value.starts_with('/') || value.starts_with('\\')
        || value.contains('\\') || value.contains(':')
        || value.chars().any(char::is_control)
        || value.split('/').any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(format!("archive contains an unsafe path: {value}"));
    }
    Ok(())
}

fn safe_project_id(value: &str) -> String {
    let mut id = value.to_ascii_lowercase().chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .collect::<String>();
    while id.contains("--") { id = id.replace("--", "-"); }
    let id = id.trim_matches('-').to_string();
    if id.is_empty() { "imported-modpack".into() } else { id.chars().take(128).collect() }
}

fn loader(name: &str) -> Result<Loader, String> {
    match name {
        "vanilla" => Ok(Loader::Vanilla),
        "fabric" => Ok(Loader::Fabric),
        "quilt" => Ok(Loader::Quilt),
        "forge" => Ok(Loader::Forge),
        "neoforge" => Ok(Loader::NeoForge),
        _ => Err(format!("unsupported Minecraft loader: {name}")),
    }
}

async fn resolve_modrinth_hash(
    client: &reqwest::Client,
    hash: &str,
    algorithm: &str,
    expected_path: &str,
) -> Result<(String, String), String> {
    let url = format!("{MODRINTH_API}/version_file/{hash}");
    let response = client.get(url).query(&[("algorithm", algorithm)]).send().await
        .map_err(|e| format!("Modrinth hash lookup failed for {expected_path}: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Modrinth could not identify {expected_path} by its {algorithm} hash: {e}"))?;
    let value: Value = response.json().await
        .map_err(|e| format!("Modrinth returned invalid hash lookup data for {expected_path}: {e}"))?;
    let project_id = value.get("project_id").and_then(Value::as_str)
        .ok_or_else(|| format!("Modrinth did not return a project ID for {expected_path}"))?;
    let version_id = value.get("id").and_then(Value::as_str)
        .ok_or_else(|| format!("Modrinth did not return a version ID for {expected_path}"))?;
    let files = value.get("files").and_then(Value::as_array)
        .ok_or_else(|| format!("Modrinth did not return file metadata for {expected_path}"))?;
    let matches = files.iter().any(|file| {
        let filename_matches = file.get("filename").and_then(Value::as_str)
            .is_some_and(|filename| Path::new(filename).file_name() == Path::new(expected_path).file_name());
        let hash_matches = file.get("hashes").and_then(|hashes| hashes.get(algorithm))
            .and_then(Value::as_str).is_some_and(|actual| actual.eq_ignore_ascii_case(hash));
        filename_matches && hash_matches
    });
    if !matches {
        return Err(format!("Modrinth hash lookup did not match the requested file {expected_path}"));
    }
    Ok((project_id.to_owned(), version_id.to_owned()))
}

/// Import a Modrinth .mrpack as a native FME project directory.
pub async fn import_mrpack(archive_path: &Path, project_path: &Path) -> Result<ImportSummary, String> {
    let mrpack = crate::mrpack::load_manifest(archive_path)?;
    let (loader_name, loader_version) = crate::mrpack::loader_info(&mrpack.dependencies)?;
    let target_loader = loader(&loader_name)?;
    if !project_path.is_absolute() {
        return Err("FME project destination must be an absolute path".into());
    }
    match fs::symlink_metadata(project_path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() =>
            return Err("FME project destination must be a real directory".into()),
        Ok(_) if fs::read_dir(project_path).map_err(|e| e.to_string())?.next().is_some() =>
            return Err("FME project destination must be empty".into()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("could not inspect project destination: {error}")),
    }
    let parent = project_path.parent().ok_or("FME project destination has no parent")?;
    fs::create_dir_all(parent).map_err(|e| format!("could not create project parent: {e}"))?;
    let parent_meta = fs::symlink_metadata(parent).map_err(|e| e.to_string())?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err("FME project parent must be a real directory".into());
    }

    let client = reqwest::Client::builder().user_agent("Ferrum-Modpack-Engine/0.1").build()
        .map_err(|e| format!("could not create Modrinth client: {e}"))?;
    let mut mods = Vec::with_capacity(mrpack.files.len());
    let mut destinations = HashSet::new();
    for item in &mrpack.files {
        safe_archive_path(&item.path)?;
        if !destinations.insert(item.path.to_ascii_lowercase()) {
            return Err(format!("duplicate managed destination: {}", item.path));
        }
        let (algorithm, hash) = if let Some(hash) = item.hashes.sha1.as_deref() {
            ("sha1", hash)
        } else if let Some(hash) = item.hashes.sha512.as_deref() {
            ("sha512", hash)
        } else {
            return Err(format!("no supported hash for {}", item.path));
        };
        let (project_id, version_id) = resolve_modrinth_hash(&client, hash, algorithm, &item.path).await?;
        let side = match item.env.as_ref() {
            Some(env) if env.client.as_deref() == Some("unsupported") => ModSide::Server,
            Some(env) if env.server.as_deref() == Some("unsupported") => ModSide::Client,
            _ => ModSide::Both,
        };
        mods.push(ModDependency {
            provider: Provider::Modrinth,
            project_id,
            version_id,
            path: item.path.clone(),
            side,
            required: true,
            pinned: false,
        });
    }

    let manifest = Manifest {
        schema: MANIFEST_SCHEMA,
        pack: PackMetadata {
            id: safe_project_id(&mrpack.version_id),
            name: mrpack.name.clone(),
            version: mrpack.version_id.clone(),
            summary: mrpack.summary.clone(),
            authors: Vec::new(),
        },
        minecraft: crate::fme::MinecraftTarget {
            version: mrpack.dependencies.minecraft.clone(),
            loader: target_loader,
        },
        mods,
    };
    let issues = manifest.validate();
    if !issues.is_empty() {
        return Err(issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("\\n"));
    }
    let manifest_text = toml::to_string_pretty(&manifest)
        .map_err(|e| format!("could not serialize native FME manifest: {e}"))?;

    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?.as_nanos();
    let staging = parent.join(format!(".fme-mrpack-import-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging).map_err(|e| format!("could not create import staging directory: {e}"))?;
    let result = (|| -> Result<usize, String> {
        let archive_file = fs::File::open(archive_path).map_err(|e| format!("could not reopen mrpack: {e}"))?;
        let mut archive = ZipArchive::new(archive_file).map_err(|_| "mrpack is not a valid ZIP archive".to_owned())?;
        let mut extracted = 0u64;
        let mut override_count = 0usize;
        let mut seen = destinations.clone();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| format!("could not read mrpack entry: {e}"))?;
            let name = entry.name().to_owned();
            let prefix = ["overrides/", "client-overrides/", "server-overrides/"]
                .into_iter().find(|prefix| name.starts_with(prefix));
            let Some(prefix) = prefix else { continue };
            if entry.is_dir() { continue; }
            safe_archive_path(&name)?;
            if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
                return Err(format!("override symbolic links are not permitted: {name}"));
            }
            let relative = &name[prefix.len()..];
            safe_archive_path(relative)?;
            let destination = if prefix == "overrides/" { relative.to_owned() }
                else { format!("{prefix}{relative}") };
            if !seen.insert(destination.to_ascii_lowercase()) {
                return Err(format!("override collides with another archive file: {destination}"));
            }
            extracted = extracted.checked_add(entry.size()).ok_or("override size overflow")?;
            if extracted > MAX_EXPANDED_BYTES { return Err("override content exceeds the 10 GiB limit".into()); }
            let target = staging.join(&destination);
            let target_parent = target.parent().ok_or("override destination has no parent")?;
            fs::create_dir_all(target_parent).map_err(|e| format!("could not create override directory: {e}"))?;
            let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&target)
                .map_err(|e| format!("could not create override {destination}: {e}"))?;
            let copied = std::io::copy(&mut entry, &mut output)
                .map_err(|e| format!("could not extract override {destination}: {e}"))?;
            if copied != entry.size() { return Err(format!("override size mismatch: {destination}")); }
            output.sync_all().map_err(|e| e.to_string())?;
            override_count += 1;
        }
        let manifest_path = staging.join(MANIFEST_FILE);
        let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&manifest_path)
            .map_err(|e| format!("could not create native manifest: {e}"))?;
        output.write_all(manifest_text.as_bytes()).and_then(|_| output.sync_all())
            .map_err(|e| format!("could not write native manifest: {e}"))?;
        Ok(override_count)
    })();
    let override_files = match result {
        Ok(count) => count,
        Err(error) => { let _ = fs::remove_dir_all(&staging); return Err(error); }
    };

    if project_path.exists() {
        let mut entries = fs::read_dir(project_path).map_err(|e| e.to_string())?;
        if entries.next().is_some() {
            let _ = fs::remove_dir_all(&staging);
            return Err("FME project destination became non-empty during import".into());
        }
        fs::remove_dir(project_path).map_err(|e| format!("could not prepare empty destination: {e}"))?;
    }
    if let Err(error) = fs::rename(&staging, project_path) {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("could not publish imported FME project: {error}"));
    }

    Ok(ImportSummary {
        format: "mrpack",
        name: mrpack.name,
        version: mrpack.version_id,
        minecraft_version: mrpack.dependencies.minecraft,
        loader: loader_name,
        mod_count: manifest.mods.len(),
        override_files,
        project_path: project_path.to_string_lossy().into_owned(),
    })
}
