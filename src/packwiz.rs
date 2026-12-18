//! Native Rust support for the Packwiz 1.1.0 project format.
//! Manages Packwiz project files, Modrinth/CurseForge source metadata, and portable exports.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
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


#[derive(Serialize)]
struct ModrinthMeta {
    name: String,
    filename: String,
    side: String,
    download: ModDownloadMeta,
    update: ModUpdateMeta,
}
#[derive(Serialize)]
struct ModDownloadMeta {
    url: String,
    #[serde(rename = "hash-format")]
    hash_format: String,
    hash: String,
}
#[derive(Serialize)]
struct ModUpdateMeta {
    modrinth: ModrinthUpdate,
}
#[derive(Serialize)]
struct ModrinthUpdate {
    #[serde(rename = "mod-id")]
    mod_id: String,
    version: String,
}

#[derive(Deserialize)]
struct ModrinthProjectInfo {
    id: String,
    slug: String,
    title: String,
}

enum ModWant {
    Project(String),
    Version(String),
}

async fn project_info(project: &str) -> Result<ModrinthProjectInfo> {
    crate::util::get_json(&format!("https://api.modrinth.com/v2/project/{project}")).await
}

async fn version_info(version: &str) -> Result<crate::modrinth::Version> {
    crate::util::get_json(&format!("https://api.modrinth.com/v2/version/{version}")).await
}

fn existing_modrinth_ids(root: &Path) -> Result<std::collections::HashSet<String>> {
    let mut ids = std::collections::HashSet::new();
    let mods = root.join("mods");
    if !mods.exists() { return Ok(ids); }
    for entry in std::fs::read_dir(mods)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() || !entry.file_name().to_string_lossy().ends_with(".pw.toml") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path())?;
        if let Ok(value) = toml::from_str::<toml::Value>(&text)
            && let Some(id) = value.get("update")
                .and_then(|v| v.get("modrinth"))
                .and_then(|v| v.get("mod-id"))
                .and_then(toml::Value::as_str)
        {
            ids.insert(id.to_string());
        }
    }
    Ok(ids)
}

/// Add a Modrinth mod and its required dependencies as Packwiz metafiles.
/// JARs are downloaded by Packwiz-compatible installers from the URLs in each metafile.
pub async fn add_modrinth_project(
    root: &Path,
    minecraft: &str,
    loader: &str,
    project_id: &str,
) -> Result<String> {
    use std::collections::HashSet;
    let pack = load_project(root)?;
    if pack.versions.minecraft != minecraft {
        bail!("the selected Minecraft version does not match this Packwiz project");
    }
    let loaders: Vec<&str> = match loader {
        "quilt" => vec!["quilt", "fabric"],
        "fabric" | "forge" | "neoforge" => vec![loader],
        _ => bail!("unsupported mod loader '{loader}'"),
    };
    let mut installed = existing_modrinth_ids(root)?;
    let mut seen = HashSet::new();
    let mut queue = vec![ModWant::Project(project_id.to_string())];
    let mut plan: Vec<(ModrinthProjectInfo, crate::modrinth::Version)> = Vec::new();
    while let Some(want) = queue.pop() {
        let version = match want {
            ModWant::Project(id) => {
                if installed.contains(&id) { continue; }
                let versions = crate::modrinth::project_versions(&id, &loaders, Some(minecraft)).await?;
                versions.iter().find(|v| v.version_type == "release")
                    .or(versions.first()).cloned()
                    .with_context(|| format!("no compatible version found for Modrinth project '{id}'"))?
            }
            ModWant::Version(id) => version_info(&id).await?,
        };
        if !seen.insert(version.project_id.clone()) || installed.contains(&version.project_id) {
            continue;
        }
        if !version.game_versions.is_empty() && !version.game_versions.iter().any(|v| v == minecraft) {
            bail!("a required dependency has no version for Minecraft {minecraft}");
        }
        if !version.loaders.is_empty() && !version.loaders.iter().any(|v| loaders.contains(&v.as_str())) {
            bail!("a required dependency is incompatible with the {loader} loader");
        }
        let project = project_info(&version.project_id).await?;
        for dependency in &version.dependencies {
            if dependency.dependency_type != "required" { continue; }
            if let Some(id) = &dependency.version_id {
                queue.push(ModWant::Version(id.clone()));
            } else if let Some(id) = &dependency.project_id {
                queue.push(ModWant::Project(id.clone()));
            }
        }
        installed.insert(version.project_id.clone());
        plan.push((project, version));
    }
    if plan.is_empty() { bail!("this mod and its required dependencies are already in the project"); }

    let mods_dir = root.join("mods");
    std::fs::create_dir_all(&mods_dir)?;
    let mut added = Vec::new();
    for (project, version) in plan {
        crate::util::validate_simple_id(&project.slug)?;
        let file = version.primary_file().context("Modrinth version has no downloadable file")?;
        if std::path::Path::new(&file.filename).file_name().and_then(|v| v.to_str()) != Some(file.filename.as_str())
            || !file.filename.to_ascii_lowercase().ends_with(".jar")
        {
            bail!("Modrinth returned an unsafe or unexpected mod filename '{}'", file.filename);
        }
        if !crate::modrinth::icon_host_ok(&file.url) {
            bail!("refusing to add a mod download from an untrusted host");
        }
        let (hash_format, hash) = if let Some(hash) = &file.hashes.sha1 {
            ("sha1", hash.clone())
        } else if let Some(hash) = &file.hashes.sha512 {
            ("sha512", hash.clone())
        } else {
            bail!("{} has no supported integrity hash", project.title);
        };
        let metafile = ModrinthMeta {
            name: project.title.clone(),
            filename: file.filename.clone(),
            side: "both".into(),
            download: ModDownloadMeta { url: file.url.clone(), hash_format: hash_format.into(), hash },
            update: ModUpdateMeta { modrinth: ModrinthUpdate { mod_id: project.id.clone(), version: "*".into() } },
        };
        let path = mods_dir.join(format!("{}.pw.toml", project.slug));
        if path.exists() { bail!("Packwiz metafile already exists for '{}'", project.title); }
        std::fs::write(&path, toml::to_string_pretty(&metafile)?)?;
        added.push(project.title);
    }
    refresh(root)?;
    Ok(format!("Added {} mod(s), including required dependencies: {}", added.len(), added.join(", ")))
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
    fn curseforge_reference_is_listed_in_studio_inventory() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-cf-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "CurseForge Test", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        add_curseforge_reference(&root, 1234, 5678, "Example Mod",
            "https://media.forgecdn.net/files/1/2/example.jar", "example.jar").unwrap();
        // A second write exercises replacing the existing sidecar on Windows.
        add_curseforge_reference(&root, 2345, 6789, "Second Mod",
            "https://mediafilez.forgecdn.net/files/1/2/second.jar", "second.jar").unwrap();
        let mods = list_studio_mods(&root).unwrap();
        assert!(mods.iter().any(|m| m.source == "CurseForge reference" && m.detail == "Example Mod"));
        assert!(mods.iter().any(|m| m.source == "CurseForge reference" && m.detail == "Second Mod"));
        assert!(validate(&root).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_non_curseforge_download_hosts() {
        assert!(validate_curseforge_download_url("https://example.com/mod.jar").is_err());
        assert!(validate_curseforge_download_url("http://media.forgecdn.net/mod.jar").is_err());
    }

    #[test]
    fn rejects_index_path_traversal() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-path-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Test", "1.21", None, None).unwrap();
        let mut pack = load_project(&root).unwrap();
        pack.index.file = "../outside.toml".into();
        std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack).unwrap()).unwrap();
        assert!(load_project(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn metafiles_are_indexed_with_the_packwiz_flag() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-meta-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Meta Pack", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/sodium.pw.toml"), "[download]\\nurl = \"https://cdn.modrinth.com/example\"\\nhash-format = \"sha1\"\\nhash = \"abc\"\\n").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        let pack = load_project(&root).unwrap();
        let index = read_index(&root, &pack).unwrap();
        assert_eq!(index.files[0].metafile, Some(true));
        assert_eq!(validate(&root).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

}


// ---------------------------------------------------------------------------------------------
// Modpack Studio inventory and portable exports
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurseForgeReference {
    pub project_id: u64,
    pub file_id: u64,
    #[serde(default = "default_required")]
    pub required: bool,
    #[serde(default)]
    pub name: String,
    /// A verified direct CurseForge CDN URL supplied by the pack author.
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}
fn default_required() -> bool { true }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct StudioMetadata {
    #[serde(default)]
    curseforge: Vec<CurseForgeReference>,
}

#[derive(Clone, Debug)]
pub struct StudioMod {
    pub file: String,
    pub source: String,
    pub detail: String,
}

fn studio_metadata_path(root: &Path) -> PathBuf {
    root.join("waddon1-studio.json")
}

fn read_studio_metadata(root: &Path) -> Result<StudioMetadata> {
    let path = studio_metadata_path(root);
    if !path.exists() { return Ok(StudioMetadata::default()); }
    let bytes = std::fs::read(&path)?;
    Ok(serde_json::from_slice(&bytes).context("parsing Modpack Studio metadata")?)
}

fn write_studio_metadata(root: &Path, metadata: &StudioMetadata) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(metadata)?;
    let temp = root.join("waddon1-studio.json.tmp");
    std::fs::write(&temp, bytes)?;
    let destination = studio_metadata_path(root);
    if destination.exists() { std::fs::remove_file(&destination)?; }
    std::fs::rename(temp, destination)?;
    Ok(())
}

/// Inventory Packwiz-managed mods, including local JARs, Modrinth metafiles and
/// manually linked CurseForge projects. This reads the index rather than guessing
/// from arbitrary files in the project directory.
pub fn list_studio_mods(root: &Path) -> Result<Vec<StudioMod>> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    let metadata = read_studio_metadata(root)?;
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
            } else { "Packwiz" };
            mods.push(StudioMod { file: entry.file, source: source.into(), detail: title });
        } else if entry.file.to_ascii_lowercase().ends_with(".jar") {
            let name = Path::new(&entry.file).file_name().and_then(|v| v.to_str()).unwrap_or("Mod JAR").to_string();
            mods.push(StudioMod { file: entry.file, source: "Local file".into(), detail: name });
        }
    }
    for item in metadata.curseforge {
        mods.push(StudioMod {
            file: format!("CurseForge {}/{}", item.project_id, item.file_id),
            source: "CurseForge reference".into(),
            detail: if item.name.trim().is_empty() { "Manual project/file reference".into() } else { item.name },
        });
    }
    mods.sort_by(|a, b| a.detail.to_lowercase().cmp(&b.detail.to_lowercase()));
    Ok(mods)
}

/// Record a CurseForge project/file pair without requiring the CurseForge API.
/// This creates an export reference only; it does not bypass CurseForge download
/// restrictions or claim that the JAR is locally available.
fn validate_curseforge_download_url(raw: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(raw).context("invalid CurseForge download URL")?;
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if url.scheme() != "https" || !matches!(host.as_str(),
        "media.forgecdn.net" | "mediafilez.forgecdn.net" | "edge.forgecdn.net"
    ) {
        bail!("download URL must use HTTPS on a recognized CurseForge CDN host");
    }
    Ok(url)
}

pub fn add_curseforge_reference(
    root: &Path, project_id: u64, file_id: u64, name: &str,
    download_url: &str, filename: &str,
) -> Result<String> {
    if project_id == 0 || file_id == 0 { bail!("CurseForge project ID and file ID must be positive numbers"); }
    if filename.trim().is_empty() || Path::new(filename).file_name().and_then(|v| v.to_str()) != Some(filename) {
        bail!("enter a safe filename such as example-mod.jar");
    }
    if !filename.to_ascii_lowercase().ends_with(".jar") { bail!("CurseForge mod filename must end in .jar"); }
    validate_curseforge_download_url(download_url)?;
    load_project(root)?;
    let mut metadata = read_studio_metadata(root)?;
    if metadata.curseforge.iter().any(|m| m.project_id == project_id && m.file_id == file_id) {
        bail!("that CurseForge file is already linked to this project");
    }
    metadata.curseforge.push(CurseForgeReference {
        project_id, file_id, required: true, name: name.trim().to_string(),
        download_url: Some(download_url.trim().to_string()),
        filename: Some(filename.trim().to_string()),
    });
    write_studio_metadata(root, &metadata)?;
    refresh(root)?;
    Ok(format!("Linked CurseForge file {file_id}; it will be downloaded into .mrpack exports."))
}

async fn read_mod_download(mut response: reqwest::Response, filename: &str) -> Result<Vec<u8>> {
    const MAX_MOD_BYTES: usize = 512 * 1024 * 1024;
    if response.content_length().is_some_and(|size| size > MAX_MOD_BYTES as u64) {
        bail!("download for '{filename}' exceeds the 512 MiB limit");
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.context("reading mod download")? {
        if bytes.len().saturating_add(chunk.len()) > MAX_MOD_BYTES {
            bail!("download for '{filename}' exceeds the 512 MiB limit");
        }
        bytes.extend_from_slice(&chunk);
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        bail!("download for '{filename}' is not a valid JAR/ZIP file");
    }
    Ok(bytes)
}

fn export_files(root: &Path, writer: &mut zip::ZipWriter<std::fs::File>) -> Result<()> {
    fn walk(root: &Path, dir: &Path, writer: &mut zip::ZipWriter<std::fs::File>) -> Result<()> {
        for item in std::fs::read_dir(dir)? {
            let item = item?;
            let path = item.path();
            let ty = item.file_type()?;
            if ty.is_symlink() { bail!("refusing to export symbolic link {}", path.display()); }
            if ty.is_dir() {
                let name = item.file_name();
                if name == ".git" || name == ".github" || name == "target" { continue; }
                walk(root, &path, writer)?;
            } else if ty.is_file() {
                let rel = path.strip_prefix(root)?.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                if rel == "pack.toml" || rel == "index.toml" || rel == "waddon1-studio.json"
                    || rel == "waddon1-studio.json.tmp" || rel == "waddon1-studio.json.tmp" || rel.ends_with(".pw.toml") || rel.ends_with(".part") { continue; }
                let bytes = std::fs::read(&path)?;
                writer.start_file(format!("overrides/{rel}"), zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated))?;
                writer.write_all(&bytes)?;
            }
        }
        Ok(())
    }
    walk(root, root, writer)
}

/// Export a portable Modrinth .mrpack. CurseForge files are downloaded from their
/// supplied forgecdn URL, hashed, and represented as normal Modrinth index files.
pub async fn export_mrpack(root: &Path, destination: &Path) -> Result<String> {
    let pack = load_project(root)?;
    validate(root)?;
    let metadata = read_studio_metadata(root)?;
    let index = read_index(root, &pack)?;
    let client = reqwest::Client::builder()
        .user_agent("Waddon1-Modpack-Launcher/1.0")
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let host = attempt.url().host_str().unwrap_or_default();
            let trusted = attempt.url().scheme() == "https" && matches!(host,
                "cdn.modrinth.com" | "media.forgecdn.net" | "mediafilez.forgecdn.net" | "edge.forgecdn.net"
            );
            if trusted { attempt.follow() } else { attempt.stop() }
        }))
        .build()?;
    let mut index_files = Vec::new();
    let mut downloaded_paths = std::collections::HashSet::<String>::new();

    // Resolve Packwiz metafiles as real downloadable .mrpack entries. This keeps
    // Modrinth mods and CurseForge mods portable instead of silently dropping .pw.toml files.
    for entry in index.files.iter().filter(|e| e.file.starts_with("mods/") && e.file.ends_with(".pw.toml")) {
        let metafile_path = crate::util::safe_join(root, &entry.file)?;
        let text = std::fs::read_to_string(metafile_path)?;
        let value: toml::Value = toml::from_str(&text).context("parsing Packwiz mod metafile")?;
        let download = value.get("download").context("Packwiz mod metafile has no [download] section")?;
        let raw_url = download.get("url").and_then(toml::Value::as_str).context("Packwiz mod metafile has no download URL")?;
        let url = reqwest::Url::parse(raw_url).context("invalid mod download URL")?;
        if url.scheme() != "https" {
            bail!("mod download URL must use HTTPS in '{}'", entry.file);
        }
        if url.host_str() != Some("cdn.modrinth.com") {
            validate_curseforge_download_url(raw_url)
                .with_context(|| format!("unsupported or untrusted mod download host in '{}'", entry.file))?;
        }
        let hash_format = download.get("hash-format").and_then(toml::Value::as_str).context("mod metafile has no hash-format")?;
        let expected_hash = download.get("hash").and_then(toml::Value::as_str).context("mod metafile has no hash")?;
        let filename = value.get("filename").and_then(toml::Value::as_str)
            .or_else(|| value.get("download").and_then(|v| v.get("filename")).and_then(toml::Value::as_str))
            .context("mod metafile has no filename")?;
        if Path::new(filename).file_name().and_then(|v| v.to_str()) != Some(filename) {
            bail!("unsafe filename in '{}'", entry.file);
        }
        let path = format!("mods/{filename}");
        if !downloaded_paths.insert(path.clone()) { bail!("duplicate mod filename '{filename}'"); }
        let response = client.get(url).send().await?.error_for_status()
            .with_context(|| format!("downloading {}", filename))?;
        let bytes = read_mod_download(response, filename).await?;
        let actual_hash = match hash_format {
            "sha1" => sha1::Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "sha512" => sha2::Sha512::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            _ => bail!("unsupported hash format '{hash_format}' for '{filename}'"),
        };
        if !actual_hash.eq_ignore_ascii_case(expected_hash) { bail!("integrity check failed for '{filename}'"); }
        let sha1 = sha1::Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let sha512 = sha2::Sha512::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        index_files.push(serde_json::json!({
            "path": path, "hashes": {"sha1": sha1, "sha512": sha512},
            "env": {"client": "required", "server": "required"},
            "downloads": [raw_url], "fileSize": bytes.len()
        }));
    }

    for item in metadata.curseforge.iter() {
        let Some(raw_url) = item.download_url.as_deref() else {
            bail!("CurseForge file {} has no direct download URL; .mrpack export cannot include project IDs alone", item.file_id);
        };
        let url = validate_curseforge_download_url(raw_url)?;
        let response = client.get(url).send().await?.error_for_status()
            .with_context(|| format!("downloading CurseForge file {}", item.file_id))?;
        let filename = item.filename.as_deref().context("CurseForge filename is missing")?;
        let bytes = read_mod_download(response, filename).await
            .with_context(|| format!("downloading CurseForge file {}", item.file_id))?;
        let path = format!("mods/{filename}");
        if !downloaded_paths.insert(path.clone()) { bail!("duplicate mod filename '{filename}'"); }
        let sha1 = sha1::Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let sha512 = sha2::Sha512::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        index_files.push(serde_json::json!({
            "path": path, "hashes": {"sha1": sha1, "sha512": sha512},
            "env": {"client": "required", "server": "required"},
            "downloads": [raw_url], "fileSize": bytes.len()
        }));
    }

    let mut dependencies = serde_json::Map::new();
    dependencies.insert("minecraft".into(), serde_json::Value::String(pack.versions.minecraft.clone()));
    for (key, value) in [
        ("fabric-loader", pack.versions.fabric.as_ref()),
        ("quilt-loader", pack.versions.quilt.as_ref()),
        ("forge", pack.versions.forge.as_ref()),
        ("neoforge", pack.versions.neoforge.as_ref()),
    ] {
        if let Some(value) = value { dependencies.insert(key.into(), serde_json::Value::String(value.clone())); }
    }
    let index = serde_json::json!({
        "formatVersion": 1, "game": "minecraft",
        "versionId": pack.version.clone().unwrap_or_else(|| "1.0.0".into()),
        "name": pack.name, "summary": pack.description.unwrap_or_default(),
        "files": index_files, "dependencies": dependencies
    });
    let temp = destination.with_extension("mrpack.tmp");
    let file = std::fs::File::create(&temp)?;
    let mut writer = zip::ZipWriter::new(file);
    writer.start_file("modrinth.index.json", zip::write::SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec_pretty(&index)?)?;
    export_files(root, &mut writer)?;
    writer.finish()?;
    if destination.exists() { std::fs::remove_file(destination)?; }
    std::fs::rename(temp, destination)?;
    Ok(format!("Exported .mrpack with {} downloadable mod(s), including CurseForge files.", index["files"].as_array().map_or(0, Vec::len)))
}

/// Export a CurseForge-compatible manifest ZIP. Only explicitly supplied CurseForge
/// project/file IDs are emitted; local files remain in overrides/.
async fn export_modrinth_files_for_curseforge(
    root: &Path,
    pack: &Pack,
    writer: &mut zip::ZipWriter<std::fs::File>,
) -> Result<usize> {
    let index = read_index(root, pack)?;
    let mut occupied = std::collections::HashSet::<String>::new();
    for entry in &index.files {
        if entry.file.starts_with("mods/") && entry.file.to_ascii_lowercase().ends_with(".jar") {
            occupied.insert(Path::new(&entry.file).file_name().and_then(|v| v.to_str()).unwrap_or_default().to_ascii_lowercase());
        }
    }
    let client = reqwest::Client::builder()
        .user_agent("Waddon1-Modpack-Launcher/1.0")
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let host = attempt.url().host_str().unwrap_or_default();
            let trusted = attempt.url().scheme() == "https" && matches!(host,
                "cdn.modrinth.com" | "github.com" | "raw.githubusercontent.com" | "gitlab.com"
            );
            if trusted { attempt.follow() } else { attempt.stop() }
        }))
        .build()?;
    let mut added = 0;
    for entry in index.files.iter().filter(|e| e.file.starts_with("mods/") && e.file.ends_with(".pw.toml")) {
        let path = crate::util::safe_join(root, &entry.file)?;
        let text = std::fs::read_to_string(path)?;
        let value: toml::Value = toml::from_str(&text).context("parsing Packwiz metafile for CurseForge export")?;
        let download = value.get("download").context("Packwiz mod metafile has no download section")?;
        let raw_url = download.get("url").and_then(toml::Value::as_str).context("Packwiz mod metafile has no download URL")?;
        let url = reqwest::Url::parse(raw_url).context("invalid Packwiz mod download URL")?;
        let host = url.host_str().unwrap_or_default();
        if url.scheme() != "https" || !matches!(host,
            "cdn.modrinth.com" | "github.com" | "raw.githubusercontent.com" | "gitlab.com"
        ) {
            bail!("refusing untrusted download URL in '{}'", entry.file);
        }
        let filename = value.get("filename").and_then(toml::Value::as_str)
            .context("Packwiz mod metafile has no filename")?;
        if Path::new(filename).file_name().and_then(|v| v.to_str()) != Some(filename)
            || !filename.to_ascii_lowercase().ends_with(".jar") {
            bail!("unsafe or invalid JAR filename in '{}'", entry.file);
        }
        if !occupied.insert(filename.to_ascii_lowercase()) {
            bail!("duplicate mod filename '{filename}' while exporting CurseForge pack");
        }
        let hash_format = download.get("hash-format").and_then(toml::Value::as_str).context("mod metafile has no hash-format")?;
        let expected_hash = download.get("hash").and_then(toml::Value::as_str).context("mod metafile has no hash")?;
        let response = client.get(url).send().await?.error_for_status()
            .with_context(|| format!("downloading {filename} for CurseForge export"))?;
        let bytes = read_mod_download(response, filename).await?;
        let actual = match hash_format {
            "sha1" => sha1::Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "sha512" => sha2::Sha512::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            _ => bail!("unsupported hash format '{hash_format}' for '{filename}'"),
        };
        if !actual.eq_ignore_ascii_case(expected_hash) {
            bail!("integrity check failed for '{filename}'");
        }
        writer.start_file(format!("overrides/mods/{filename}"), zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated))?;
        writer.write_all(&bytes)?;
        added += 1;
    }
    Ok(added)
}

pub async fn export_curseforge(root: &Path, destination: &Path) -> Result<()> {
    let pack = load_project(root)?;
    validate(root)?;
    let metadata = read_studio_metadata(root)?;
    let pack_for_modrinth = pack.clone();
    let mut loaders = Vec::new();
    for (id, version) in [
        ("fabric", pack.versions.fabric.as_ref()),
        ("quilt", pack.versions.quilt.as_ref()),
        ("forge", pack.versions.forge.as_ref()),
        ("neoforge", pack.versions.neoforge.as_ref()),
    ] {
        if let Some(version) = version {
            loaders.push(serde_json::json!({"id": format!("{id}-{version}"), "primary": true}));
        }
    }
    let manifest = serde_json::json!({
        "minecraft": {"version": pack.versions.minecraft, "modLoaders": loaders},
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": pack.name,
        "version": pack.version.unwrap_or_else(|| "1.0.0".into()),
        "author": pack.author.unwrap_or_default(),
        "files": metadata.curseforge.iter().map(|m| serde_json::json!({
            "projectID": m.project_id, "fileID": m.file_id, "required": m.required
        })).collect::<Vec<_>>(),
        "overrides": "overrides"
    });
    let temp = destination.with_extension("zip.tmp");
    let file = std::fs::File::create(&temp)?;
    let mut writer = zip::ZipWriter::new(file);
    writer.start_file("manifest.json", zip::write::SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    export_files(root, &mut writer)?;
    export_modrinth_files_for_curseforge(root, &pack_for_modrinth, &mut writer).await?;
    writer.finish()?;
    if destination.exists() { std::fs::remove_file(destination)?; }
    std::fs::rename(temp, destination)?;
    Ok(())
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
    fn rejects_index_path_traversal() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-path-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Test", "1.21", None, None).unwrap();
        let mut pack = load_project(&root).unwrap();
        pack.index.file = "../outside.toml".into();
        std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack).unwrap()).unwrap();
        assert!(load_project(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn metafiles_are_indexed_with_the_packwiz_flag() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-meta-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Meta Pack", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/sodium.pw.toml"), "[download]\\nurl = \"https://cdn.modrinth.com/example\"\\nhash-format = \"sha1\"\\nhash = \"abc\"\\n").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        let pack = load_project(&root).unwrap();
        let index = read_index(&root, &pack).unwrap();
        assert_eq!(index.files[0].metafile, Some(true));
        assert_eq!(validate(&root).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

}
