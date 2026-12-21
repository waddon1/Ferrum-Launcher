//! Packwiz-to-FME project conversion for the Minecraft module.
use crate::fme::{self, Loader, Manifest, ModDependency, ModSide, PackMetadata, Provider, MANIFEST_FILE, MANIFEST_SCHEMA};
use serde::Deserialize;
use std::{collections::HashSet, fs, path::{Component, Path, PathBuf}};
use zip::ZipArchive;

const MAX_ARCHIVE_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 1024 * 1024;

#[derive(Deserialize)]
struct PackwizIndex {
    #[serde(default)]
    files: Vec<PackwizIndexEntry>,
}
#[derive(Deserialize)]
struct PackwizIndexEntry {
    file: String,
    #[serde(default)]
    metafile: Option<bool>,
    #[serde(default)]
    alias: Option<String>,
}

#[derive(serde::Serialize)]
pub struct ImportSummary {
    pub format: &'static str,
    pub name: String,
    pub version: String,
    pub minecraft_version: String,
    pub loader: String,
    pub mod_count: usize,
    pub override_files: usize,
    pub unmanaged_local_mods: usize,
    pub warnings: Vec<String>,
    pub project_path: String,
}

fn safe_relative(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && !value.contains('\\')
        && !value.contains(':') && !value.chars().any(char::is_control)
        && !value.starts_with('/') && !value.ends_with('/')
        && Path::new(value).components().all(|part| matches!(part, Component::Normal(_)))
        && value.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

fn safe_id(value: &str) -> String {
    let id = value.to_ascii_lowercase().chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .collect::<String>();
    let id = id.trim_matches(['-', '.']).chars().take(128).collect::<String>();
    if id.is_empty() { "imported-pack".into() } else { id }
}

fn loader(pack: &crate::packwiz::Pack) -> Result<(Loader, Option<String>, &'static str), String> {
    let versions = &pack.versions;
    let selected = [
        ("neoforge", versions.neoforge.as_ref()),
        ("forge", versions.forge.as_ref()),
        ("fabric", versions.fabric.as_ref()),
        ("quilt", versions.quilt.as_ref()),
    ].into_iter().find_map(|(name, version)| version.as_ref().map(|v| (name, v.to_string())));
    match selected {
        Some(("neoforge", version)) => Ok((Loader::NeoForge, Some(version), "neoforge")),
        Some(("forge", version)) => Ok((Loader::Forge, Some(version), "forge")),
        Some(("fabric", version)) => Ok((Loader::Fabric, Some(version), "fabric")),
        Some(("quilt", version)) => Ok((Loader::Quilt, Some(version), "quilt")),
        _ => Ok((Loader::Vanilla, None, "vanilla")),
    }
}

fn side(value: Option<&str>) -> ModSide {
    match value.unwrap_or("both").to_ascii_lowercase().as_str() {
        "client" => ModSide::Client,
        "server" => ModSide::Server,
        _ => ModSide::Both,
    }
}

fn copy_file(source: &Path, destination: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(source).map_err(|e| format!("could not inspect {}: {e}", source.display()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!("Packwiz entry is not a regular file: {}", source.display()));
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("could not create destination directory: {e}"))?;
    }
    fs::copy(source, destination).map_err(|e| format!("could not copy {}: {e}", source.display()))?;
    Ok(())
}

fn import_folder(root: &Path, destination: &Path) -> Result<ImportSummary, String> {
    if !destination.is_absolute() { return Err("FME destination must be an absolute path".into()); }
    crate::packwiz::validate(root).map_err(|e| format!("Packwiz validation failed: {e:#}"))?;
    let pack = crate::packwiz::open(root).map_err(|e| format!("could not open Packwiz project: {e:#}"))?;
    let index_path = root.join(&pack.index.file);
    let index_bytes = fs::read(&index_path).map_err(|e| format!("could not read Packwiz index: {e}"))?;
    let index: PackwizIndex = toml::from_str(std::str::from_utf8(&index_bytes).map_err(|e| e.to_string())?)
        .map_err(|e| format!("could not parse Packwiz index: {e}"))?;
    if index.files.len() > 50_000 { return Err("Packwiz index contains too many entries".into()); }

    let (target_loader, loader_version, loader_name) = loader(&pack)?;
    let mut converted_mod_count = 0usize;
    let mut mods = Vec::new();
    let mut warnings = Vec::new();
    let mut unmanaged_local_mods = 0usize;
    let mut override_files = 0usize;
    let mut source_paths = HashSet::new();
    let mut mod_destinations = HashSet::new();
    let parent = destination.parent().ok_or("FME destination must have a parent directory")?;
    fs::create_dir_all(parent).map_err(|e| format!("could not create destination parent: {e}"))?;
    match fs::symlink_metadata(parent) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Err("FME destination parent must be a real directory".into()),
        Err(e) => return Err(format!("could not inspect FME destination parent: {e}")),
        _ => {}
    }
    match fs::symlink_metadata(destination) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Err("FME destination must be a real directory".into()),
        Ok(_) if fs::read_dir(destination).map_err(|e| e.to_string())?.next().is_some() => return Err("FME destination must be empty".into()),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("could not inspect FME destination: {e}")),
    }

    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let staging = parent.join(format!(".fme-packwiz-import-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging).map_err(|e| format!("could not create import staging directory: {e}"))?;
    let result = (|| -> Result<(), String> {
        for entry in &index.files {
            if !safe_relative(&entry.file) { return Err(format!("unsafe Packwiz index path: {}", entry.file)); }
            if !source_paths.insert(entry.file.to_ascii_lowercase()) { return Err(format!("duplicate Packwiz path: {}", entry.file)); }
            let source = root.join(&entry.file);
            let is_metafile = entry.metafile.unwrap_or_else(|| entry.file.ends_with(".pw.toml"));
            if entry.file.starts_with("mods/") && is_metafile {
                let metadata = fs::symlink_metadata(&source).map_err(|e| format!("missing Packwiz metafile {}: {e}", entry.file))?;
                if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > MAX_METADATA_BYTES {
                    return Err(format!("Packwiz metafile is invalid or too large: {}", entry.file));
                }
                let contents = fs::read(&source).map_err(|e| e.to_string())?;
                let value: toml::Value = toml::from_str(std::str::from_utf8(&contents).map_err(|e| e.to_string())?)
                    .map_err(|e| format!("invalid metafile {}: {e}", entry.file))?;
                let name = value.get("name").and_then(toml::Value::as_str)
                    .or(entry.alias.as_deref()).unwrap_or("Unnamed mod");
                let filename = value.get("filename").and_then(toml::Value::as_str)
                    .ok_or_else(|| format!("Packwiz metafile {} has no filename", entry.file))?;
                if !safe_relative(&format!("mods/{filename}")) || filename.contains('/') {
                    return Err(format!("unsafe mod filename in {}", entry.file));
                }
                let (provider, project_id, version_id) =
                    if let Some(update) = value.get("update").and_then(|v| v.get("modrinth")) {
                        let project = update.get("mod-id").and_then(toml::Value::as_str)
                            .ok_or_else(|| format!("Modrinth metafile {} has no mod-id", entry.file))?;
                        let version = update.get("version").and_then(toml::Value::as_str)
                            .ok_or_else(|| format!("Modrinth metafile {} has no exact version", entry.file))?;
                        (Provider::Modrinth, project.to_owned(), version.to_owned())
                    } else if let Some(update) = value.get("update").and_then(|v| v.get("curseforge")) {
                        let project = update.get("project-id").and_then(toml::Value::as_integer)
                            .ok_or_else(|| format!("CurseForge metafile {} has no project-id", entry.file))?;
                        let version = update.get("file-id").and_then(toml::Value::as_integer)
                            .ok_or_else(|| format!("CurseForge metafile {} has no file-id", entry.file))?;
                        (Provider::CurseForge, project.to_string(), version.to_string())
                    } else {
                        warnings.push(format!("{name}: custom/direct Packwiz source is not yet representable as an FME provider dependency; metafile was not converted."));
                        continue;
                    };
                let path = format!("mods/{filename}");
                if !mod_destinations.insert(path.to_ascii_lowercase()) {
                    return Err(format!("duplicate mod destination: {path}"));
                }
                let side = side(value.get("side").and_then(toml::Value::as_str));
                mods.push(ModDependency {
                    enabled: true, provider, project_id, version_id, path, direct_url: None, expected_size: None, expected_hashes: Default::default(), side,
                    required: value.get("side").and_then(toml::Value::as_str) != Some("optional"),
                    pinned: false,
                });
                converted_mod_count += 1;
                continue;
            }
            if entry.file == "pack.toml" || entry.file == pack.index.file { continue; }
            let target = staging.join(&entry.file);
            copy_file(&source, &target)?;
            if entry.file.starts_with("mods/") { unmanaged_local_mods += 1; }
            else { override_files += 1; }
        }

        let manifest = Manifest {
            schema: MANIFEST_SCHEMA,
            pack: PackMetadata {
                id: safe_id(&pack.name),
                name: pack.name.clone(),
                version: pack.version.clone().unwrap_or_else(|| "1.0.0".into()),
                summary: pack.description.clone(),
                authors: pack.author.clone().into_iter().collect(),
            },
            minecraft: fme::MinecraftTarget { version: pack.versions.minecraft.clone(), loader: target_loader, loader_version },
            mods,
        };
        let issues = manifest.validate();
        if !issues.is_empty() {
            return Err(issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "));
        }
        let text = toml::to_string_pretty(&manifest).map_err(|e| format!("could not serialize FME manifest: {e}"))?;
        fs::write(staging.join(MANIFEST_FILE), text).map_err(|e| format!("could not write FME manifest: {e}"))?;
        if unmanaged_local_mods > 0 {
            warnings.push(format!("{unmanaged_local_mods} local mod file(s) were copied as unmanaged files; they are not represented in the FME manifest or lockfile."));
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if destination.exists() {
        if fs::read_dir(destination).map_err(|e| e.to_string())?.next().is_some() {
            let _ = fs::remove_dir_all(&staging);
            return Err("FME destination became non-empty during import".into());
        }
        fs::remove_dir(destination).map_err(|e| format!("could not prepare empty destination: {e}"))?;
    }
    fs::rename(&staging, destination).map_err(|e| {
        let _ = fs::remove_dir_all(&staging);
        format!("could not publish converted FME project: {e}")
    })?;
    Ok(ImportSummary {
        format: "packwiz",
        name: pack.name,
        version: pack.version.unwrap_or_else(|| "1.0.0".into()),
        minecraft_version: pack.versions.minecraft,
        loader: loader_name.to_owned(),
        mod_count: converted_mod_count,
        override_files,
        unmanaged_local_mods,
        warnings,
        project_path: destination.to_string_lossy().into_owned(),
    })
}

fn extract_archive(archive_path: &Path, extraction: &Path) -> Result<PathBuf, String> {
    let file = fs::File::open(archive_path).map_err(|e| format!("could not open Packwiz ZIP: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|_| "Packwiz import is not a valid ZIP archive".to_owned())?;
    let mut total = 0u64;
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| format!("could not read ZIP entry: {e}"))?;
        let name = entry.name().map_err(|e| format!("invalid ZIP entry name: {e}"))?.into_owned();
        let normalized = name.trim_end_matches('/');
        if normalized.is_empty() || !safe_relative(normalized) { return Err(format!("ZIP contains an unsafe path: {name}")); }
        if !seen.insert(normalized.to_ascii_lowercase()) { return Err(format!("ZIP contains duplicate paths: {name}")); }
        if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            return Err(format!("ZIP contains a symbolic link: {name}"));
        }
        if entry.is_dir() {
            fs::create_dir_all(extraction.join(normalized)).map_err(|e| e.to_string())?;
            continue;
        }
        total = total.checked_add(entry.size()).ok_or("ZIP expanded size overflow")?;
        if total > MAX_ARCHIVE_BYTES { return Err("Packwiz ZIP exceeds the 10 GiB expanded-size limit".into()); }
        let target = extraction.join(normalized);
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&target)
            .map_err(|e| format!("could not create extracted file {name}: {e}"))?;
        let copied = std::io::copy(&mut entry, &mut output).map_err(|e| format!("could not extract {name}: {e}"))?;
        if copied != entry.size() { return Err(format!("ZIP entry size mismatch: {name}")); }
    }
    if extraction.join("pack.toml").is_file() { return Ok(extraction.to_path_buf()); }
    let mut candidates = fs::read_dir(extraction).map_err(|e| e.to_string())?
        .filter_map(Result::ok).filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path()).filter(|path| path.join("pack.toml").is_file()).collect::<Vec<_>>();
    if candidates.len() == 1 { Ok(candidates.remove(0)) }
    else { Err("ZIP must contain pack.toml at its root or inside one top-level folder".into()) }
}

/// Import either a Packwiz project directory or a ZIP containing that project.
pub fn import(source: &Path, destination: &Path) -> Result<ImportSummary, String> {
    let metadata = fs::symlink_metadata(source).map_err(|e| format!("could not inspect Packwiz source: {e}"))?;
    if metadata.file_type().is_symlink() { return Err("Packwiz source must not be a symbolic link".into()); }
    if metadata.is_dir() { return import_folder(source, destination); }
    if !metadata.is_file() { return Err("Packwiz source must be a project directory or ZIP file".into()); }
    let parent = destination.parent().ok_or("FME destination must have a parent directory")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let extraction = parent.join(format!(".fme-packwiz-extract-{}-{nonce}", std::process::id()));
    fs::create_dir(&extraction).map_err(|e| format!("could not create ZIP staging directory: {e}"))?;
    let result = extract_archive(source, &extraction).and_then(|root| import_folder(&root, destination));
    let _ = fs::remove_dir_all(&extraction);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("fme-packwiz-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        crate::packwiz::create(&root, "Example Pack", "1.21.4", Some(("fabric", "0.16.9")), Some("Ferrum")).unwrap();
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("mods/example.pw.toml"),
            "name = \"Example Mod\"\nfilename = \"example.jar\"\nside = \"both\"\n[update.modrinth]\nmod-id = \"A1b2C3d4\"\nversion = \"V1a2B3c4\"\n").unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config/example.txt"), "override").unwrap();
        crate::packwiz::refresh(&root).unwrap();
        root
    }

    #[test]
    fn imports_packwiz_folder_into_native_fme_project() {
        let root = fixture("folder");
        let destination = root.with_file_name("fme-packwiz-folder-output");
        let _ = fs::remove_dir_all(&destination);
        let summary = import(&root, &destination).unwrap();
        assert_eq!(summary.mod_count, 1);
        assert_eq!(summary.override_files, 1);
        let manifest = fme::Manifest::parse(&fs::read_to_string(destination.join(MANIFEST_FILE)).unwrap()).unwrap();
        assert_eq!(manifest.mods[0].provider, Provider::Modrinth);
        assert_eq!(manifest.mods[0].version_id, "V1a2B3c4");
        assert_eq!(fs::read_to_string(destination.join("config/example.txt")).unwrap(), "override");
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(destination).unwrap();
    }

    #[test]
    fn imports_packwiz_zip_with_top_level_folder() {
        let root = fixture("zip");
        let archive_path = root.with_extension("zip");
        let file = fs::File::create(&archive_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for relative in ["pack.toml", "index.toml", "mods/example.pw.toml", "config/example.txt"] {
            zip.start_file(format!("ExamplePack/{relative}"), options).unwrap();
            zip.write_all(&fs::read(root.join(relative)).unwrap()).unwrap();
        }
        zip.finish().unwrap();
        let destination = root.with_file_name("fme-packwiz-zip-output");
        let _ = fs::remove_dir_all(&destination);
        let summary = import(&archive_path, &destination).unwrap();
        assert_eq!(summary.mod_count, 1);
        assert!(destination.join("config/example.txt").is_file());
        fs::remove_file(archive_path).unwrap();
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(destination).unwrap();
    }

    #[test]
    fn rejects_unsafe_zip_paths() {
        assert!(!safe_relative("../escape"));
        assert!(!safe_relative("mods/../../escape"));
        assert!(safe_relative("config/options.txt"));
    }
}
