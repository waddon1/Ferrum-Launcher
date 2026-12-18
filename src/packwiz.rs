//! Native Rust support for the Packwiz 1.1.0 project format.
//! Manages Packwiz project files and delegates source resolution and portable exports to Packwiz CLI.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pack {
    pub name: String,
    #[serde(rename = "pack-format")]
    pub pack_format: String,
    pub index: IndexRef,
    pub versions: Versions,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexRef {
    pub file: String,
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    pub hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Versions {
    pub minecraft: String,
    pub fabric: Option<String>,
    pub quilt: Option<String>,
    pub forge: Option<String>,
    pub neoforge: Option<String>,
    pub liteloader: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Index {
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    #[serde(default)]
    pub files: Vec<IndexEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexEntry {
    pub file: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metafile: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserve: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(rename = "hash-format", default, skip_serializing_if = "Option::is_none")]
    pub hash_format: Option<String>,
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn load_project(root: &Path) -> Result<Pack> {
    let path = root.join("pack.toml");
    let data = std::fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    let pack: Pack = toml::from_str(&data).context("parsing pack.toml")?;
    if !pack.pack_format.starts_with("packwiz:") {
        bail!("unsupported pack format '{}'", pack.pack_format);
    }
    let format_version = pack.pack_format.trim_start_matches("packwiz:");
    let major = format_version.split('.').next().and_then(|v| v.parse::<u64>().ok());
    if major.is_none_or(|v| v > 1) {
        bail!("unsupported Packwiz format version '{}'", pack.pack_format);
    }
    if pack.index.hash_format != "sha256" {
        bail!("this Rust implementation currently supports sha256 index hashes");
    }
    crate::util::safe_join(root, &pack.index.file)?;
    Ok(pack)
}

fn read_index(root: &Path, pack: &Pack) -> Result<Index> {
    let path = crate::util::safe_join(root, &pack.index.file)?;
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    crate::util::verify_sha256(&bytes, &pack.index.hash, "Packwiz index")?;
    let index: Index = toml::from_str(std::str::from_utf8(&bytes)?)?;
    if index.hash_format != "sha256" {
        bail!("this Rust implementation currently supports sha256 file hashes");
    }
    Ok(index)
}

pub fn init(root: &Path, name: &str, minecraft: &str, loader: Option<(&str, &str)>, author: Option<&str>) -> Result<()> {
    if root.join("pack.toml").exists() || root.join("index.toml").exists() {
        bail!("{} already contains Packwiz project metadata", root.display());
    }
    if name.trim().is_empty() || minecraft.trim().is_empty() {
        bail!("pack name and Minecraft version are required");
    }
    std::fs::create_dir_all(root)?;
    let mut versions = Versions {
        minecraft: minecraft.to_string(),
        fabric: None, quilt: None, forge: None, neoforge: None, liteloader: None,
    };
    if let Some((kind, version)) = loader {
        match kind.to_ascii_lowercase().as_str() {
            "fabric" => versions.fabric = Some(version.to_string()),
            "quilt" => versions.quilt = Some(version.to_string()),
            "forge" => versions.forge = Some(version.to_string()),
            "neoforge" => versions.neoforge = Some(version.to_string()),
            "liteloader" => versions.liteloader = Some(version.to_string()),
            _ => bail!("unsupported Packwiz loader '{kind}'"),
        }
    }
    let index = Index { hash_format: "sha256".into(), files: Vec::new() };
    let index_text = toml::to_string_pretty(&index)?;
    std::fs::write(root.join("index.toml"), &index_text)?;
    let pack = Pack {
        name: name.trim().to_string(),
        pack_format: "packwiz:1.1.0".into(),
        index: IndexRef { file: "index.toml".into(), hash_format: "sha256".into(), hash: sha256(index_text.as_bytes()) },
        versions,
        author: author.map(str::to_string),
        description: None,
        version: Some("1.0.0".into()),
    };
    std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack)?)?;
    Ok(())
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<IndexEntry>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            bail!("Packwiz project cannot index symbolic links: {}", path.display());
        }
        if ty.is_dir() {
            let name = entry.file_name();
            if name == ".git" || name == ".github" || name == "target" {
                continue;
            }
            collect_files(root, &path, out)?;
        } else if ty.is_file() {
            let rel = path.strip_prefix(root)?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            if rel == "pack.toml" || rel == "index.toml" || rel == ".packwizignore"
                || rel == "waddon1-studio.json" || rel == "waddon1-studio.json.tmp" || rel.ends_with(".part")
            {
                continue;
            }
            let bytes = std::fs::read(&path).with_context(|| format!("hashing {}", path.display()))?;
            let metafile = rel.ends_with(".pw.toml");
            out.push(IndexEntry { file: rel, hash: sha256(&bytes), metafile: metafile.then_some(true), preserve: None, alias: None, hash_format: None });
        }
    }
    Ok(())
}

pub fn refresh(root: &Path) -> Result<usize> {
    let mut pack = load_project(root)?;
    if pack.index.file != "index.toml" {
        bail!("refresh currently requires the index file to be named index.toml");
    }
    let previous = read_index(root, &pack)?;
    let previous: std::collections::HashMap<String, IndexEntry> =
        previous.files.into_iter().map(|entry| (entry.file.clone(), entry)).collect();
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    for entry in &mut files {
        if let Some(old) = previous.get(&entry.file) {
            entry.preserve = old.preserve;
            entry.alias.clone_from(&old.alias);
            if old.hash_format.as_deref() == Some("sha256") {
                entry.hash_format.clone_from(&old.hash_format);
            }
        }
    }
    files.sort_by(|a, b| a.file.cmp(&b.file));
    let index = Index { hash_format: "sha256".into(), files };
    let index_text = toml::to_string_pretty(&index)?;
    std::fs::write(root.join("index.toml"), &index_text)?;
    pack.index.hash = sha256(index_text.as_bytes());
    std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack)?)?;
    Ok(index.files.len())
}

pub fn validate(root: &Path) -> Result<usize> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    for entry in &index.files {
        if entry.hash_format.as_deref().is_some_and(|format| format != "sha256") {
            bail!("unsupported hash format '{}' for '{}'", entry.hash_format.as_deref().unwrap_or_default(), entry.file);
        }
        let path = crate::util::safe_join(root, &entry.file)?;
        let bytes = std::fs::read(&path).with_context(|| format!("missing Packwiz file '{}'", entry.file))?;
        if sha256(&bytes) != entry.hash.to_ascii_lowercase() {
            bail!("hash mismatch for '{}'; run refresh after editing files", entry.file);
        }
    }
    Ok(index.files.len())
}


// ---------------------------------------------------------------------------------------------
// Modpack Studio integration
// Packwiz CLI is the authority for source resolution, dependency handling and exports.
// Rust only reads the standard Packwiz index/metafiles for the Studio inventory.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct StudioMod {
    pub file: String,
    pub source: String,
    pub detail: String,
}

fn packwiz_program() -> std::ffi::OsString {
    std::env::var_os("PACKWIZ_BIN").unwrap_or_else(|| {
        if cfg!(windows) { "packwiz.exe".into() } else { "packwiz".into() }
    })
}


#[derive(Deserialize)]
struct LegacyStudioMetadata {
    #[serde(default)]
    curseforge: Vec<LegacyCurseForgeReference>,
}

#[derive(Deserialize)]
struct LegacyCurseForgeReference {
    project_id: u64,
    file_id: u64,
    #[serde(default)]
    name: String,
}

fn curseforge_file_exists(root: &Path, project_id: u64, file_id: u64) -> Result<bool> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    for entry in index.files.iter().filter(|entry| entry.file.starts_with("mods/") && entry.file.ends_with(".pw.toml")) {
        let path = crate::util::safe_join(root, &entry.file)?;
        let text = std::fs::read_to_string(path)?;
        let Ok(value) = toml::from_str::<toml::Value>(&text) else { continue; };
        let Some(cf) = value.get("update").and_then(|v| v.get("curseforge")) else { continue; };
        let pid = cf.get("project-id").and_then(toml::Value::as_integer).and_then(|v| u64::try_from(v).ok());
        let fid = cf.get("file-id").and_then(toml::Value::as_integer).and_then(|v| u64::try_from(v).ok());
        if pid == Some(project_id) && fid == Some(file_id) { return Ok(true); }
    }
    Ok(false)
}

/// Convert projects created by the old launcher-specific sidecar into native
/// Packwiz CurseForge metafiles. The sidecar is removed only after every import succeeds.
async fn migrate_legacy_studio_metadata(root: &Path) -> Result<usize> {
    let sidecar = root.join("waddon1-studio.json");
    if !sidecar.is_file() { return Ok(0); }
    let bytes = std::fs::read(&sidecar)?;
    let legacy: LegacyStudioMetadata =
        serde_json::from_slice(&bytes).context("reading legacy Modpack Studio metadata")?;
    let mut migrated = 0;
    for item in legacy.curseforge {
        if item.project_id == 0 || item.file_id == 0 {
            bail!("legacy CurseForge entry '{}' has invalid project/file IDs", item.name);
        }
        if curseforge_file_exists(root, item.project_id, item.file_id)? {
            migrated += 1;
            continue;
        }
        run_packwiz(root, &[
            "curseforge".into(), "add".into(),
            "--addon-id".into(), item.project_id.to_string(),
            "--file-id".into(), item.file_id.to_string(),
        ]).await.with_context(|| format!(
            "migrating legacy CurseForge mod '{}' ({}/{})",
            item.name, item.project_id, item.file_id
        ))?;
        migrated += 1;
    }
    std::fs::remove_file(&sidecar)?;
    run_packwiz(root, &["refresh".into()]).await?;
    Ok(migrated)
}

async fn run_packwiz(root: &Path, args: &[String]) -> Result<String> {
    load_project(root)?;
    let output = tokio::process::Command::new(packwiz_program())
        .args(args)
        .arg("-y")
        .current_dir(root)
        .output()
        .await
        .with_context(|| "Packwiz CLI could not be started. Install Packwiz and add it to PATH, or set PACKWIZ_BIN to its executable path (https://packwiz.infra.link/installation/)")?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        let detail = [stdout, stderr].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        bail!("Packwiz command '{}' failed ({}): {}",
            args.join(" "),
            output.status,
            if detail.is_empty() { "no additional output" } else { &detail });
    }
    Ok([stdout, stderr].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Add a Modrinth project using Packwiz's own source resolver and dependency handling.
pub async fn add_modrinth_project(root: &Path, project_id: &str) -> Result<String> {
    if project_id.trim().is_empty() { bail!("a Modrinth project ID is required"); }
    migrate_legacy_studio_metadata(root).await?;
    let output = run_packwiz(root, &[
        "modrinth".into(), "add".into(), "--project-id".into(), project_id.trim().into(),
    ]).await?;
    let mods = list_studio_mods(root)?;
    Ok(if output.is_empty() {
        format!("Added Modrinth project. The Packwiz project now contains {} indexed mod(s).", mods.len())
    } else { output })
}

/// Add a CurseForge project by URL, slug or project ID.
/// Packwiz handles version selection, dependencies and native CurseForge metadata.
pub async fn add_curseforge_mod(root: &Path, query: &str) -> Result<String> {
    let query = query.trim();
    if query.is_empty() { bail!("Enter a CurseForge project URL, slug or ID"); }
    if query.split_whitespace().count() > 1 {
        bail!("Use a CurseForge project/file URL, slug or ID. Free-text search is disabled because Packwiz's non-interactive mode may select the first result.");
    }
    migrate_legacy_studio_metadata(root).await?;
    let output = run_packwiz(root, &[
        "curseforge".into(), "add".into(), query.to_string(),
    ]).await?;
    let mods = list_studio_mods(root)?;
    Ok(if output.is_empty() {
        format!("Added CurseForge mod. The Packwiz project now contains {} indexed mod(s).", mods.len())
    } else { output })
}

/// Run Packwiz's own index refresh so its metadata and hash semantics stay authoritative.
pub async fn refresh_with_packwiz(root: &Path) -> Result<String> {
    let migrated = migrate_legacy_studio_metadata(root).await?;
    let output = run_packwiz(root, &["refresh".into()]).await?;
    let count = list_studio_mods(root)?.len();
    let summary = if output.is_empty() {
        format!("Packwiz index refreshed. {count} mod(s) found.")
    } else { output };
    Ok(if migrated > 0 { format!("{summary}\nMigrated {migrated} legacy CurseForge entry/entries.") } else { summary })
}

/// Inventory the standard Packwiz index and metafiles. No launcher-specific sidecar is used.
pub fn list_studio_mods(root: &Path) -> Result<Vec<StudioMod>> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    let mut mods = Vec::new();
    for entry in index.files {
        if !entry.file.starts_with("mods/") { continue; }
        let path = crate::util::safe_join(root, &entry.file)?;
        if entry.file.ends_with(".pw.toml") {
            let text = std::fs::read_to_string(&path)?;
            let Ok(value) = toml::from_str::<toml::Value>(&text) else { continue; };
            let title = value.get("name").and_then(toml::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| Path::new(&entry.file).file_stem().and_then(|v| v.to_str()).unwrap_or("Packwiz mod").to_string());
            let source = if value.get("update").and_then(|v| v.get("modrinth")).is_some() {
                "Modrinth"
            } else if value.get("update").and_then(|v| v.get("curseforge")).is_some() {
                "CurseForge"
            } else { "Packwiz URL" };
            mods.push(StudioMod { file: entry.file, source: source.into(), detail: title });
        } else if entry.file.to_ascii_lowercase().ends_with(".jar") {
            let name = Path::new(&entry.file).file_name().and_then(|v| v.to_str()).unwrap_or("Mod JAR").to_string();
            mods.push(StudioMod { file: entry.file, source: "Local file".into(), detail: name });
        }
    }
    let legacy_path = root.join("waddon1-studio.json");
    if legacy_path.is_file() {
        let bytes = std::fs::read(legacy_path)?;
        let legacy: LegacyStudioMetadata = serde_json::from_slice(&bytes)
            .context("reading legacy Modpack Studio metadata")?;
        for item in legacy.curseforge {
            mods.push(StudioMod {
                file: format!("Legacy CurseForge {}/{}", item.project_id, item.file_id),
                source: "Needs Packwiz migration".into(),
                detail: if item.name.trim().is_empty() { format!("CurseForge file {}", item.file_id) } else { item.name },
            });
        }
    }
    mods.sort_by(|a, b| a.detail.to_lowercase().cmp(&b.detail.to_lowercase()));
    Ok(mods)
}

pub async fn refresh_inventory(root: &Path) -> Result<Vec<StudioMod>> {
    migrate_legacy_studio_metadata(root).await?;
    list_studio_mods(root)
}

fn export_destination(root: &Path, destination: &Path) -> Result<PathBuf> {
    if !destination.is_absolute() {
        return Ok(std::env::current_dir()?.join(destination));
    }
    if destination.starts_with(root) {
        bail!("export destination must be outside the Packwiz project folder");
    }
    Ok(destination.to_path_buf())
}

/// Delegate Modrinth-compatible .mrpack creation to Packwiz. CurseForge-hosted mods
/// are handled by Packwiz and included in overrides according to its export rules.
pub async fn export_mrpack(root: &Path, destination: &Path) -> Result<String> {
    migrate_legacy_studio_metadata(root).await?;
    let destination = export_destination(root, destination)?;
    let output = run_packwiz(root, &[
        "modrinth".into(), "export".into(), "--output".into(), destination.display().to_string(),
    ]).await?;
    if !destination.is_file() { bail!("Packwiz reported success but did not create {}", destination.display()); }
    Ok(if output.is_empty() {
        format!("Exported .mrpack to {}", destination.display())
    } else { format!("{output}\nExported to {}", destination.display()) })
}

/// Delegate CurseForge manifest generation and external-mod overrides to Packwiz.
pub async fn export_curseforge(root: &Path, destination: &Path) -> Result<String> {
    migrate_legacy_studio_metadata(root).await?;
    let destination = export_destination(root, destination)?;
    let output = run_packwiz(root, &[
        "curseforge".into(), "export".into(), "--output".into(), destination.display().to_string(),
    ]).await?;
    if !destination.is_file() { bail!("Packwiz reported success but did not create {}", destination.display()); }
    Ok(if output.is_empty() {
        format!("Exported CurseForge ZIP to {}", destination.display())
    } else { format!("{output}\nExported to {}", destination.display()) })
}


pub fn default_project_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_refreshes_and_validates_a_project() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Test Pack", "1.21.1", Some(("fabric", "0.16.0")), Some("Test Author")).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/example.jar"), b"example mod").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        assert_eq!(validate(&root).unwrap(), 1);
        std::fs::write(root.join("mods/example.jar"), b"changed").unwrap();
        assert!(validate(&root).is_err());
        assert_eq!(refresh(&root).unwrap(), 1);
        assert_eq!(validate(&root).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inventory_reads_native_curseforge_metafiles() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-native-cf-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "CurseForge Test", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/example.pw.toml"),
            "name = \"Example Mod\"\nfilename = \"example.jar\"\nside = \"both\"\n[download]\nurl = \"https://example.invalid/example.jar\"\nhash-format = \"sha1\"\nhash = \"abc\"\n[update.curseforge]\nproject-id = 1234\nfile-id = 5678\n").unwrap();
        refresh(&root).unwrap();
        let mods = list_studio_mods(&root).unwrap();
        assert!(mods.iter().any(|m| m.source == "CurseForge" && m.detail == "Example Mod"));
        assert!(curseforge_file_exists(&root, 1234, 5678).unwrap());
        assert!(validate(&root).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inventory_excludes_legacy_studio_sidecar() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-sidecar-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Sidecar Test", "1.21.1", None, None).unwrap();
        std::fs::write(root.join("waddon1-studio.json"), "{\"curseforge\":[]}").unwrap();
        refresh(&root).unwrap();
        let pack = load_project(&root).unwrap();
        let index = read_index(&root, &pack).unwrap();
        assert!(!index.files.iter().any(|entry| entry.file == "waddon1-studio.json"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
