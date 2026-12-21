//! Initial FME command-line entry point.
//! The CLI and Ferrum module use the same native FME manifest implementation.

#[path = "../fme.rs"]
mod fme;
#[path = "../fme_resolver.rs"]
mod fme_resolver;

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
    Ok(versions.into_iter().find(|version| {
        version.project_id == project_id
            && version.game_versions.iter().any(|item| item == minecraft)
            && version.loaders.iter().any(|item| item.eq_ignore_ascii_case(loader))
            && version.version_type != "archived"
    }))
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
    let key = std::env::var("CURSEFORGE_API_KEY")
        .map_err(|_| "CurseForge updates require CURSEFORGE_API_KEY to be set".to_string())?;
    let key = key.trim();
    if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
        return Err("CURSEFORGE_API_KEY is invalid".into());
    }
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
    println!("Ferrum Modpack Engine (FME)\n\nUSAGE:\n  fme --help\n  fme --version\n  fme manifest validate <ferrum-modpack.toml>\n  fme lock validate <ferrum-modpack.toml> <ferrum-modpack.lock>\n  fme lock verify <ferrum-modpack.toml> <ferrum-modpack.lock> <instance-directory>\n  fme install <ferrum-modpack.toml> <instance-directory>\n  fme modrinth search <query>\n  fme curseforge search <query>\n  fme mods list\n  fme mods update-policy\n  fme update check [--include-pinned]\n  fme update preview [--include-pinned]\n  fme update preview [--include-pinned]\n  fme mods pin <project-id|path>\n  fme mods unpin <project-id|path>");
}

fn run() -> Result<(), String> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => { usage(); Ok(()) }
        [provider, command, query @ ..] if provider == "modrinth" && command == "search" && !query.is_empty() => {
            let term = query.join(" ");
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            runtime.block_on(modrinth_search(&term))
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
            let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            let resolution = runtime.block_on(fme_resolver::resolve_manifest(&manifest))
                .map_err(|error| error.to_string())?;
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
