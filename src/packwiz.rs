//! Native Rust support for the Packwiz 1.1.0 project format.
//! This first implementation manages local files and index integrity. Remote
//! Modrinth/CurseForge metafiles and export targets are layered on top later.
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
                || rel.ends_with(".part")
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
