//! Initial FME command-line entry point.
//! The CLI and Ferrum module use the same native FME manifest implementation.

use ferrum_minecraft_module::{fme, fme_archive, fme_resolver, mrpack};

use std::{env, fs, process::ExitCode};

#[derive(serde::Deserialize)]
struct ModrinthSearchResponse {
    hits: Vec<ModrinthSearchHit>,
    total_hits: u32,
}
#[derive(serde::Deserialize)]
struct ModrinthSearchHit {
    slug: String,
    title: String,
    description: String,
    project_id: String,
    downloads: u64,
    follows: u64,
}

#[derive(serde::Deserialize)]
struct ModrinthProjectVersion {
    id: String,
    project_id: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    date_published: String,
}

async fn modrinth_latest_compatible(
    client: &reqwest::Client,
    project_id: &str,
    minecraft: &str,
    loader: &str,
) -> Result<Option<ModrinthProjectVersion>, String> {
    let endpoint = format!("https://api.modrinth.com/v2/project/{project_id}/version");
    let response = client.get(&endpoint).send().await
        .map_err(|error| format!("Modrinth version lookup failed for {project_id}: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Modrinth version lookup failed for {project_id}: {error}"))?;
    if response.content_length().is_some_and(|length| length > 4 * 1024 * 1024) {
        return Err(format!("Modrinth version list for {project_id} is unexpectedly large"));
    }
    let bytes = response.bytes().await
        .map_err(|error| format!("could not read Modrinth version list for {project_id}: {error}"))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(format!("Modrinth version list for {project_id} is unexpectedly large"));
    }
    let versions: Vec<ModrinthProjectVersion> = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid Modrinth version list for {project_id}: {error}"))?;
    let compatible = versions.into_iter().filter(|version| {
        version.project_id == project_id
            && version.game_versions.iter().any(|item| item == minecraft)
            && version.loaders.iter().any(|item| item.eq_ignore_ascii_case(loader))
            && version.version_type != "archived"
    }).collect::<Vec<_>>();
    Ok(compatible.iter().position(|item| item.version_type == "release")
        .or_else(|| compatible.iter().position(|item| item.version_type == "beta"))
        .or_else(|| compatible.iter().position(|item| item.version_type == "alpha"))
        .or_else(|| (!compatible.is_empty()).then_some(0))
        .map(|index| compatible.into_iter().nth(index).expect("selected compatible Modrinth version")))
}


#[derive(serde::Deserialize)]
struct CurseForgeEnvelope<T> { data: T }
#[derive(serde::Deserialize)]
struct CurseForgeUpdateFile {
    id: u64,
    #[serde(rename = "modId")]
    mod_id: u64,
    #[serde(rename = "fileName")]
    file_name: String,
    #[serde(default, rename = "gameVersions")]
    game_versions: Vec<String>,
    #[serde(default, rename = "modLoaderType")]
    mod_loader_type: Option<u32>,
    #[serde(default, rename = "releaseType")]
    release_type: u32,
}

async fn curseforge_latest_compatible(
    client: &reqwest::Client,
    project_id: &str,
    minecraft: &str,
    loader: &fme::Loader,
) -> Result<Option<CurseForgeUpdateFile>, String> {
    let key = fme_resolver::curseforge_api_key().map_err(|error| error.to_string())?;
    let project: u64 = project_id.parse().map_err(|_| format!("invalid CurseForge project ID: {project_id}"))?;
    let loader_type = match loader {
        fme::Loader::Forge => 1,
        fme::Loader::Fabric => 4,
        fme::Loader::Quilt => 5,
        fme::Loader::NeoForge => 6,
        fme::Loader::Vanilla => 0,
    };
    let endpoint = format!("https://api.curseforge.com/v1/mods/{project}/files");
    let mut request = client.get(&endpoint).header("x-api-key", key)
        .query(&[("gameVersion", minecraft), ("pageSize", "50"), ("sortField", "2"), ("sortOrder", "desc")]);
    if loader_type != 0 {
        request = request.query(&[("modLoaderType", loader_type.to_string())]);
    }
    let response = request.send().await
        .map_err(|error| format!("CurseForge update lookup failed for {project_id}: {error}"))?
        .error_for_status()
        .map_err(|error| format!("CurseForge update lookup failed for {project_id}: {error}"))?;
    let result: CurseForgeEnvelope<Vec<CurseForgeUpdateFile>> = response.json().await
        .map_err(|error| format!("invalid CurseForge file-list response: {error}"))?;
    Ok(result.data.into_iter().find(|file| {
        file.mod_id == project
            && file.game_versions.iter().any(|value| value == minecraft)
            && (loader_type == 0 || file.mod_loader_type.is_none_or(|actual| actual == loader_type))
            && file.release_type != 3
    }))
}

async fn check_updates(include_pinned: bool) -> Result<(), String> {
    let (manifest, _) = load_current_manifest()?;
    let targets = manifest.update_targets(include_pinned);
    let client = reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/FME")
        .https_only(true)
        .build()
        .map_err(|error| format!("could not create Modrinth client: {error}"))?;
    let loader = match &manifest.minecraft.loader {
        fme::Loader::Vanilla => "vanilla",
        fme::Loader::NeoForge => "neoforge",
        fme::Loader::Fabric => "fabric",
        fme::Loader::Quilt => "quilt",
        fme::Loader::Forge => "forge",
    };
    let mut updates = 0usize;
    let mut current = 0usize;
    let mut unsupported = 0usize;
    println!("Previewing updates for {} eligible mod(s)...", targets.len());
    for dependency in targets {
        match &dependency.provider {
            fme::Provider::Modrinth => {
                match modrinth_latest_compatible(&client, &dependency.project_id, &manifest.minecraft.version, loader).await? {
                    Some(latest) if latest.id != dependency.version_id => {
                        updates += 1;
                        println!("UPDATE AVAILABLE: {}  {} -> {} ({}, published {})",
                            dependency.project_id, dependency.version_id, latest.id,
                            latest.version_type, latest.date_published);
                    }
                    Some(_) => {
                        current += 1;
                        println!("UP TO DATE: {} ({})", dependency.project_id, dependency.version_id);
                    }
                    None => {
                        current += 1;
                        println!("NO COMPATIBLE RELEASE FOUND: {} (Minecraft {}, {})",
                            dependency.project_id, manifest.minecraft.version, loader);
                    }
                }
            }
            fme::Provider::CurseForge => {
                match curseforge_latest_compatible(&client, &dependency.project_id, &manifest.minecraft.version, &manifest.minecraft.loader).await? {
                    Some(latest) if latest.id.to_string() != dependency.version_id => {
                        updates += 1;
                        println!("UPDATE AVAILABLE: {}  {} -> {} ({})",
                            dependency.project_id, dependency.version_id, latest.id, latest.file_name);
                    }
                    Some(_) => {
                        current += 1;
                        println!("UP TO DATE: {} ({})", dependency.project_id, dependency.version_id);
                    }
                    None => {
                        current += 1;
                        println!("NO COMPATIBLE RELEASE FOUND: {} (Minecraft {})",
                            dependency.project_id, manifest.minecraft.version);
                    }
                }
            }
            fme::Provider::Direct => {
                unsupported += 1;
                println!("NOT CHECKED: {} (direct files have no provider update feed)", dependency.project_id);
            }
        }
    }
    let pinned_count = manifest.mods.iter().filter(|item| item.pinned && !include_pinned).count();
    println!("\nUpdate check: {updates} available, {current} unchanged/no compatible release, {unsupported} not checked, {pinned_count} pinned and skipped.");
    Ok(())
}


/// Apply compatible provider updates to an installed FME instance. Downloads
/// are verified in isolation; existing managed files and the old lockfile are
/// backed up until the updated manifest and artifacts have been published.
async fn apply_updates(instance_path: &str, include_pinned: bool) -> Result<(), String> {
    use std::path::{Component, Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    let (mut manifest, original_manifest_bytes) = load_current_manifest()?;
    let instance_root = Path::new(instance_path);
    let root_meta = fs::symlink_metadata(instance_root)
        .map_err(|error| format!("could not inspect instance directory: {error}"))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("instance directory must be a real directory, not a symbolic link".into());
    }

    let lock_path = instance_root.join(fme::LOCK_FILE);
    let old_lock_text = fs::read_to_string(&lock_path)
        .map_err(|error| format!("could not read existing instance lockfile {}: {error}", lock_path.display()))?;
    let old_lock = fme::Lockfile::parse(&old_lock_text).map_err(|issues| {
        issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
            .collect::<Vec<_>>().join("\\n")
    })?;
    let mut lock_issues = old_lock.validate_against(&manifest, &original_manifest_bytes);
    if lock_issues.is_empty() { lock_issues.extend(old_lock.verify_files(instance_root)); }
    if !lock_issues.is_empty() {
        return Err(format!("refusing to update an invalid or modified FME installation: {}",
            lock_issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                .collect::<Vec<_>>().join("; ")));
    }

    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/FME")
        .https_only(true).build().map_err(|error| format!("could not create provider client: {error}"))?;
    let loader = match &manifest.minecraft.loader {
        fme::Loader::Vanilla => "vanilla", fme::Loader::NeoForge => "neoforge",
        fme::Loader::Fabric => "fabric", fme::Loader::Quilt => "quilt", fme::Loader::Forge => "forge",
    };
    // Own the selected dependencies so the manifest can be mutated as updates are applied.
    let targets = manifest.update_targets(include_pinned).into_iter().cloned().collect::<Vec<_>>();
    let mut changed = Vec::new();
    for dependency in targets {
        let latest_id = match &dependency.provider {
            fme::Provider::Modrinth => modrinth_latest_compatible(
                &client, &dependency.project_id, &manifest.minecraft.version, loader
            ).await?.map(|version| version.id),
            fme::Provider::CurseForge => curseforge_latest_compatible(
                &client, &dependency.project_id, &manifest.minecraft.version, &manifest.minecraft.loader
            ).await?.map(|file| file.id.to_string()),
            fme::Provider::Direct => None,
        };
        if let Some(latest_id) = latest_id {
            if latest_id != dependency.version_id {
                if let Some(entry) = manifest.mods.iter_mut().find(|item| {
                    item.provider == dependency.provider && item.project_id == dependency.project_id
                }) {
                    println!("UPDATE: {:?} {}  {} -> {}", entry.provider, entry.project_id, entry.version_id, latest_id);
                    entry.version_id = latest_id;
                    changed.push(entry.project_id.clone());
                }
            }
        }
    }
    if changed.is_empty() {
        println!("No compatible updates are available.");
        return Ok(());
    }

    let (manifest, resolution) = fme_resolver::resolve_manifest_with_dependencies(&manifest)
        .await.map_err(|error| error.to_string())?;
    let manifest_text = toml::to_string_pretty(&manifest)
        .map_err(|error| format!("could not serialize updated manifest: {error}"))?;
    let manifest_bytes = manifest_text.as_bytes();

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?.as_nanos();
    let staging_root = instance_root.join(format!(".fme-update-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging_root)
        .map_err(|error| format!("could not create update staging directory: {error}"))?;
    if let Err(error) = fme_resolver::download_and_lock(
        &manifest, manifest_bytes, &resolution, &staging_root
    ).await {
        let _ = fs::remove_dir_all(&staging_root);
        return Err(format!("update download/verification failed; installed files were not changed: {error}"));
    }
    let staged_lock_path = staging_root.join(fme::LOCK_FILE);
    let backup_root = staging_root.join("backup");
    if let Err(error) = fs::create_dir(&backup_root) {
        let _ = fs::remove_dir_all(&staging_root);
        return Err(format!("could not create update rollback area: {error}"));
    }

    let mut backed_up: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut published: Vec<PathBuf> = Vec::new();
    let publish_result = (|| -> Result<(), String> {
        for (index, artifact) in resolution.artifacts.iter().enumerate() {
            let relative = Path::new(&artifact.destination);
            if relative.is_absolute() || relative.components().any(|part| !matches!(part, Component::Normal(_))) {
                return Err(format!("unsafe update destination: {}", artifact.destination));
            }
            let mut parent = instance_root.to_path_buf();
            let components = relative.components().collect::<Vec<_>>();
            for component in &components[..components.len().saturating_sub(1)] {
                parent.push(component.as_os_str());
                match fs::symlink_metadata(&parent) {
                    Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() =>
                        return Err(format!("unsafe update destination parent: {}", parent.display())),
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound =>
                        fs::create_dir(&parent).map_err(|error| format!("could not create destination directory: {error}"))?,
                    Err(error) => return Err(format!("could not inspect destination directory: {error}")),
                }
            }
            let destination = instance_root.join(relative);
            match fs::symlink_metadata(&destination) {
                Ok(meta) => {
                    if !old_lock.entries.iter().any(|entry| entry.path == artifact.destination) {
                        return Err(format!("refusing to overwrite an unmanaged file at {}", destination.display()));
                    }
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        return Err(format!("refusing to replace non-regular managed path: {}", destination.display()));
                    }
                    let backup = backup_root.join(format!("{index}.old"));
                    fs::rename(&destination, &backup)
                        .map_err(|error| format!("could not back up {}: {error}", destination.display()))?;
                    backed_up.push((destination.clone(), backup));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("could not inspect {}: {error}", destination.display())),
            }
            let staged = staging_root.join(relative);
            if !staged.is_file() { return Err(format!("verified staged artifact is missing: {}", artifact.destination)); }
            fs::rename(&staged, &destination)
                .map_err(|error| format!("could not publish updated {}: {error}", artifact.destination))?;
            published.push(destination);
        }

        let lock_backup = backup_root.join("old.lock");
        fs::rename(&lock_path, &lock_backup)
            .map_err(|error| format!("could not back up existing FME lockfile: {error}"))?;
        backed_up.push((lock_path.clone(), lock_backup));
        fs::rename(&staged_lock_path, &lock_path)
            .map_err(|error| format!("could not publish updated FME lockfile: {error}"))?;
        published.push(lock_path.clone());

        write_atomic(Path::new(fme::MANIFEST_FILE), manifest_bytes)
            .map_err(|error| format!("could not publish updated manifest: {error}"))?;
        Ok(())
    })();

    if let Err(error) = publish_result {
        for path in published.iter().rev() { let _ = fs::remove_file(path); }
        for (destination, backup) in backed_up.iter().rev() { let _ = fs::rename(backup, destination); }
        let _ = fs::remove_dir_all(&staging_root);
        return Err(format!("update failed; rollback was attempted: {error}"));
    }
    let _ = fs::remove_dir_all(&staging_root);
    println!("FME update applied successfully. Updated mods: {}. Locked files: {}.",
        changed.len(), resolution.artifacts.len());
    println!("  Lockfile: {}", lock_path.display());
    Ok(())
}


#[derive(serde::Deserialize)]
struct CurseForgeSearchResponse {
    data: Vec<CurseForgeSearchHit>,
    #[serde(default)]
    pagination: Option<CurseForgePagination>,
}
#[derive(serde::Deserialize)]
struct CurseForgePagination {
    #[serde(default, rename = "totalCount")]
    total_count: u64,
}
#[derive(serde::Deserialize)]
struct CurseForgeSearchHit {
    id: u64,
    name: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    summary: String,
    #[serde(default, rename = "downloadCount")]
    downloads: u64,
}

fn curseforge_key() -> Result<String, String> {
    fme_resolver::curseforge_api_key().map_err(|error| error.to_string())
}

async fn curseforge_search(query: &str) -> Result<(), String> {
    let key = curseforge_key()?;
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/FME")
        .https_only(true).build().map_err(|error| error.to_string())?;
    let response = client.get("https://api.curseforge.com/v1/mods/search")
        .header("x-api-key", key)
        .query(&[("gameId", "432"), ("classId", "6"), ("searchFilter", query), ("pageSize", "20")])
        .send().await.map_err(|error| format!("CurseForge search failed: {error}"))?
        .error_for_status().map_err(|error| format!("CurseForge search failed: {error}"))?;
    let result: CurseForgeSearchResponse = response.json().await
        .map_err(|error| format!("invalid CurseForge search response: {error}"))?;
    println!("CurseForge results: {} total", result.pagination.map(|p| p.total_count).unwrap_or(result.data.len() as u64));
    for hit in result.data {
        println!("{} (slug: {}, project ID: {})", hit.name, hit.slug, hit.id);
        println!("  Downloads: {} | {}", hit.downloads, hit.summary);
    }
    Ok(())
}


async fn curseforge_versions(project_id: &str) -> Result<(), String> {
    let key = curseforge_key()?;
    let project: u64 = project_id.parse().map_err(|_| "CurseForge versions requires a numeric project ID".to_string())?;
    if project == 0 { return Err("CurseForge project ID must be positive".into()); }
    let (manifest, _) = load_current_manifest()?;
    let loader_type = match &manifest.minecraft.loader {
        fme::Loader::Vanilla => 0,
        fme::Loader::Forge => 1,
        fme::Loader::Fabric => 4,
        fme::Loader::Quilt => 5,
        fme::Loader::NeoForge => 6,
    };
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/FME")
        .https_only(true).build().map_err(|error| error.to_string())?;
    let endpoint = format!("https://api.curseforge.com/v1/mods/{project}/files");
    let mut request = client.get(&endpoint).header("x-api-key", key)
        .query(&[("gameVersion", manifest.minecraft.version.as_str()), ("pageSize", "50"), ("sortField", "2"), ("sortOrder", "desc")]);
    if loader_type != 0 { request = request.query(&[("modLoaderType", loader_type.to_string())]); }
    let response = request.send().await
        .map_err(|error| format!("CurseForge version lookup failed: {error}"))?
        .error_for_status().map_err(|error| format!("CurseForge version lookup failed: {error}"))?;
    let envelope: CurseForgeEnvelope<Vec<CurseForgeUpdateFile>> = response.json().await
        .map_err(|error| format!("invalid CurseForge file-list response: {error}"))?;
    println!("Compatible CurseForge files for project {project} (Minecraft {}, {:?}):",
        manifest.minecraft.version, manifest.minecraft.loader);
    for file in envelope.data.into_iter().filter(|file| file.mod_id == project && file.game_versions.iter().any(|version| version == &manifest.minecraft.version)) {
        println!("{} | {} | {} | release type {}",
            file.id, file.file_name, file.game_versions.join(", "), file.release_type);
    }
    Ok(())
}

async fn curseforge_add(project_id: &str, file_id: Option<&str>) -> Result<(), String> {
    let key = curseforge_key()?;
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/FME")
        .https_only(true).build().map_err(|error| error.to_string())?;
    let project: u64 = if let Ok(value) = project_id.parse::<u64>() {
        value
    } else {
        let response = client.get("https://api.curseforge.com/v1/mods/search")
            .header("x-api-key", &key)
            .query(&[("gameId", "432"), ("classId", "6"), ("searchFilter", project_id), ("pageSize", "50")])
            .send().await.map_err(|error| format!("CurseForge project search failed: {error}"))?
            .error_for_status().map_err(|error| format!("CurseForge project search failed: {error}"))?
            .json::<CurseForgeSearchResponse>().await
            .map_err(|error| format!("invalid CurseForge project search response: {error}"))?;
        let exact = response.data.into_iter()
            .filter(|hit| hit.name.eq_ignore_ascii_case(project_id) || hit.slug.eq_ignore_ascii_case(project_id))
            .collect::<Vec<_>>();
        match exact.as_slice() {
            [hit] => hit.id,
            [] => return Err(format!("no exact CurseForge project named '{project_id}' was found; use 'fme curseforge search' first")),
            _ => return Err(format!("multiple CurseForge projects are named '{project_id}'; use the numeric project ID")),
        }
    };
    if project == 0 { return Err("CurseForge project ID must be positive".into()); }
    let (mut manifest, _) = load_current_manifest()?;
    if manifest.mods.iter().any(|item| item.provider == fme::Provider::CurseForge && item.project_id == project.to_string()) {
        return Err(format!("CurseForge project {project_id} is already in this pack"));
    }
    let selected = if let Some(file_id) = file_id {
        let file: u64 = file_id.parse().map_err(|_| "CurseForge file ID must be numeric".to_string())?;
        if file == 0 { return Err("CurseForge file ID must be positive".into()); }
        let endpoint = format!("https://api.curseforge.com/v1/mods/{project}/files/{file}");
        let response = client.get(&endpoint).header("x-api-key", &key).send().await
            .map_err(|error| format!("CurseForge file lookup failed: {error}"))?
            .error_for_status().map_err(|error| format!("CurseForge file lookup failed: {error}"))?;
        let envelope: CurseForgeEnvelope<CurseForgeUpdateFile> = response.json().await
            .map_err(|error| format!("invalid CurseForge file response: {error}"))?;
        envelope.data
    } else {
        let loader_type = match &manifest.minecraft.loader {
            fme::Loader::Vanilla => 0,
            fme::Loader::Forge => 1,
            fme::Loader::Fabric => 4,
            fme::Loader::Quilt => 5,
            fme::Loader::NeoForge => 6,
        };
        let endpoint = format!("https://api.curseforge.com/v1/mods/{project}/files");
        let mut request = client.get(&endpoint).header("x-api-key", &key)
            .query(&[("gameVersion", manifest.minecraft.version.as_str()), ("pageSize", "50"), ("sortField", "2"), ("sortOrder", "desc")]);
        if loader_type != 0 { request = request.query(&[("modLoaderType", loader_type.to_string())]); }
        let response = request.send().await
            .map_err(|error| format!("CurseForge compatible-file lookup failed: {error}"))?
            .error_for_status().map_err(|error| format!("CurseForge compatible-file lookup failed: {error}"))?;
        let envelope: CurseForgeEnvelope<Vec<CurseForgeUpdateFile>> = response.json().await
            .map_err(|error| format!("invalid CurseForge file-list response: {error}"))?;
        let mut files = envelope.data.into_iter().filter(|item| item.mod_id == project);
        files.find(|item| item.release_type == 1).or_else(|| files.next())
            .ok_or_else(|| format!("CurseForge project {project} has no compatible release in the first page; specify an exact file ID"))?
    };
    if selected.mod_id != project {
        return Err("CurseForge returned a file belonging to a different project".into());
    }
    if !selected.game_versions.iter().any(|version| version == &manifest.minecraft.version) {
        return Err(format!("Selected file does not support Minecraft {}", manifest.minecraft.version));
    }
    let loader_type = match &manifest.minecraft.loader {
        fme::Loader::Vanilla => None,
        fme::Loader::Forge => Some(1),
        fme::Loader::Fabric => Some(4),
        fme::Loader::Quilt => Some(5),
        fme::Loader::NeoForge => Some(6),
    };
    if loader_type.is_some_and(|expected| selected.mod_loader_type.is_some_and(|actual| actual != expected)) {
        return Err("Selected CurseForge file does not match the pack loader".into());
    }
    if selected.file_name.is_empty() || selected.file_name.len() > 255
        || selected.file_name.contains('/') || selected.file_name.contains('\\')
        || selected.file_name.chars().any(char::is_control) {
        return Err("CurseForge returned an unsafe filename".into());
    }
    let path = format!("mods/{}", selected.file_name);
    if manifest.mods.iter().any(|item| item.path.eq_ignore_ascii_case(&path)) {
        return Err(format!("destination already exists in manifest: {path}"));
    }
    manifest.mods.push(fme::ModDependency {
        enabled: true,
        provider: fme::Provider::CurseForge,
        project_id: project.to_string(),
        version_id: selected.id.to_string(),
        path,
        direct_url: None,
        expected_size: None,
        expected_hashes: Default::default(),
        side: fme::ModSide::Both,
        required: true,
        pinned: false,
    });
    let contents = toml::to_string_pretty(&manifest)
        .map_err(|error| format!("could not serialize FME manifest: {error}"))?;
    write_atomic(std::path::Path::new(fme::MANIFEST_FILE), contents.as_bytes())?;
    println!("Added CurseForge project {project} file {} to {}.", selected.id, manifest.pack.name);
    Ok(())
}

async fn modrinth_search(query: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/FME")
        .https_only(true)
        .build()
        .map_err(|error| format!("could not create Modrinth client: {error}"))?;
    let response = client.get("https://api.modrinth.com/v2/search")
        .query(&[("query", query), ("limit", "20")])
        .send().await
        .map_err(|error| format!("Modrinth search failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Modrinth search failed: {error}"))?;
    let result: ModrinthSearchResponse = response.json().await
        .map_err(|error| format!("invalid Modrinth search response: {error}"))?;
    println!("Modrinth results: {} total", result.total_hits);
    for hit in result.hits {
        println!("{} ({})", hit.title, hit.slug);
        println!("  Project ID: {} | Downloads: {} | Follows: {}", hit.project_id, hit.downloads, hit.follows);
        println!("  {}", hit.description);
    }
    Ok(())
}

fn load_current_manifest() -> Result<(fme::Manifest, Vec<u8>), String> {
    let path = std::path::Path::new(fme::MANIFEST_FILE);
    let bytes = fs::read(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let source = std::str::from_utf8(&bytes)
        .map_err(|error| format!("{} is not UTF-8: {error}", path.display()))?;
    let manifest = fme::Manifest::parse(source).map_err(|issues| {
        issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
            .collect::<Vec<_>>().join("\n")
    })?;
    Ok((manifest, bytes))
}

fn list_mods() -> Result<(), String> {
    let (manifest, _) = load_current_manifest()?;
    if manifest.mods.is_empty() {
        println!("No mods are declared in this FME project.");
        return Ok(());
    }
    for item in &manifest.mods {
        println!("{:?}: {} @ {} -> {} ({:?}, required: {}, pinned: {})",
            item.provider, item.project_id, item.version_id, item.path, item.side, item.required, item.pinned);
    }
    println!("{} mod dependencies", manifest.mods.len());
    Ok(())
}


fn show_update_policy() -> Result<(), String> {
    let (manifest, _) = load_current_manifest()?;
    let eligible = manifest.update_targets(false);
    let pinned = manifest.mods.iter().filter(|item| item.pinned).collect::<Vec<_>>();
    println!("Automatic update candidates: {}", eligible.len());
    for item in eligible {
        println!("  {:?}: {} @ {}", item.provider, item.project_id, item.version_id);
    }
    println!("Pinned and excluded: {}", pinned.len());
    for item in pinned {
        println!("  {:?}: {} @ {} (pinned)", item.provider, item.project_id, item.version_id);
    }
    Ok(())
}

fn write_atomic(path: &std::path::Path, contents: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("fme-file");
    let temporary = parent.join(format!(".{name}.fme-{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)
            .map_err(|error| format!("could not create temporary file {}: {error}", temporary.display()))?;
        file.write_all(contents).map_err(|error| format!("could not write temporary file: {error}"))?;
        file.sync_all().map_err(|error| format!("could not sync temporary file: {error}"))?;
        fs::rename(&temporary, path).map_err(|error| format!("could not replace {}: {error}", path.display()))?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

fn set_mod_pin(identifier: &str, pinned: bool) -> Result<(), String> {
    let (mut manifest, _) = load_current_manifest()?;
    let matches = manifest.mods.iter().enumerate().filter(|(_, item)| {
        item.project_id.eq_ignore_ascii_case(identifier)
            || item.path.eq_ignore_ascii_case(identifier)
            || std::path::Path::new(&item.path).file_name()
                .and_then(|name| name.to_str()).is_some_and(|name| name.eq_ignore_ascii_case(identifier))
    }).map(|(index, _)| index).collect::<Vec<_>>();
    if matches.is_empty() {
        return Err(format!("no mod matches '{identifier}' (use its project ID or manifest path)"));
    }
    if matches.len() > 1 {
        let choices = matches.iter().map(|index| {
            let item = &manifest.mods[*index];
            format!("{:?}: {} ({})", item.provider, item.project_id, item.path)
        }).collect::<Vec<_>>().join("\n  ");
        return Err(format!("'{identifier}' matches multiple mods; use a project ID or path:\n  {choices}"));
    }
    let item = &mut manifest.mods[matches[0]];
    if item.pinned == pinned {
        println!("{} is already {}.", item.project_id, if pinned { "pinned" } else { "un-pinned" });
        return Ok(());
    }
    item.pinned = pinned;
    let manifest_text = toml::to_string_pretty(&manifest)
        .map_err(|error| format!("could not serialize manifest: {error}"))?;
    let manifest_bytes = manifest_text.as_bytes();

    // Keep an existing lockfile tied to the newly serialized manifest. Pinning
    // changes update policy, not the selected artifact or its integrity metadata.
    let lock_path = std::path::Path::new(fme::LOCK_FILE);
    let mut updated_lock = None;
    if lock_path.exists() {
        let lock_text = fs::read_to_string(lock_path)
            .map_err(|error| format!("could not read {}: {error}", lock_path.display()))?;
        let mut lock = fme::Lockfile::parse(&lock_text).map_err(|issues| {
            issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                .collect::<Vec<_>>().join("\n")
        })?;
        lock.manifest_sha256 = fme::sha256_hex(manifest_bytes);
        let issues = lock.validate_against(&manifest, manifest_bytes);
        if !issues.is_empty() {
            return Err(format!("existing lockfile does not match the updated manifest: {}",
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("; ")));
        }
        updated_lock = Some(lock.to_toml().map_err(|issues| {
            issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                .collect::<Vec<_>>().join("\\n")
        })?);
    }

    write_atomic(std::path::Path::new(fme::MANIFEST_FILE), manifest_bytes)?;
    if let Some(lock_text) = updated_lock {
        write_atomic(lock_path, lock_text.as_bytes())
            .map_err(|error| format!("manifest updated, but lockfile refresh failed: {error}"))?;
    }
    println!("{} {}.", manifest.mods[matches[0]].project_id,
        if pinned { "pinned; automatic updates disabled" } else { "unpinned; updates enabled" });
    Ok(())
}

fn usage() {
    println!("Ferrum Modpack Engine (FME)\n\nUSAGE:\n  fme --help\n  fme --version\n  fme manifest validate <ferrum-modpack.toml>\n  fme lock validate <ferrum-modpack.toml> <ferrum-modpack.lock>\n  fme lock verify <ferrum-modpack.toml> <ferrum-modpack.lock> <instance-directory>\n  fme install <ferrum-modpack.toml> <instance-directory>\n  fme import mrpack <archive.mrpack> <new-project-directory>\n  fme import curseforge <archive.zip> <new-project-directory>\n  fme export mrpack <project-directory> <archive.mrpack>\n  fme export curseforge <project-directory> <archive.zip>\n  fme modrinth search <query>\n  fme curseforge search <query>\n  fme curseforge versions <project-id>\n  fme curseforge add <project-id|name|slug> [file-id]\n  fme mods list\n  fme mods update-policy\n  fme update check [--include-pinned]\n  fme update preview [--include-pinned]\n  fme update apply <instance-directory> [--include-pinned]\n  fme mods pin <project-id|path>\n  fme mods unpin <project-id|path>");
}

fn run() -> Result<(), String> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => { usage(); Ok(()) }
        [group, format, project, destination] if group == "export" && format == "mrpack" => {
            let summary = fme_archive::export_mrpack(
                std::path::Path::new(project), std::path::Path::new(destination)
            )?;
            println!("Exported {} ({} mods, {} override files) to {}",
                summary.format, summary.mod_count, summary.override_files, summary.archive_path);
            Ok(())
        }
        [group, format, project, destination] if group == "export" && format == "curseforge" => {
            let summary = fme_archive::export_curseforge(
                std::path::Path::new(project), std::path::Path::new(destination)
            )?;
            println!("Exported {} ({} mods, {} override files) to {}",
                summary.format, summary.mod_count, summary.override_files, summary.archive_path);
            Ok(())
        }
        [group, format, archive, destination] if group == "import" && format == "mrpack" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            let result = runtime.block_on(fme_archive::import_mrpack(
                std::path::Path::new(archive), std::path::Path::new(destination)
            ))?;
            println!("Imported {} ({} mods, {} override files) into {}",
                result.name, result.mod_count, result.override_files, result.project_path);
            Ok(())
        }
        [group, format, archive, destination] if group == "import" && format == "curseforge" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            let result = runtime.block_on(fme_archive::import_curseforge(
                std::path::Path::new(archive), std::path::Path::new(destination), None
            ))?;
            println!("Imported {} ({} mods, {} override files) into {}",
                result.name, result.mod_count, result.override_files, result.project_path);
            Ok(())
        }
        [provider, command, query @ ..] if provider == "modrinth" && command == "search" && !query.is_empty() => {
            let term = query.join(" ");
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(modrinth_search(&term))
        }
        [provider, command, query @ ..] if provider == "curseforge" && command == "search" && !query.is_empty() => {
            let term = query.join(" ");
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(curseforge_search(&term))
        }
        [provider, command, project] if provider == "curseforge" && command == "versions" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(curseforge_versions(project))
        }
        [provider, command, project] if provider == "curseforge" && command == "add" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(curseforge_add(project, None))
        }
        [provider, command, project, file] if provider == "curseforge" && command == "add" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(curseforge_add(project, Some(file)))
        }
        [group, command] if group == "mods" && command == "list" => list_mods(),
        [command, subcommand] if command == "update" && (subcommand == "check" || subcommand == "preview") => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(check_updates(false))
        }
        [command, subcommand, flag] if command == "update" && (subcommand == "check" || subcommand == "preview") && flag == "--include-pinned" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(check_updates(true))
        }
        [command, subcommand, instance] if command == "update" && subcommand == "apply" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(apply_updates(instance, false))
        }
        [command, subcommand, instance, flag] if command == "update" && subcommand == "apply" && flag == "--include-pinned" => {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(apply_updates(instance, true))
        }
        [group, command] if group == "mods" && command == "update-policy" => show_update_policy(),
        [group, command, identifier @ ..] if group == "mods" && (command == "pin" || command == "unpin") && identifier.len() == 1 => {
            set_mod_pin(&identifier[0], command == "pin")
        }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("fme {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [group, command, path] if group == "manifest" && command == "validate" => {
            let contents = fs::read_to_string(path)
                .map_err(|error| format!("could not read {path}: {error}"))?;
            match fme::Manifest::parse(&contents) {
                Ok(manifest) => {
                    println!("Valid FME manifest");
                    println!("  Pack: {} ({})", manifest.pack.name, manifest.pack.id);
                    println!("  Version: {}", manifest.pack.version);
                    println!("  Minecraft: {}", manifest.minecraft.version);
                    println!("  Loader: {:?}", manifest.minecraft.loader);
                    println!("  Mod dependencies: {}", manifest.mods.len());
                    Ok(())
                }
                Err(issues) => {
                    for issue in issues {
                        eprintln!("{}: {}", issue.field, issue.message);
                    }
                    Err("manifest validation failed".into())
                }
            }
        }
        [command, manifest_path, instance_path] if command == "install" => {
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not read {manifest_path}: {error}"))?;
            let manifest_text = std::str::from_utf8(&manifest_bytes)
                .map_err(|error| format!("manifest is not UTF-8: {error}"))?;
            let mut manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            let (expanded_manifest, resolution) = runtime.block_on(
                fme_resolver::resolve_manifest_with_dependencies(&manifest)
            ).map_err(|error| error.to_string())?;
            if expanded_manifest != manifest {
                manifest = expanded_manifest;
                let updated = toml::to_string_pretty(&manifest)
                    .map_err(|error| format!("could not serialize expanded manifest: {error}"))?;
                write_atomic(std::path::Path::new(manifest_path), updated.as_bytes())?;
                println!("Added required CurseForge dependencies to {}.", manifest_path);
            }
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not reread {manifest_path}: {error}"))?;
            if !resolution.notices.is_empty() {
                for notice in &resolution.notices {
                    eprintln!("dependency notice: {} ({:?})", notice.kind, notice.project_id);
                }
                if resolution.notices.iter().any(|notice| notice.kind == "required_not_pinned") {
                    return Err("required dependencies must be pinned in the manifest before installation".into());
                }
            }
            println!("Downloading {} resolved mod files (up to 4 concurrently)...", resolution.artifacts.len());
            let lock = runtime.block_on(fme_resolver::download_and_lock(
                &manifest, &manifest_bytes, &resolution, std::path::Path::new(instance_path)
            )).map_err(|error| error.to_string())?;
            println!("FME installation completed");
            println!("  Verified files: {}", lock.entries.len());
            println!("  Lockfile: {}", std::path::Path::new(instance_path).join(fme::LOCK_FILE).display());
            Ok(())
        }
        [group, command, manifest_path, lock_path]
            if group == "lock" && command == "validate" =>
        {
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not read {manifest_path}: {error}"))?;
            let manifest_text = std::str::from_utf8(&manifest_bytes)
                .map_err(|error| format!("manifest is not UTF-8: {error}"))?;
            let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let lock_text = fs::read_to_string(lock_path)
                .map_err(|error| format!("could not read {lock_path}: {error}"))?;
            let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let issues = lock.validate_against(&manifest, &manifest_bytes);
            if issues.is_empty() {
                println!("Valid FME lockfile");
                println!("  Pack: {} ({})", manifest.pack.name, manifest.pack.id);
                println!("  Locked files: {}", lock.entries.len());
                println!("  Manifest SHA-256: {}", lock.manifest_sha256);
                Ok(())
            } else {
                for issue in issues {
                    eprintln!("{}: {}", issue.field, issue.message);
                }
                Err("lockfile validation failed".into())
            }
        }
        [group, command, manifest_path, lock_path, instance_path]
            if group == "lock" && command == "verify" =>
        {
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not read {manifest_path}: {error}"))?;
            let manifest_text = std::str::from_utf8(&manifest_bytes)
                .map_err(|error| format!("manifest is not UTF-8: {error}"))?;
            let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let lock_text = fs::read_to_string(lock_path)
                .map_err(|error| format!("could not read {lock_path}: {error}"))?;
            let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let mut issues = lock.validate_against(&manifest, &manifest_bytes);
            if issues.is_empty() {
                issues.extend(lock.verify_files(std::path::Path::new(instance_path)));
            }
            if issues.is_empty() {
                println!("FME lockfile and installed files verified");
                println!("  Verified files: {}", lock.entries.len());
                Ok(())
            } else {
                for issue in issues {
                    eprintln!("{}: {}", issue.field, issue.message);
                }
                Err("FME lock verification failed".into())
            }
        }
        _ => {
            usage();
            Err("unknown or incomplete command".into())
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("fme: {message}");
            ExitCode::FAILURE
        }
    }
}