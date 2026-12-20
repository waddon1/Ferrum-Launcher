//! Native Rust support for the Packwiz 1.1.0 project format.
//! Manages Packwiz projects, source metadata and portable exports natively in Rust.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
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

/// Compute a Packwiz-supported hash. CurseForge's Murmur2 variant removes
/// ASCII tab/newline/carriage-return/space bytes and uses seed 1.
fn packwiz_hash(format: &str, bytes: &[u8]) -> Result<String> {
    let format = format.to_ascii_lowercase();
    let digest = match format.as_str() {
        "sha256" => Sha256::digest(bytes).to_vec(),
        "sha512" => Sha512::digest(bytes).to_vec(),
        "sha1" => Sha1::digest(bytes).to_vec(),
        "md5" => Md5::digest(bytes).to_vec(),
        "murmur2" => {
            let data = bytes.iter().copied()
                .filter(|b| !matches!(*b, 9 | 10 | 13 | 32))
                .collect::<Vec<_>>();
            let m = 0x5bd1_e995u32;
            let mut hash = 1u32 ^ data.len() as u32;
            let mut chunks = data.chunks_exact(4);
            for chunk in &mut chunks {
                let mut k = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                k = k.wrapping_mul(m);
                k ^= k >> 24;
                k = k.wrapping_mul(m);
                hash = hash.wrapping_mul(m);
                hash ^= k;
            }
            let tail = chunks.remainder();
            if tail.len() == 3 { hash ^= (tail[2] as u32) << 16; }
            if tail.len() >= 2 { hash ^= (tail[1] as u32) << 8; }
            if !tail.is_empty() {
                hash ^= tail[0] as u32;
                hash = hash.wrapping_mul(m);
            }
            hash ^= hash >> 13;
            hash = hash.wrapping_mul(m);
            hash ^= hash >> 15;
            return Ok(hash.to_string());
        }
        _ => bail!("unsupported Packwiz hash format '{format}'"),
    };
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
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
    // Reject unknown hash algorithms before attempting to read project files.
    if !matches!(pack.index.hash_format.to_ascii_lowercase().as_str(), "sha256" | "sha512" | "sha1" | "md5" | "murmur2") {
        bail!("unsupported Packwiz index hash format '{}'", pack.index.hash_format);
    }
    crate::util::safe_join(root, &pack.index.file)?;
    Ok(pack)
}

fn read_index(root: &Path, pack: &Pack) -> Result<Index> {
    let path = crate::util::safe_join(root, &pack.index.file)?;
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let actual_hash = packwiz_hash(&pack.index.hash_format, &bytes)?;
    if !actual_hash.eq_ignore_ascii_case(&pack.index.hash) {
        bail!("Packwiz index hash mismatch (expected {}, got {})", pack.index.hash, actual_hash);
    }
    let index: Index = toml::from_str(std::str::from_utf8(&bytes)?)?;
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

#[derive(Default)]
struct PackwizIgnore {
    rules: Vec<(bool, String)>,
}

impl PackwizIgnore {
    fn load(root: &Path) -> Result<Self> {
        let path = root.join(".packwizignore");
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let mut rules = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (include, pattern) = if let Some(pattern) = line.strip_prefix('!') {
                (true, pattern)
            } else {
                (false, line)
            };
            let pattern = pattern.trim_start_matches('/').trim_end_matches('/');
            if !pattern.is_empty() {
                rules.push((include, pattern.to_string()));
            }
        }
        Ok(Self { rules })
    }

    fn is_ignored(&self, relative: &str) -> bool {
        let mut ignored = false;
        for (include, pattern) in &self.rules {
            if ignore_pattern_matches(pattern, relative) {
                ignored = !include;
            }
        }
        ignored
    }
}

fn wildcard_match(pattern: &[u8], value: &[u8]) -> bool {
    fn visit(pattern: &[u8], value: &[u8], pi: usize, vi: usize, memo: &mut std::collections::HashMap<(usize, usize), bool>) -> bool {
        if let Some(result) = memo.get(&(pi, vi)) {
            return *result;
        }
        let result = if pi == pattern.len() {
            vi == value.len()
        } else if pattern[pi] == b'*' {
            let double = pattern.get(pi + 1) == Some(&b'*');
            let next = pi + if double { 2 } else { 1 };
            // A globstar followed by a slash also matches zero directories:
            // **/*.tmp therefore matches both file.tmp and nested/file.tmp.
            let zero_directories = double && pattern.get(next) == Some(&b'/')
                && visit(pattern, value, next + 1, vi, memo);
            zero_directories
                || visit(pattern, value, next, vi, memo)
                || (vi < value.len() && (double || value[vi] != b'/')
                    && visit(pattern, value, pi, vi + 1, memo))
        } else if vi < value.len()
            && (pattern[pi] == b'?' && value[vi] != b'/'
                || pattern[pi] == value[vi])
        {
            visit(pattern, value, pi + 1, vi + 1, memo)
        } else {
            false
        };
        memo.insert((pi, vi), result);
        result
    }
    visit(pattern, value, 0, 0, &mut std::collections::HashMap::new())
}

fn ignore_pattern_matches(pattern: &str, relative: &str) -> bool {
    let anchored = pattern.contains('/');
    if anchored {
        let mut candidate = relative;
        loop {
            if wildcard_match(pattern.as_bytes(), candidate.as_bytes()) {
                return true;
            }
            match candidate.rsplit_once('/') {
                Some((parent, _)) => candidate = parent,
                None => break,
            }
        }
        false
    } else {
        relative.split('/').any(|part| wildcard_match(pattern.as_bytes(), part.as_bytes()))
    }
}

fn collect_files(root: &Path, dir: &Path, index_file: &str, ignore: &PackwizIgnore, out: &mut Vec<IndexEntry>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            bail!("Packwiz project cannot index symbolic links: {}", path.display());
        }
        let rel = path.strip_prefix(root)?.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>().join("/");
        if ty.is_dir() {
            let name = entry.file_name();
            // Keep walking ignored directories: a later negated rule may
            // re-include a file below them (for example "!cache/keep.txt").
            // The ignore matcher decides each descendant file independently.
            if name == ".git" || name == ".github" || name == "target" {
                continue;
            }
            collect_files(root, &path, index_file, ignore, out)?;
        } else if ty.is_file() {
            if rel == "pack.toml" || rel == index_file || rel == ".packwizignore"
                || rel == "waddon1-studio.json" || rel == "waddon1-studio.json.tmp"
                || rel.ends_with(".part") || ignore.is_ignored(&rel)
            {
                continue;
            }
            let metafile = rel.ends_with(".pw.toml");
            out.push(IndexEntry { file: rel, hash: String::new(), metafile: metafile.then_some(true), preserve: None, alias: None, hash_format: None });
        }
    }
    Ok(())
}

pub fn refresh(root: &Path) -> Result<usize> {
    let mut pack = load_project(root)?;
    let previous = read_index(root, &pack)?;
    let previous: std::collections::HashMap<String, IndexEntry> =
        previous.files.into_iter().map(|entry| (entry.file.clone(), entry)).collect();
    let mut files = Vec::new();
    let ignore = PackwizIgnore::load(root)?;
    collect_files(root, root, &pack.index.file, &ignore, &mut files)?;
    for entry in &mut files {
        if let Some(old) = previous.get(&entry.file) {
            entry.preserve = old.preserve;
            entry.alias.clone_from(&old.alias);
            entry.hash_format.clone_from(&old.hash_format);
        }
        let path = crate::util::safe_join(root, &entry.file)?;
        let bytes = std::fs::read(&path).with_context(|| format!("hashing {}", path.display()))?;
        let format = entry.hash_format.as_deref().unwrap_or(&pack.index.hash_format);
        entry.hash = packwiz_hash(format, &bytes)?;
    }
    files.sort_by(|a, b| a.file.cmp(&b.file));
    let index = Index { hash_format: pack.index.hash_format.clone(), files };
    let index_text = toml::to_string_pretty(&index)?;
    let index_path = crate::util::safe_join(root, &pack.index.file)?;
    if let Some(parent) = index_path.parent() { std::fs::create_dir_all(parent)?; }
    std::fs::write(&index_path, &index_text)?;
    pack.index.hash = packwiz_hash(&pack.index.hash_format, index_text.as_bytes())?;
    std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack)?)?;
    Ok(index.files.len())
}

pub fn validate(root: &Path) -> Result<usize> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    for entry in &index.files {
        let path = crate::util::safe_join(root, &entry.file)?;
        let bytes = std::fs::read(&path).with_context(|| format!("missing Packwiz file '{}'", entry.file))?;
        let format = entry.hash_format.as_deref().unwrap_or(&index.hash_format);
        let actual_hash = packwiz_hash(format, &bytes)?;
        if !actual_hash.eq_ignore_ascii_case(&entry.hash) {
            bail!("hash mismatch for '{}'; run refresh after editing files", entry.file);
        }
    }
    Ok(index.files.len())
}


// ---------------------------------------------------------------------------------------------
// Native Rust Modpack Studio integration.
// The project/index format is handled here; no external Packwiz executable is invoked.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct StudioMod {
    pub file: String,
    pub source: String,
    pub detail: String,
    pub icon_url: Option<String>,
    /// Source project ID used to resolve artwork; parsed with the metafile.
    pub icon_project_id: Option<String>,
    pub version_id: String,
    pub pinned: bool,
    pub available_versions: Vec<StudioModVersion>,
    pub versions_page: usize,
    pub versions_has_more: bool,
}

#[derive(Clone, Debug)]
pub struct StudioModVersion {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct StudioModUpdate {
    pub file: String,
    pub detail: String,
    pub source: String,
    pub current_version: String,
    pub available_version: String,
    pub available_id: String,
}

#[derive(Clone, Deserialize)]
struct ModrinthProject {
    id: String,
    title: String,
    project_type: String,
}
#[derive(Clone, Deserialize)]
struct ModrinthVersion {
    id: String,
    version_number: String,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    files: Vec<ModrinthFile>,
    #[serde(default)]
    dependencies: Vec<ModrinthDependency>,
}
#[derive(Clone, Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
    hashes: ModrinthHashes,
}
#[derive(Clone, Deserialize, Default)]
struct ModrinthHashes {
    sha1: Option<String>,
    sha512: Option<String>,
}
#[derive(Clone, Deserialize)]
struct ModrinthDependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

fn selected_loader(pack: &Pack) -> Option<&str> {
    if pack.versions.quilt.is_some() { Some("quilt") }
    else if pack.versions.fabric.is_some() { Some("fabric") }
    else if pack.versions.neoforge.is_some() { Some("neoforge") }
    else if pack.versions.forge.is_some() { Some("forge") }
    else { None }
}

fn safe_filename(name: &str) -> Result<&str> {
    if name.is_empty() || name == "." || name == ".."
        || name.contains('/') || name.contains('\\') || name.contains('\0')
    {
        bail!("the source returned an unsafe filename");
    }
    Ok(name)
}

/// Resolve a Packwiz metafile to the file it describes, preserving its directory.
fn metafile_target_path(metafile: &str, filename: &str) -> Result<String> {
    safe_filename(filename)?;
    let parent = Path::new(metafile).parent().and_then(Path::to_str).unwrap_or("");
    if parent.is_empty() || parent == "." { Ok(filename.to_string()) }
    else { Ok(format!("{parent}/{filename}")) }
}

fn write_modrinth_metafile(root: &Path, pack: &Pack, project: &ModrinthProject, version: &ModrinthVersion) -> Result<()> {
    let file = version.files.iter().find(|f| f.primary).or(version.files.first())
        .context("Modrinth version has no downloadable files")?;
    safe_filename(&file.filename)?;
    let hash = file.hashes.sha1.as_deref().map(|v| ("sha1", v))
        .or_else(|| file.hashes.sha512.as_deref().map(|v| ("sha512", v)))
        .context("Modrinth file has no supported SHA-1 or SHA-512 hash")?;
    let url = reqwest::Url::parse(&file.url).context("invalid Modrinth download URL")?;
    if url.scheme() != "https" || !url.host_str().is_some_and(|h| h == "cdn.modrinth.com") {
        bail!("refusing Modrinth download URL outside cdn.modrinth.com");
    }
    let meta_name = format!("{}.pw.toml", Path::new(&file.filename).file_stem()
        .and_then(|s| s.to_str()).unwrap_or("mod"));
    let meta_path = crate::util::safe_join(root, &format!("mods/{meta_name}"))?;
    if meta_path.exists() {
        bail!("'{}' is already in this project", project.title);
    }
    let mut value = toml::map::Map::new();
    value.insert("name".into(), toml::Value::String(project.title.clone()));
    value.insert("filename".into(), toml::Value::String(file.filename.clone()));
    value.insert("side".into(), toml::Value::String("both".into()));
    let mut download = toml::map::Map::new();
    download.insert("url".into(), toml::Value::String(file.url.clone()));
    download.insert("hash-format".into(), toml::Value::String(hash.0.into()));
    download.insert("hash".into(), toml::Value::String(hash.1.into()));
    value.insert("download".into(), toml::Value::Table(download));
    let mut update = toml::map::Map::new();
    let mut mr = toml::map::Map::new();
    // These names are the canonical Packwiz Modrinth updater fields.
    mr.insert("mod-id".into(), toml::Value::String(project.id.clone()));
    mr.insert("version".into(), toml::Value::String(version.id.clone()));
    update.insert("modrinth".into(), toml::Value::Table(mr));
    value.insert("update".into(), toml::Value::Table(update));
    std::fs::create_dir_all(meta_path.parent().context("metafile has no parent directory")?)?;
    std::fs::write(&meta_path, toml::to_string_pretty(&toml::Value::Table(value))?)?;
    let _ = pack;
    Ok(())
}

/// Add a Modrinth mod and all required Modrinth project dependencies.
/// Optional, incompatible, and embedded dependencies are intentionally not added.
pub async fn add_modrinth_project(root: &Path, project_id: &str) -> Result<String> {
    let id = project_id.trim();
    if id.is_empty() { bail!("a Modrinth project ID is required"); }
    let pack = load_project(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before adding mods")?.to_string();
    let mut queue = std::collections::VecDeque::from([(id.to_string(), None::<String>)]);
    let mut visited = std::collections::HashSet::new();
    let mut added = 0usize;

    while let Some((next_id, pinned_version)) = queue.pop_front() {
        if visited.len() >= 128 { bail!("Modrinth dependency graph exceeded the 128-mod safety limit"); }
        if !visited.insert(next_id.clone()) || modrinth_project_exists(root, &next_id)? { continue; }
        let project: ModrinthProject = crate::util::get_json(
            &format!("https://api.modrinth.com/v2/project/{next_id}")
        ).await.with_context(|| format!("looking up Modrinth project {next_id}"))?;
        if project.project_type != "mod" {
            bail!("required dependency '{}' is a {}, not a mod", project.title, project.project_type);
        }
        let (pinned, versions) = if let Some(version_id) = pinned_version.as_deref() {
            let pinned: ModrinthVersion = crate::util::get_json(
                &format!("https://api.modrinth.com/v2/version/{version_id}")
            ).await.with_context(|| format!("looking up pinned dependency version {version_id}"))?;
            if !pinned.game_versions.iter().any(|v| v == &pack.versions.minecraft)
                || !pinned.loaders.iter().any(|v| v == &loader) {
                bail!("pinned Modrinth dependency version {version_id} is incompatible with Minecraft {} / {}", pack.versions.minecraft, loader);
            }
            (Some(pinned), Vec::new())
        } else {
            let query = [
                ("loaders", serde_json::to_string(&[loader.as_str()])?),
                ("game_versions", serde_json::to_string(&[pack.versions.minecraft.clone()])?),
            ];
            let url = reqwest::Url::parse_with_params(
                &format!("https://api.modrinth.com/v2/project/{}/version", project.id), &query
            )?;
            let versions: Vec<ModrinthVersion> = crate::util::get_json(url.as_str()).await
                .with_context(|| format!("finding a compatible version for '{}'", project.title))?;
            (None, versions)
        };
        let version = if let Some(pinned) = pinned.as_ref() { pinned } else {
            versions.iter().find(|v| v.version_type == "release")
                .or(versions.first())
                .with_context(|| format!("'{}' has no version for Minecraft {} / {}", project.title, pack.versions.minecraft, loader))?
        };
        write_modrinth_metafile(root, &pack, &project, version)
            .with_context(|| format!("adding Modrinth project '{}'", project.title))?;
        refresh(root)?;
        added += 1;
        for dependency in version.dependencies.iter().filter(|d| d.dependency_type == "required") {
            if let Some(dependency_id) = dependency.project_id.clone() {
                if !visited.contains(&dependency_id) {
                    queue.push_back((dependency_id, dependency.version_id.clone()));
                }
            } else if let Some(version_id) = dependency.version_id.as_deref() {
                let pinned: ModrinthVersion = crate::util::get_json(
                    &format!("https://api.modrinth.com/v2/version/{version_id}")
                ).await.with_context(|| format!("resolving required pinned Modrinth version {version_id}"))?;
                let dependency_id = pinned.project_id.context("Modrinth pinned dependency response has no project_id")?;
                if !visited.contains(&dependency_id) {
                    queue.push_back((dependency_id, Some(version_id.to_string())));
                }
            }
        }
    }
    let count = refresh(root)?;
    Ok(format!("Added {added} Modrinth mod(s), including required dependencies, for Minecraft {} / {}. Packwiz index now contains {} files.", pack.versions.minecraft, loader, count))
}

fn modrinth_project_exists(root: &Path, project_id: &str) -> Result<bool> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    for entry in index.files.iter().filter(|entry| entry.file.starts_with("mods/") && entry.file.ends_with(".pw.toml")) {
        let path = crate::util::safe_join(root, &entry.file)?;
        let text = std::fs::read_to_string(path)?;
        let Ok(value) = toml::from_str::<toml::Value>(&text) else { continue; };
        let id = value.get("update").and_then(|v| v.get("modrinth"))
            .and_then(|v| v.get("mod-id")).and_then(toml::Value::as_str);
        if id == Some(project_id) { return Ok(true); }
    }
    Ok(false)
}

#[derive(Deserialize)]
struct CfSearchMod {
    id: u64,
    name: String,
    #[serde(default, rename = "classId")]
    class_id: Option<u64>,
}
#[derive(Clone, Deserialize)]
struct CfSearchFile {
    id: u64,
    #[serde(rename = "modId", default)]
    mod_id: Option<u64>,
    #[serde(rename = "fileName")]
    file_name: String,
    #[serde(rename = "displayName", default)]
    display_name: Option<String>,
    #[serde(rename = "fileDate", default)]
    file_date: Option<String>,
    #[serde(rename = "downloadUrl")]
    download_url: Option<String>,
    #[serde(default, rename = "releaseType")]
    release_type: u32,
    #[serde(default)]
    hashes: Vec<CfFileHash>,
    #[serde(default)]
    dependencies: Vec<CfFileDependency>,
}
#[derive(Clone, Deserialize)]
struct CfFileDependency {
    #[serde(rename = "modId")]
    mod_id: u64,
    #[serde(rename = "relationType")]
    relation_type: u32,
}
#[derive(Clone, Deserialize)]
struct CfFileHash { value: String, algo: u32 }

fn cf_loader_type(loader: &str) -> Result<u32> {
    match loader {
        "forge" => Ok(1),
        "liteloader" => Ok(3),
        "fabric" => Ok(4),
        "quilt" => Ok(5),
        "neoforge" => Ok(6),
        _ => bail!("unsupported CurseForge loader '{loader}'"),
    }
}

fn cf_api_key_for_runtime() -> Result<String> {
    if let Some(value) = std::env::var("WADDON1_CURSEFORGE_API_KEY").ok().filter(|v| !v.trim().is_empty()) {
        return Ok(value);
    }
    crate::secrets::get_curseforge_api_key()?
        .context("CurseForge search requires an API key. Add one in Account & Settings, or set WADDON1_CURSEFORGE_API_KEY in the launcher's environment.")
}

/// Search CurseForge and add the newest compatible release as a standard Packwiz metafile.
/// The API key is read at runtime and is never written to project files.

fn copy_migration_tree(source: &Path, destination: &Path) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if kind.is_symlink() {
            bail!("source migration will not copy symbolic links: {}", entry.path().display());
        } else if kind.is_dir() {
            copy_migration_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Migrate one source-managed mod in an isolated project copy. The original project
/// remains untouched until the replacement and its dependencies validate successfully.
pub async fn migrate_studio_mod(root: &Path, relative_file: &str, target_source: &str, target_id: &str) -> Result<String> {
    if !relative_file.starts_with("mods/") || !relative_file.ends_with(".pw.toml") {
        bail!("only indexed mods/*.pw.toml entries can be migrated");
    }
    if !matches!(target_source, "Modrinth" | "CurseForge") {
        bail!("unsupported migration target");
    }
    if target_id.trim().is_empty() {
        bail!("enter the destination platform's exact project ID");
    }
    let root = root.canonicalize().context("resolving Packwiz project directory")?;
    let current = list_studio_mods(&root)?.into_iter()
        .find(|item| item.file == relative_file)
        .context("the selected mod is no longer in this project; refresh the inventory")?;
    if !matches!(current.source.as_str(), "Modrinth" | "CurseForge") {
        bail!("local files and direct Packwiz URLs cannot be source-migrated");
    }
    if current.source == target_source {
        bail!("this mod already uses {target_source}");
    }
    let parent = root.parent().context("Packwiz project has no parent directory")?;
    let leaf = root.file_name().context("Packwiz project has no directory name")?.to_string_lossy();
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let suffix = format!("{}-{nonce}", std::process::id());
    let stage = parent.join(format!(".{leaf}.migration-stage-{suffix}"));
    let backup = parent.join(format!(".{leaf}.migration-backup-{suffix}"));
    if stage.exists() || backup.exists() {
        bail!("a migration workspace with this name already exists; retry in a moment");
    }
    let result: Result<String> = async {
        copy_migration_tree(&root, &stage)?;
        let replacement_summary = match target_source {
            "Modrinth" => add_modrinth_project(&stage, target_id.trim()).await?,
            "CurseForge" => add_curseforge_mod(&stage, target_id.trim()).await?,
            _ => unreachable!(),
        };
        let staged_inventory = refresh_inventory(&stage).await?;
        let expected_id = target_id.trim();
        let replacement_exists = staged_inventory.iter().any(|item| {
            item.source == target_source && item.icon_project_id.as_deref() == Some(expected_id)
        });
        if !replacement_exists {
            bail!("the destination project was not present after adding; the original mod was kept");
        }
        let old_path = crate::util::safe_join(&stage, relative_file)?;
        if !old_path.is_file() {
            bail!("the original metafile is missing from the staged project");
        }
        std::fs::remove_file(&old_path).context("removing the original mod from the staged project")?;
        refresh(&stage)?;
        validate(&stage).context("validating the migrated Packwiz project")?;
        std::fs::rename(&root, &backup).context("temporarily preserving the original project")?;
        if let Err(error) = std::fs::rename(&stage, &root) {
            let rollback = std::fs::rename(&backup, &root);
            if let Err(rollback_error) = rollback {
                bail!("migration swap failed ({error}) and automatic rollback failed ({rollback_error}); original project is preserved at {}", backup.display());
            }
            bail!("migration could not be finalized; the original project was restored: {error}");
        }
        let _ = std::fs::remove_dir_all(&backup);
        Ok(format!("Migrated '{}' from {} to {}. {} The replacement and project index were verified before the original entry was removed.", current.detail, current.source, target_source, replacement_summary))
    }.await;
    if stage.exists() { let _ = std::fs::remove_dir_all(&stage); }
    result
}


pub async fn add_curseforge_mod(root: &Path, query: &str) -> Result<String> {
    let query = query.trim();
    if query.is_empty() { bail!("enter a CurseForge mod name to search for"); }
    let key = cf_api_key_for_runtime()?;
    let pack = load_project(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before adding mods")?;
    let loader_type = cf_loader_type(loader)?;
    let project = if let Ok(project_id) = query.parse::<u64>() {
        let endpoint = format!("https://api.curseforge.com/v1/mods/{project_id}");
        let response: CfApiResponse<CfSearchMod> = cf_api_json(&endpoint, &key)
            .await.context("looking up the exact CurseForge project ID")?;
        if response.data.class_id != Some(6) {
            bail!("the supplied CurseForge ID is not a Minecraft mod project");
        }
        response.data
    } else {
        let search_url = reqwest::Url::parse_with_params(
            "https://api.curseforge.com/v1/mods/search",
            &[
                ("gameId", "432"),
                ("classId", "6"),
                ("searchFilter", query),
                ("gameVersion", pack.versions.minecraft.as_str()),
                ("modLoaderType", &loader_type.to_string()),
                ("pageSize", "20"),
                ("sortField", "2"),
                ("sortOrder", "desc"),
            ],
        )?;
        let search: CfApiResponse<Vec<CfSearchMod>> = cf_api_json(search_url.as_str(), &key)
            .await.context("searching CurseForge mods")?;
        search.data.into_iter().find(|m| m.class_id == Some(6))
            .context("no matching CurseForge mods were found")?
    };
    if curseforge_project_exists(root, project.id)? {
        bail!("'{}' is already in this Packwiz project", project.name);
    }

    let files_url = reqwest::Url::parse_with_params(
        &format!("https://api.curseforge.com/v1/mods/{}/files", project.id),
        &[
            ("gameVersion", pack.versions.minecraft.as_str()),
            ("modLoaderType", &loader_type.to_string()),
            ("pageSize", "50"),
            ("sortField", "2"),
            ("sortOrder", "desc"),
        ],
    )?;
    let files: CfApiResponse<Vec<CfSearchFile>> = cf_api_json(files_url.as_str(), &key)
        .await.context("finding a compatible CurseForge file")?;
    let file = files.data.iter().find(|f| f.release_type == 1)
        .or_else(|| files.data.first())
        .context("CurseForge has no file compatible with this Minecraft version and loader")?;
    safe_filename(&file.file_name)?;
    let mut visited = std::collections::HashSet::new();
    let added = add_curseforge_file_recursive(
        root, &pack, project.id, project.name.clone(), file.clone(), &key, loader_type, &mut visited, 0
    ).await?;
    let count = refresh(root)?;
    Ok(format!("Added {} compatible CurseForge mod file(s), including required dependencies, for Minecraft {} / {}. Packwiz index now contains {} files.", added, pack.versions.minecraft, loader, count))
}

#[allow(clippy::too_many_arguments)]
fn add_curseforge_file_recursive<'a>(
    root: &'a Path,
    pack: &'a Pack,
    project_id: u64,
    project_name: String,
    file: CfSearchFile,
    key: &'a str,
    loader_type: u32,
    visited: &'a mut std::collections::HashSet<u64>,
    depth: usize,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<usize>> + Send + 'a>> {
    Box::pin(async move {
        if depth > 16 { bail!("CurseForge dependency chain exceeded the 16-level safety limit"); }
        if visited.len() >= 128 { bail!("CurseForge dependency graph exceeded the 128-mod safety limit"); }
        if !visited.insert(project_id) || curseforge_project_exists(root, project_id)? {
            return Ok(0);
        }
        safe_filename(&file.file_name)?;
        let stem = Path::new(&file.file_name).file_stem()
            .and_then(|s| s.to_str()).unwrap_or("curseforge-mod");
        let mut meta_name = format!("{stem}.pw.toml");
        let mut meta_path = crate::util::safe_join(root, &format!("mods/{meta_name}"))?;
        if meta_path.exists() {
            meta_name = format!("{stem}-{project_id}.pw.toml");
            meta_path = crate::util::safe_join(root, &format!("mods/{meta_name}"))?;
        }
        if meta_path.exists() {
            bail!("cannot create a unique Packwiz metafile for CurseForge project {project_id}");
        }

        let mut value = toml::map::Map::new();
        value.insert("name".into(), toml::Value::String(project_name));
        value.insert("filename".into(), toml::Value::String(file.file_name.clone()));
        value.insert("side".into(), toml::Value::String("both".into()));
        if let Some(url) = file.download_url.as_deref().filter(|v| v.starts_with("https://")) {
            let mut download = toml::map::Map::new();
            download.insert("url".into(), toml::Value::String(url.to_string()));
            if let Some(hash) = file.hashes.iter().find(|h| h.algo == 1) {
                download.insert("hash-format".into(), toml::Value::String("sha1".into()));
                download.insert("hash".into(), toml::Value::String(hash.value.clone()));
            }
            value.insert("download".into(), toml::Value::Table(download));
        }
        let mut update = toml::map::Map::new();
        let mut cf = toml::map::Map::new();
        cf.insert("project-id".into(), toml::Value::Integer(project_id as i64));
        cf.insert("file-id".into(), toml::Value::Integer(file.id as i64));
        update.insert("curseforge".into(), toml::Value::Table(cf));
        value.insert("update".into(), toml::Value::Table(update));
        std::fs::create_dir_all(meta_path.parent().context("metafile has no parent directory")?)?;
        std::fs::write(&meta_path, toml::to_string_pretty(&toml::Value::Table(value))?)?;
        refresh(root)?;

        let mut added = 1usize;
        for dependency in file.dependencies.iter().filter(|dep| dep.relation_type == 3) {
            if curseforge_project_exists(root, dependency.mod_id)? { continue; }
            let mod_url = format!("https://api.curseforge.com/v1/mods/{}", dependency.mod_id);
            let info: CfApiResponse<CfSearchMod> = cf_api_json(&mod_url, key).await
                .with_context(|| format!("looking up required CurseForge dependency {}", dependency.mod_id))?;
            let files_url = reqwest::Url::parse_with_params(
                &format!("https://api.curseforge.com/v1/mods/{}/files", dependency.mod_id),
                &[
                    ("gameVersion", pack.versions.minecraft.as_str()),
                    ("modLoaderType", &loader_type.to_string()),
                    ("pageSize", "50"),
                    ("sortField", "2"),
                    ("sortOrder", "desc"),
                ],
            )?;
            let files: CfApiResponse<Vec<CfSearchFile>> = cf_api_json(files_url.as_str(), key).await
                .with_context(|| format!("finding a compatible file for required dependency {}", dependency.mod_id))?;
            let dep_file = files.data.iter().find(|f| f.release_type == 1)
                .or_else(|| files.data.first())
                .with_context(|| format!("required CurseForge dependency '{}' has no compatible file for Minecraft {}", info.data.name, pack.versions.minecraft))?;
            added += add_curseforge_file_recursive(
                root, pack, dependency.mod_id, info.data.name.clone(), dep_file.clone(), key,
                loader_type, visited, depth + 1
            ).await?;
        }
        Ok(added)
    })
}

fn curseforge_project_exists(root: &Path, project_id: u64) -> Result<bool> {
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    for entry in index.files.iter().filter(|entry| entry.file.starts_with("mods/") && entry.file.ends_with(".pw.toml")) {
        let path = crate::util::safe_join(root, &entry.file)?;
        let text = std::fs::read_to_string(path)?;
        let Ok(value) = toml::from_str::<toml::Value>(&text) else { continue; };
        let id = value.get("update").and_then(|v| v.get("curseforge"))
            .and_then(|v| v.get("project-id")).and_then(toml::Value::as_integer)
            .and_then(|v| u64::try_from(v).ok());
        if id == Some(project_id) { return Ok(true); }
    }
    Ok(false)
}

/// Refresh the Packwiz index using the native Rust index writer.
pub async fn refresh_with_packwiz(root: &Path) -> Result<String> {
    let count = refresh(root)?;
    Ok(format!("Packwiz index refreshed natively. {count} indexed file(s)."))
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

/// Read standard Packwiz index entries and metafiles.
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
            let updater = value.get("update");
            let mr = updater.and_then(|v| v.get("modrinth"));
            let cf = updater.and_then(|v| v.get("curseforge"));
            let source = if mr.is_some() { "Modrinth" } else if cf.is_some() { "CurseForge" } else { "Packwiz URL" };
            let version_id = mr.and_then(|v| v.get("version")).and_then(toml::Value::as_str)
                .map(str::to_owned).or_else(|| cf.and_then(|v| v.get("file-id")).and_then(toml::Value::as_integer).map(|v| v.to_string())).unwrap_or_default();
            let icon_project_id = mr.and_then(|v| v.get("mod-id")).and_then(toml::Value::as_str)
                .map(str::to_owned).or_else(|| cf.and_then(|v| v.get("project-id"))
                    .and_then(toml::Value::as_integer).map(|v| v.to_string()));
            let pinned = text.lines().any(|line| line.trim() == "# waddon1-pinned = true");
            mods.push(StudioMod { file: entry.file, source: source.into(), detail: title, icon_url: None, icon_project_id, version_id, pinned, available_versions: Vec::new(), versions_page: 0, versions_has_more: false });
        } else if entry.file.to_ascii_lowercase().ends_with(".jar") {
            let name = Path::new(&entry.file).file_name().and_then(|v| v.to_str()).unwrap_or("Mod JAR").to_string();
            mods.push(StudioMod { file: entry.file, source: "Local file".into(), detail: name, icon_url: None, icon_project_id: None, version_id: String::new(), pinned: false, available_versions: Vec::new(), versions_page: 0, versions_has_more: false });
        }
    }
    mods.sort_by(|a, b| a.detail.to_lowercase().cmp(&b.detail.to_lowercase()));
    Ok(mods)
}



#[derive(Deserialize)]
struct ModrinthProjectIcon { #[serde(default)] icon_url: Option<String> }
#[derive(Deserialize)]
struct CfModIcon { logo: Option<CfModLogo> }
#[derive(Deserialize)]
struct CfModLogo { url: Option<String> }
fn safe_mod_icon_url(value: &str) -> bool {
 reqwest::Url::parse(value).ok().is_some_and(|url| url.scheme()=="https" && (url.host_str()==Some("cdn.modrinth.com") || url.host_str()==Some("media.forgecdn.net")))
}
/// Fetch source artwork without making missing icons or unavailable API credentials fatal.
/// Fetch source artwork with a small concurrency limit. Missing icons and unavailable
/// CurseForge credentials remain non-fatal, and duplicate project IDs are requested once.
async fn populate_studio_mod_icons(mods: &mut [StudioMod]) {
    let curseforge_key = cf_api_key_for_runtime().ok();
    let mut pending = Vec::<(String, String)>::new();
    let mut seen = std::collections::HashSet::new();

    for item in mods.iter() {
        let Some(id) = item.icon_project_id.as_ref() else { continue };
        if item.source == "Modrinth" || (item.source == "CurseForge" && curseforge_key.is_some()) {
            let key = (item.source.clone(), id.clone());
            if seen.insert(key.clone()) {
                pending.push(key);
            }
        }
    }

    // Four requests at a time avoids serial latency without flooding either API.
    for batch in pending.chunks(4) {
        let results = futures_util::future::join_all(batch.iter().map(|(source, id)| {
            let source = source.clone();
            let id = id.clone();
            let key = curseforge_key.clone();
            async move {
                let url = if source == "Modrinth" {
                    let endpoint = format!("https://api.modrinth.com/v2/project/{id}");
                    crate::util::get_json::<ModrinthProjectIcon>(&endpoint).await
                        .ok()
                        .and_then(|project| project.icon_url)
                } else {
                    let endpoint = format!("https://api.curseforge.com/v1/mods/{id}");
                    match key {
                        Some(key) => cf_api_json::<CfApiResponse<CfModIcon>>(&endpoint, &key).await
                            .ok()
                            .and_then(|info| info.data.logo)
                            .and_then(|logo| logo.url),
                        None => None,
                    }
                };
                (source, id, url.filter(|value| safe_mod_icon_url(value)))
            }
        })).await;

        for (source, id, icon_url) in results {
            if let Some(item) = mods.iter_mut().find(|item| {
                item.source == source && item.icon_project_id.as_deref() == Some(id.as_str())
            }) {
                item.icon_url = icon_url;
            }
        }
    }
}

/// Fetch compatible CurseForge releases for a mod already in the Packwiz project.
pub async fn curseforge_mod_versions(root: &Path, relative_file: &str, page: usize) -> Result<(Vec<StudioModVersion>, bool)> {
    if !relative_file.starts_with("mods/") || !relative_file.ends_with(".pw.toml") {
        bail!("version browsing requires an indexed mods/*.pw.toml metafile");
    }
    let pack = load_project(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before browsing versions")?;
    let loader_type = cf_loader_type(loader)?;
    let path = crate::util::safe_join(root, relative_file)?;
    let raw = std::fs::read_to_string(path)?;
    let value: toml::Value = toml::from_str(&raw).context("reading mod metafile")?;
    let project_id = value.get("update").and_then(|v| v.get("curseforge"))
        .and_then(|v| v.get("project-id")).and_then(toml::Value::as_integer)
        .and_then(|v| u64::try_from(v).ok())
        .context("this Packwiz entry is not a CurseForge mod")?;
    let key = cf_api_key_for_runtime()?;
    let url = reqwest::Url::parse_with_params(
        &format!("https://api.curseforge.com/v1/mods/{project_id}/files"),
        &[
            ("gameVersion", pack.versions.minecraft.as_str()),
            ("modLoaderType", &loader_type.to_string()),
            ("pageSize", "50"),
            ("index", &(page.saturating_mul(50)).to_string()),
            ("sortField", "2"),
            ("sortOrder", "desc"),
        ],
    )?;
    let files: CfApiResponse<Vec<CfSearchFile>> = cf_api_json(url.as_str(), &key).await
        .context("loading compatible CurseForge releases")?;
    let result_count = files.data.len();
    let versions = files.data.into_iter()
        .filter(|file| file.mod_id.is_none_or(|id| id == project_id))
        .map(|file| {
            let release = match file.release_type { 1 => "Release", 2 => "Beta", 3 => "Alpha", _ => "Other" };
            let title = file.display_name.filter(|s| !s.trim().is_empty()).unwrap_or(file.file_name);
            let date = file.file_date.map(|d| d.chars().take(10).collect::<String>()).unwrap_or_default();
            let label = if date.is_empty() { format!("{title} · {release} · #{}", file.id) }
                else { format!("{title} · {release} · {date} · #{}", file.id) };
            StudioModVersion { id: file.id.to_string(), label }
        }).collect::<Vec<_>>();
    if versions.is_empty() { bail!("CurseForge returned no compatible releases for this Minecraft version and loader"); }
    let has_more = files.pagination.as_ref().and_then(|p| p.total_count)
        .map(|total| page.saturating_mul(50).saturating_add(result_count) < total)
        .unwrap_or(result_count == 50);
    Ok((versions, has_more))
}

/// Toggle a Packwiz Studio version lock without changing standard updater metadata.
pub fn set_mod_pinned(root: &Path, relative_file: &str, pinned: bool) -> Result<String> {
    if !relative_file.starts_with("mods/") || !relative_file.ends_with(".pw.toml") {
        bail!("only indexed mods/*.pw.toml metafiles can be pinned");
    }
    let path = crate::util::safe_join(root, relative_file)?;
    let raw = std::fs::read_to_string(&path)?;
    let mut lines: Vec<&str> = raw.lines().filter(|line| line.trim() != "# waddon1-pinned = true").collect();
    if pinned { lines.push("# waddon1-pinned = true"); }
    let mut updated = lines.join("\n");
    updated.push('\n');
    std::fs::write(&path, updated)?;
    refresh(root)?;
    Ok(format!("{} version lock for {}", if pinned { "Pinned" } else { "Unpinned" }, relative_file))
}

fn set_download_metadata(value: &mut toml::Value, url: String, hash_format: String, hash: String) -> Result<()> {
    let table = value.as_table_mut().context("invalid mod metafile")?;
    let download = table.entry(String::from("download"))
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()))
        .as_table_mut()
        .context("download metadata must be a TOML table")?;
    download.insert("url".into(), toml::Value::String(url));
    download.insert("hash-format".into(), toml::Value::String(hash_format));
    download.insert("hash".into(), toml::Value::String(hash));
    Ok(())
}

/// Select an exact Modrinth version ID or CurseForge file ID for a project mod.
pub async fn set_mod_version(root: &Path, relative_file: &str, version_id: &str) -> Result<String> {
    if !relative_file.starts_with("mods/") || !relative_file.ends_with(".pw.toml") {
        bail!("only indexed mods/*.pw.toml metafiles support version selection");
    }
    let version_id = version_id.trim();
    if version_id.is_empty() { bail!("enter a Modrinth version ID or CurseForge file ID"); }
    let path = crate::util::safe_join(root, relative_file)?;
    let raw = std::fs::read_to_string(&path)?;
    let was_pinned = raw.lines().any(|line| line.trim() == "# waddon1-pinned = true");
    let mut value: toml::Value = toml::from_str(&raw).context("reading mod metafile")?;
    let mr_project = value.get("update").and_then(|v| v.get("modrinth"))
        .and_then(|v| v.get("mod-id")).and_then(toml::Value::as_str).map(str::to_owned);
    let cf_project = value.get("update").and_then(|v| v.get("curseforge"))
        .and_then(|v| v.get("project-id")).and_then(toml::Value::as_integer);

    let (filename, url, hash_format, hash, source) = if let Some(project_id) = mr_project {
        let selected: ModrinthVersion = crate::util::get_json(&format!("https://api.modrinth.com/v2/version/{version_id}"))
            .await.context("looking up selected Modrinth version")?;
        if selected.project_id.as_deref() != Some(project_id.as_str()) {
            bail!("selected Modrinth version does not belong to this mod");
        }
        let file = selected.files.iter().find(|f| f.primary).or(selected.files.first())
            .context("selected Modrinth version has no downloadable file")?;
        safe_filename(&file.filename)?;
        let parsed = reqwest::Url::parse(&file.url)?;
        if parsed.scheme() != "https" || parsed.host_str() != Some("cdn.modrinth.com") {
            bail!("refusing Modrinth download URL outside cdn.modrinth.com");
        }
        let (format, digest) = file.hashes.sha1.as_deref().map(|v| ("sha1", v))
            .or_else(|| file.hashes.sha512.as_deref().map(|v| ("sha512", v)))
            .context("selected Modrinth file has no supported hash")?;
        (file.filename.clone(), file.url.clone(), format.to_string(), digest.to_string(), "modrinth")
    } else if let Some(project_id) = cf_project {
        let project_id = u64::try_from(project_id).context("invalid CurseForge project ID")?;
        let file_id: u64 = version_id.parse().context("CurseForge file ID must be numeric")?;
        let key = cf_api_key_for_runtime()?;
        let selected: CfApiResponse<CfFileInfo> = cf_api_json(
            &format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}"), &key
        ).await.context("looking up selected CurseForge file")?;
        let file = selected.data;
        if file.mod_id != Some(project_id) {
            bail!("selected CurseForge file does not belong to this mod");
        }
        safe_filename(&file.file_name)?;
        let download_url = if let Some(url) = file.download_url.filter(|url| !url.trim().is_empty()) {
            url
        } else {
            let endpoint = format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}/download-url");
            let resolved: CfApiResponse<String> = cf_api_json(&endpoint, &key).await
                .context("resolving selected CurseForge file download URL")?;
            resolved.data
        };
        let parsed = reqwest::Url::parse(&download_url)?;
        if parsed.scheme() != "https" || parsed.host_str() != Some("edge.forgecdn.net") {
            bail!("refusing CurseForge download URL outside edge.forgecdn.net");
        }
        let digest = file.hashes.iter().find(|h| h.algo == 1)
            .context("selected CurseForge file has no SHA-1 hash")?.value.clone();
        (file.file_name, download_url, "sha1".to_string(), digest, "curseforge")
    } else {
        bail!("manual version selection is available for Modrinth and CurseForge mods");
    };

    safe_filename(&filename)?;
    value.as_table_mut().context("invalid mod metafile")?
        .insert("filename".into(), toml::Value::String(filename));
    set_download_metadata(&mut value, url, hash_format, hash)?;
    {
        let updater = value.get_mut("update").and_then(toml::Value::as_table_mut)
            .context("updater metadata is missing")?;
        if source == "modrinth" {
            updater.get_mut("modrinth").and_then(toml::Value::as_table_mut)
                .context("Modrinth updater metadata is missing")?
                .insert("version".into(), toml::Value::String(version_id.to_string()));
        } else {
            updater.get_mut("curseforge").and_then(toml::Value::as_table_mut)
                .context("CurseForge updater metadata is missing")?
                .insert("file-id".into(), toml::Value::Integer(version_id.parse()?));
        }
    }
    let mut updated = toml::to_string_pretty(&value)?;
    if was_pinned { updated.push_str("\n# waddon1-pinned = true\n"); }
    std::fs::write(&path, updated)?;
    refresh(root)?;
    Ok(format!("Selected version {version_id} for {}", relative_file))
}

/// Check every supported, unpinned Packwiz mod for a newer compatible release.
/// Checking never modifies project files; each result can be accepted independently.
pub async fn check_studio_updates(root: &Path) -> Result<(Vec<StudioModUpdate>, Vec<String>)> {
    let pack = load_project(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before checking mod updates")?.to_string();
    let mods = list_studio_mods(root)?;
    let mut updates = Vec::new();
    let mut errors = Vec::new();

    for item in mods {
        if item.pinned || !matches!(item.source.as_str(), "Modrinth" | "CurseForge") {
            continue;
        }
        let result: Result<Option<StudioModUpdate>> = async {
            let path = crate::util::safe_join(root, &item.file)?;
            let raw = std::fs::read_to_string(&path)?;
            let value: toml::Value = toml::from_str(&raw)
                .with_context(|| format!("reading {}", item.file))?;
            let updater = value.get("update");
            if let Some(mr) = updater.and_then(|v| v.get("modrinth")) {
                let project_id = mr.get("mod-id").and_then(toml::Value::as_str)
                    .context("Modrinth updater has no mod-id")?;
                let query = [
                    ("loaders", serde_json::to_string(&[loader.as_str()])?),
                    ("game_versions", serde_json::to_string(&[pack.versions.minecraft.clone()])?),
                ];
                let url = reqwest::Url::parse_with_params(
                    &format!("https://api.modrinth.com/v2/project/{project_id}/version"), &query
                )?;
                let versions: Vec<ModrinthVersion> = crate::util::get_json(url.as_str()).await
                    .with_context(|| format!("checking updates for {}", item.detail))?;
                let latest = versions.iter().find(|v| v.version_type == "release")
                    .or(versions.first()).context("Modrinth returned no compatible versions")?;
                Ok((latest.id != item.version_id).then(|| StudioModUpdate {
                    file: item.file.clone(),
                    detail: item.detail.clone(),
                    source: "Modrinth".into(),
                    current_version: item.version_id.clone(),
                    available_version: latest.version_number.clone(),
                    available_id: latest.id.clone(),
                }))
            } else if let Some(cf) = updater.and_then(|v| v.get("curseforge")) {
                let project_id = cf.get("project-id").and_then(toml::Value::as_integer)
                    .and_then(|v| u64::try_from(v).ok()).context("invalid CurseForge project-id")?;
                let current_id = cf.get("file-id").and_then(toml::Value::as_integer)
                    .and_then(|v| u64::try_from(v).ok()).context("invalid CurseForge file-id")?;
                let key = cf_api_key_for_runtime()?;
                let loader_type = cf_loader_type(&loader)?;
                let url = reqwest::Url::parse_with_params(
                    &format!("https://api.curseforge.com/v1/mods/{project_id}/files"),
                    &[
                        ("gameVersion", pack.versions.minecraft.as_str()),
                        ("modLoaderType", &loader_type.to_string()),
                        ("pageSize", "50"),
                        ("sortField", "2"),
                        ("sortOrder", "desc"),
                    ],
                )?;
                let files: CfApiResponse<Vec<CfSearchFile>> = cf_api_json(url.as_str(), &key).await
                    .with_context(|| format!("checking CurseForge updates for {}", item.detail))?;
                let latest = files.data.iter().filter(|f| f.mod_id.is_none_or(|id| id == project_id))
                    .find(|f| f.release_type == 1)
                    .or_else(|| files.data.iter().find(|f| f.mod_id.is_none_or(|id| id == project_id)))
                    .context("CurseForge returned no compatible files")?;
                let label = latest.display_name.as_deref().filter(|v| !v.trim().is_empty())
                    .unwrap_or(&latest.file_name).to_string();
                Ok((latest.id != current_id).then(|| StudioModUpdate {
                    file: item.file.clone(),
                    detail: item.detail.clone(),
                    source: "CurseForge".into(),
                    current_version: current_id.to_string(),
                    available_version: label,
                    available_id: latest.id.to_string(),
                }))
            } else {
                Ok(None)
            }
        }.await;
        match result {
            Ok(Some(update)) => updates.push(update),
            Ok(None) => {},
            Err(error) => errors.push(format!("{}: {error:#}", item.detail)),
        }
    }
    updates.sort_by(|a, b| a.detail.to_lowercase().cmp(&b.detail.to_lowercase()));
    Ok((updates, errors))
}

/// Apply one previously reviewed mod update. Only the selected metafile is changed.
pub async fn apply_studio_mod_update(root: &Path, relative_file: &str, version_id: &str) -> Result<String> {
    let inventory = list_studio_mods(root)?;
    let item = inventory.iter().find(|item| item.file == relative_file)
        .context("the selected mod is no longer in this Packwiz project")?;
    if item.pinned {
        bail!("this mod has been pinned since the update check; unpin it before updating");
    }
    let _message = set_mod_version(root, relative_file, version_id).await?;
    Ok(format!("Updated {}", item.detail))
}

pub async fn refresh_inventory(root: &Path) -> Result<Vec<StudioMod>> {
    refresh(root)?;
    let mut mods = list_studio_mods(root)?;
    populate_studio_mod_icons(&mut mods).await;
    Ok(mods)
}

fn export_destination(root: &Path, destination: &Path) -> Result<PathBuf> {
    let destination = if destination.is_absolute() { destination.to_path_buf() }
        else { std::env::current_dir()?.join(destination) };
    if destination.starts_with(root) {
        bail!("export destination must be outside the Packwiz project folder");
    }
    Ok(destination)
}

#[derive(Serialize)]
struct MrpackIndex {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    game: String,
    name: String,
    #[serde(rename = "versionId")]
    version_id: String,
    summary: String,
    files: Vec<MrpackFile>,
    dependencies: std::collections::BTreeMap<String, String>,
}
#[derive(Serialize)]
struct MrpackFile {
    path: String,
    hashes: std::collections::BTreeMap<String, String>,
    env: MrpackEnv,
    downloads: Vec<String>,
    #[serde(rename = "fileSize")]
    file_size: u64,
}
#[derive(Serialize)]
struct MrpackEnv { client: String, server: String }

#[derive(Deserialize)]
struct CfApiResponse<T> {
    data: T,
    #[serde(default)]
    pagination: Option<CfPagination>,
}
#[derive(Deserialize)]
struct CfPagination {
    #[serde(rename = "totalCount")]
    total_count: Option<usize>,
}
#[derive(Deserialize)]
struct CfModInfo {
    #[serde(rename = "allowModDistribution")]
    allow_mod_distribution: Option<bool>,
}
#[derive(Deserialize)]
struct CfFileInfo {
    #[serde(rename = "modId", default)]
    mod_id: Option<u64>,
    #[serde(rename = "fileName")]
    file_name: String,
    #[serde(rename = "fileLength")]
    file_length: u64,
    #[serde(default)]
    hashes: Vec<CfFileHash>,
    #[serde(rename = "downloadUrl")]
    download_url: Option<String>,
}
fn cf_api_key() -> Result<String> {
    if let Some(value) = std::env::var("WADDON1_CURSEFORGE_API_KEY").ok().filter(|v| !v.trim().is_empty()) {
        return Ok(value);
    }
    crate::secrets::get_curseforge_api_key()?
        .context("CurseForge downloads in .mrpack export require an API key. Add one in Modpack Studio, or set WADDON1_CURSEFORGE_API_KEY in the launcher's environment.")
}

async fn cf_api_json<T: for<'de> Deserialize<'de>>(url: &str, key: &str) -> Result<T> {
    crate::util::http().get(url).header("x-api-key", key).send().await
        .with_context(|| format!("requesting CurseForge API: {url}"))?
        .error_for_status().with_context(|| format!("CurseForge API request failed: {url}"))?
        .json::<T>().await.with_context(|| format!("parsing CurseForge API response: {url}"))
}

async fn cf_download(url: &str, key: &str) -> Result<Vec<u8>> {
    let mut current = reqwest::Url::parse(url).context("CurseForge returned an invalid download URL")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    for _ in 0..=5 {
        if current.scheme() != "https" || current.host_str() != Some("edge.forgecdn.net") {
            bail!("refusing CurseForge download from an unapproved host: {}", current.host_str().unwrap_or("unknown"));
        }
        let mut response = client.get(current.clone()).header("x-api-key", key).send().await
            .context("downloading CurseForge file")?;
        if response.status().is_redirection() {
            let location = response.headers().get(reqwest::header::LOCATION)
                .context("CurseForge CDN redirect has no Location header")?.to_str()?;
            current = current.join(location).context("invalid CurseForge CDN redirect")?;
            continue;
        }
        response.error_for_status_ref().context("CurseForge CDN rejected the file download")?;
        if response.content_length().is_some_and(|n| n > crate::util::MAX_DOWNLOAD as u64) {
            bail!("CurseForge file exceeds the launcher download limit");
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len().saturating_add(chunk.len()) > crate::util::MAX_DOWNLOAD {
                bail!("CurseForge file exceeds the launcher download limit");
            }
            bytes.extend_from_slice(&chunk);
        }
        return Ok(bytes);
    }
    bail!("CurseForge download exceeded the redirect limit")
}

async fn resolve_curseforge_file(project_id: u64, file_id: u64, key: &str) -> Result<(String, Vec<u8>)> {
    let base = format!("https://api.curseforge.com/v1/mods/{project_id}");
    let project: CfApiResponse<CfModInfo> = cf_api_json(&base, key).await
        .context("checking CurseForge project distribution permission")?;
    if project.data.allow_mod_distribution != Some(true) {
        bail!("CurseForge project {project_id} does not permit third-party distribution; it cannot be bundled in an .mrpack");
    }
    let file_url = format!("{base}/files/{file_id}");
    let file: CfApiResponse<CfFileInfo> = cf_api_json(&file_url, key).await
        .context("resolving CurseForge file metadata")?;
    if file.data.file_name.trim().is_empty() {
        bail!("CurseForge returned an empty filename for file {file_id}");
    }
    safe_filename(&file.data.file_name)?;
    let download_url = if let Some(url) = file.data.download_url.filter(|u| !u.trim().is_empty()) {
        url
    } else {
        let endpoint = format!("{file_url}/download-url");
        let result: CfApiResponse<String> = cf_api_json(&endpoint, key).await
            .context("resolving CurseForge CDN download URL")?;
        result.data
    };
    let bytes = cf_download(&download_url, key).await?;
    if bytes.len() as u64 != file.data.file_length {
        bail!("CurseForge file size mismatch for {}: expected {}, received {}", file.data.file_name, file.data.file_length, bytes.len());
    }
    if let Some(hash) = file.data.hashes.iter().find(|h| h.algo == 1) {
        let got = crate::util::hex(sha1::Sha1::digest(&bytes));
        if !got.eq_ignore_ascii_case(&hash.value) {
            bail!("CurseForge SHA-1 verification failed for {}", file.data.file_name);
        }
    }
    Ok((file.data.file_name, bytes))
}

fn mrpack_env(value: &toml::Value) -> MrpackEnv {
    let side = value.get("side").and_then(toml::Value::as_str).unwrap_or("both");
    let optional = value.get("option").and_then(|v| v.get("optional"))
        .and_then(toml::Value::as_bool).unwrap_or(false);
    let installed = if optional { "optional" } else { "required" };
    match side {
        "client" => MrpackEnv { client: installed.into(), server: "unsupported".into() },
        "server" => MrpackEnv { client: "unsupported".into(), server: installed.into() },
        "unsupported" => MrpackEnv { client: "unsupported".into(), server: "unsupported".into() },
        _ => MrpackEnv { client: installed.into(), server: installed.into() },
    }
}

fn mrpack_hashes(bytes: &[u8]) -> std::collections::BTreeMap<String, String> {
    let mut hashes = std::collections::BTreeMap::new();
    hashes.insert("sha1".into(), crate::util::hex(sha1::Sha1::digest(bytes)));
    hashes.insert("sha512".into(), crate::util::hex(sha2::Sha512::digest(bytes)));
    hashes
}

fn cf_update_ids(value: &toml::Value) -> Option<(u64, u64)> {
    let cf = value.get("update")?.get("curseforge")?;
    let project = cf.get("project-id")?.as_integer().and_then(|v| u64::try_from(v).ok())?;
    let file = cf.get("file-id")?.as_integer().and_then(|v| u64::try_from(v).ok())?;
    Some((project, file))
}

/// Build a standard .mrpack. CurseForge entries are resolved through its official API,
/// downloaded and verified, then embedded under overrides/mods instead of being exported
/// as CurseForge project/file references. This makes the resulting .mrpack self-contained
/// for those files while respecting each project's distribution permission.
pub async fn export_mrpack(root: &Path, destination: &Path) -> Result<String> {
    crate::events::emit(crate::events::Event::PackwizProgress("Preparing .mrpack export: refreshing Packwiz index…".into()));
    let dest = export_destination(root, destination)?;
    let count = refresh(root)?;
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    let cf_key = if index.files.iter().any(|entry| entry.file.ends_with(".pw.toml")) {
        Some(cf_api_key().ok())
    } else { None };

    let mut mr_files = Vec::new();
    let mut zip_entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut cf_count = 0usize;
    let total_entries = index.files.len();

    for (position, entry) in index.files.iter().enumerate() {
        crate::events::emit(crate::events::Event::PackwizProgress(format!(
            "Exporting file {}/{}: {}", position + 1, total_entries, entry.file
        )));
        if entry.file == "pack.toml" || entry.file == pack.index.file || entry.file.ends_with(".pw.toml") {
            if !entry.file.ends_with(".pw.toml") { continue; }
        }
        let source_path = crate::util::safe_join(root, &entry.file)?;
        if entry.file.ends_with(".pw.toml") {
            let text = std::fs::read_to_string(&source_path)
                .with_context(|| format!("reading Packwiz metafile {}", entry.file))?;
            let meta: toml::Value = toml::from_str(&text)
                .with_context(|| format!("parsing Packwiz metafile {}", entry.file))?;
            let filename = meta.get("filename").and_then(toml::Value::as_str)
                .context("Packwiz metafile has no filename")?;
            safe_filename(filename)?;
            let relative = metafile_target_path(&entry.file, filename)?;
            let env = mrpack_env(&meta);
            if let Some((project_id, file_id)) = cf_update_ids(&meta) {
                let key = cf_key.as_ref().and_then(|v| v.as_ref())
                    .context("This pack contains CurseForge mods. Set WADDON1_CURSEFORGE_API_KEY to an official CurseForge API key before exporting .mrpack.")?;
                let (resolved_name, bytes) = resolve_curseforge_file(project_id, file_id, key).await
                    .with_context(|| format!("exporting CurseForge mod {} (project {project_id}, file {file_id})", meta.get("name").and_then(toml::Value::as_str).unwrap_or(filename)))?;
                if resolved_name != filename {
                    bail!("CurseForge filename mismatch: Packwiz metadata says '{filename}', API returned '{resolved_name}'. Refresh the CurseForge metafile before exporting.");
                }
                let prefix = if env.client == "unsupported" { "server-overrides" } else if env.server == "unsupported" { "client-overrides" } else { "overrides" };
                zip_entries.push((format!("{prefix}/{relative}"), bytes));
                cf_count += 1;
            } else {
                let download = meta.get("download").context("Packwiz metafile has no [download] section")?;
                let url = download.get("url").and_then(toml::Value::as_str)
                    .context("Packwiz download URL is missing (and this is not a CurseForge metafile)")?;
                let parsed = reqwest::Url::parse(url).context("invalid Packwiz download URL")?;
                let allowed = parsed.scheme() == "https" && matches!(parsed.host_str(), Some("cdn.modrinth.com" | "github.com" | "raw.githubusercontent.com" | "gitlab.com"));
                if !allowed { bail!("refusing to export a Packwiz URL from an unapproved host: {}", parsed.host_str().unwrap_or("unknown")); }
                let bytes = crate::util::get_bytes(url).await.context("downloading external Packwiz file to verify its size and hashes")?;
                if let (Some(format), Some(expected)) = (
                    download.get("hash-format").and_then(toml::Value::as_str),
                    download.get("hash").and_then(toml::Value::as_str)
                ) {
                    let got = packwiz_hash(format, &bytes)
                        .with_context(|| format!("verifying Packwiz hash for {filename}"))?;
                    if !got.eq_ignore_ascii_case(expected) {
                        bail!("{format} hash mismatch for {filename}");
                    }
                }
                mr_files.push(MrpackFile {
                    path: relative,
                    hashes: mrpack_hashes(&bytes),
                    env,
                    downloads: vec![url.to_string()],
                    file_size: bytes.len() as u64,
                });
            }
        } else {
            let bytes = std::fs::read(&source_path)
                .with_context(|| format!("reading Packwiz project file {}", entry.file))?;
            if entry.file.starts_with("mods/") {
                let prefix = "overrides";
                zip_entries.push((format!("{prefix}/{}", entry.file), bytes));
            } else {
                zip_entries.push((format!("overrides/{}", entry.file), bytes));
            }
        }
    }

    crate::events::emit(crate::events::Event::PackwizProgress("Writing .mrpack archive…".into()));
    let mut dependencies = std::collections::BTreeMap::new();
    dependencies.insert("minecraft".to_string(), pack.versions.minecraft.clone());
    for (key, value) in [
        ("fabric-loader", pack.versions.fabric.as_ref()),
        ("quilt-loader", pack.versions.quilt.as_ref()),
        ("forge", pack.versions.forge.as_ref()),
        ("neoforge", pack.versions.neoforge.as_ref()),
    ] {
        if let Some(value) = value { dependencies.insert(key.into(), value.clone()); }
    }
    let manifest = MrpackIndex {
        format_version: 1,
        game: "minecraft".into(),
        name: pack.name.clone(),
        version_id: pack.version.clone().unwrap_or_else(|| "1.0.0".into()),
        summary: pack.description.clone().unwrap_or_default(),
        files: mr_files,
        dependencies,
    };

    if let Some(parent) = dest.parent() { std::fs::create_dir_all(parent)?; }
    let tmp = dest.with_extension(format!("{}.tmp", dest.extension().and_then(|v| v.to_str()).unwrap_or("mrpack")));
    let file = std::fs::File::create(&tmp)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in zip_entries {
        zip.start_file(name, options.clone())?;
        use std::io::Write;
        zip.write_all(&bytes)?;
    }
    zip.start_file("modrinth.index.json", options)?;
    use std::io::Write;
    zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    zip.finish()?;
    if dest.exists() { std::fs::remove_file(&dest).with_context(|| format!("replacing {}", dest.display()))?; }
    std::fs::rename(&tmp, &dest).with_context(|| format!("finalizing {}", dest.display()))?;
    Ok(format!("Exported {}. Downloaded and embedded {cf_count} CurseForge mod file(s). Packwiz index refreshed with {count} file(s).", dest.display()))
}

#[derive(Serialize)]
struct CurseForgeManifest {
    #[serde(rename = "manifestType")]
    manifest_type: String,
    #[serde(rename = "manifestVersion")]
    manifest_version: u32,
    name: String,
    version: String,
    author: String,
    minecraft: CurseForgeMinecraft,
    files: Vec<CurseForgeManifestFile>,
    overrides: String,
}
#[derive(Serialize)]
struct CurseForgeMinecraft {
    version: String,
    #[serde(rename = "modLoaders")]
    mod_loaders: Vec<CurseForgeManifestLoader>,
}
#[derive(Serialize)]
struct CurseForgeManifestLoader {
    id: String,
    primary: bool,
}
#[derive(Serialize)]
struct CurseForgeManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    required: bool,
}

fn curseforge_manifest_loader(pack: &Pack) -> Result<Vec<CurseForgeManifestLoader>> {
    let mut loaders = Vec::new();
    for (name, version) in [
        ("fabric", pack.versions.fabric.as_ref()),
        ("quilt", pack.versions.quilt.as_ref()),
        ("forge", pack.versions.forge.as_ref()),
        ("neoforge", pack.versions.neoforge.as_ref()),
        ("liteloader", pack.versions.liteloader.as_ref()),
    ] {
        if let Some(version) = version {
            let id = format!("{name}-{version}");
            loaders.push(CurseForgeManifestLoader { id, primary: loaders.is_empty() });
        }
    }
    Ok(loaders)
}

/// Export a standard CurseForge manifest ZIP. CurseForge mods remain project/file
/// references in manifest.json; other Packwiz mods are embedded in overrides/mods.
pub async fn export_curseforge(root: &Path, destination: &Path) -> Result<String> {
    let dest = export_destination(root, destination)?;
    let count = refresh(root)?;
    let pack = load_project(root)?;
    let index = read_index(root, &pack)?;
    let mut manifest_files = Vec::new();
    let mut zip_entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut seen_cf = std::collections::HashSet::new();

    for entry in &index.files {
        if entry.file == "pack.toml" || entry.file == pack.index.file { continue; }
        let source_path = crate::util::safe_join(root, &entry.file)?;
        if entry.file.ends_with(".pw.toml") {
            let text = std::fs::read_to_string(&source_path)
                .with_context(|| format!("reading Packwiz metafile {}", entry.file))?;
            let meta: toml::Value = toml::from_str(&text)
                .with_context(|| format!("parsing Packwiz metafile {}", entry.file))?;
            let filename = meta.get("filename").and_then(toml::Value::as_str)
                .context("Packwiz metafile has no filename")?;
            safe_filename(filename)?;
            let relative = metafile_target_path(&entry.file, filename)?;
            if let Some((project_id, file_id)) = cf_update_ids(&meta) {
                if seen_cf.insert((project_id, file_id)) {
                    let optional = meta.get("option").and_then(|v| v.get("optional"))
                        .and_then(toml::Value::as_bool).unwrap_or(false);
                    manifest_files.push(CurseForgeManifestFile {
                        project_id, file_id, required: !optional,
                    });
                }
            } else {
                let download = meta.get("download").context("non-CurseForge Packwiz metafile has no [download] section")?;
                let url = download.get("url").and_then(toml::Value::as_str)
                    .context("non-CurseForge Packwiz metafile has no download URL")?;
                let parsed = reqwest::Url::parse(url).context("invalid Packwiz download URL")?;
                let allowed = parsed.scheme() == "https" && matches!(parsed.host_str(),
                    Some("cdn.modrinth.com" | "github.com" | "raw.githubusercontent.com" | "gitlab.com"));
                if !allowed {
                    bail!("refusing to export a Packwiz URL from an unapproved host: {}", parsed.host_str().unwrap_or("unknown"));
                }
                let bytes = crate::util::get_bytes(url).await
                    .with_context(|| format!("downloading non-CurseForge mod {filename} for overrides"))?;
                if let (Some(format), Some(expected)) = (
                    download.get("hash-format").and_then(toml::Value::as_str),
                    download.get("hash").and_then(toml::Value::as_str),
                ) {
                    let got = packwiz_hash(format, &bytes)
                        .with_context(|| format!("verifying Packwiz hash for {filename}"))?;
                    if !got.eq_ignore_ascii_case(expected) {
                        bail!("{format} hash mismatch for {filename}");
                    }
                }
                zip_entries.push((format!("overrides/{relative}"), bytes));
            }
        } else {
            let bytes = std::fs::read(&source_path)
                .with_context(|| format!("reading Packwiz project file {}", entry.file))?;
            let archive_path = if entry.file.starts_with("mods/") {
                format!("overrides/{}", entry.file)
            } else {
                format!("overrides/{}", entry.file)
            };
            zip_entries.push((archive_path, bytes));
        }
    }

    let manifest = CurseForgeManifest {
        manifest_type: "minecraftModpack".into(),
        manifest_version: 1,
        name: pack.name.clone(),
        version: pack.version.clone().unwrap_or_else(|| "1.0.0".into()),
        author: pack.author.clone().unwrap_or_else(|| "Unknown".into()),
        minecraft: CurseForgeMinecraft {
            version: pack.versions.minecraft.clone(),
            mod_loaders: curseforge_manifest_loader(&pack)?,
        },
        files: manifest_files,
        overrides: "overrides".into(),
    };

    if let Some(parent) = dest.parent() { std::fs::create_dir_all(parent)?; }
    let tmp = dest.with_extension(format!("{}.tmp", dest.extension().and_then(|v| v.to_str()).unwrap_or("zip")));
    let file = std::fs::File::create(&tmp)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in zip_entries {
        zip.start_file(name, options.clone())?;
        use std::io::Write;
        zip.write_all(&bytes)?;
    }
    zip.start_file("manifest.json", options)?;
    use std::io::Write;
    zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    zip.finish()?;
    if dest.exists() {
        std::fs::remove_file(&dest).with_context(|| format!("replacing {}", dest.display()))?;
    }
    std::fs::rename(&tmp, &dest).with_context(|| format!("finalizing {}", dest.display()))?;
    Ok(format!("Exported CurseForge modpack {} with {} CurseForge file reference(s). Embedded non-CurseForge mods and local overrides; Packwiz index refreshed with {} file(s).", dest.display(), manifest.files.len(), count))
}

pub fn default_project_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn metafile_target_path_preserves_the_packwiz_directory() {
        assert_eq!(metafile_target_path("mods/example.pw.toml", "example.jar").unwrap(), "mods/example.jar");
        assert_eq!(metafile_target_path("resourcepacks/shader.pw.toml", "shader.zip").unwrap(), "resourcepacks/shader.zip");
        assert_eq!(metafile_target_path("example.pw.toml", "example.jar").unwrap(), "example.jar");
        assert!(metafile_target_path("mods/example.pw.toml", "../outside.jar").is_err());
    }

    #[test]
    fn mrpack_environment_respects_side_and_optional_metadata() {
        let client: toml::Value = toml::from_str("side = \"client\"").unwrap();
        let server: toml::Value = toml::from_str("side = \"server\"").unwrap();
        let optional: toml::Value = toml::from_str("side = \"both\"\n[option]\noptional = true").unwrap();
        let unsupported: toml::Value = toml::from_str("side = \"unsupported\"").unwrap();
        assert_eq!(mrpack_env(&client).client, "required");
        assert_eq!(mrpack_env(&client).server, "unsupported");
        assert_eq!(mrpack_env(&server).client, "unsupported");
        assert_eq!(mrpack_env(&server).server, "required");
        assert_eq!(mrpack_env(&optional).client, "optional");
        assert_eq!(mrpack_env(&optional).server, "optional");
        assert_eq!(mrpack_env(&unsupported).client, "unsupported");
        assert_eq!(mrpack_env(&unsupported).server, "unsupported");
    }

    #[test]
    fn packwiz_hashes_support_all_standard_algorithms() {
        assert_eq!(packwiz_hash("sha256", b"hello").unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
        assert_eq!(packwiz_hash("sha512", b"hello").unwrap(),
            "9b71d224bd62f3785d96d46ad3ea3d73319bfbc2890caadae2dff72519673ca72323c3d99ba5c11d7c7acc6e14b8c5da0c4663475c2e5c3adef46f73bcdec043");
        assert_eq!(packwiz_hash("sha1", b"hello").unwrap(),
            "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d");
        assert_eq!(packwiz_hash("md5", b"hello").unwrap(),
            "5d41402abc4b2a76b9719d911017c592");
        assert_eq!(packwiz_hash("murmur2", b"hello").unwrap(), "2788266382");
        assert_eq!(packwiz_hash("murmur2", b"he llo\n").unwrap(), "2788266382");
        assert!(packwiz_hash("unknown", b"hello").is_err());
    }

    #[test]
    fn refresh_and_validate_preserve_non_sha256_packwiz_hash_formats() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-sha1-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "SHA1 Index Test", "1.21.1", None, None).unwrap();
        let mut pack = load_project(&root).unwrap();
        pack.index.hash_format = "sha1".into();
        std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack).unwrap()).unwrap();
        std::fs::write(root.join("index.toml"), toml::to_string_pretty(&Index {
            hash_format: "sha1".into(), files: Vec::new(),
        }).unwrap()).unwrap();
        pack.index.hash = packwiz_hash("sha1", &std::fs::read(root.join("index.toml")).unwrap()).unwrap();
        std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack).unwrap()).unwrap();
        std::fs::write(root.join("config.txt"), b"configuration").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        let refreshed = load_project(&root).unwrap();
        assert_eq!(refreshed.index.hash_format, "sha1");
        assert_eq!(validate(&root).unwrap(), 1);
        let index = read_index(&root, &refreshed).unwrap();
        assert_eq!(index.hash_format, "sha1");
        assert_eq!(index.files[0].hash_format, None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn curseforge_manifest_serializes_standard_fields_and_loader() {
        let pack = Pack {
            name: "Manifest Test".into(),
            pack_format: "packwiz:1.1.0".into(),
            index: IndexRef { file: "index.toml".into(), hash_format: "sha256".into(), hash: String::new() },
            versions: Versions {
                minecraft: "1.21.1".into(), fabric: Some("0.16.0".into()),
                quilt: None, forge: None, neoforge: None, liteloader: None,
            },
            author: Some("Test Author".into()),
            description: None,
            version: Some("2.0.0".into()),
        };
        let manifest = CurseForgeManifest {
            manifest_type: "minecraftModpack".into(),
            manifest_version: 1,
            name: pack.name.clone(),
            version: pack.version.clone().unwrap(),
            author: pack.author.clone().unwrap(),
            minecraft: CurseForgeMinecraft {
                version: pack.versions.minecraft.clone(),
                mod_loaders: curseforge_manifest_loader(&pack).unwrap(),
            },
            files: vec![CurseForgeManifestFile { project_id: 123, file_id: 456, required: true }],
            overrides: "overrides".into(),
        };
        let json = serde_json::to_value(manifest).unwrap();
        assert_eq!(json["manifestType"], "minecraftModpack");
        assert_eq!(json["manifestVersion"], 1);
        assert_eq!(json["minecraft"]["version"], "1.21.1");
        assert_eq!(json["minecraft"]["modLoaders"][0]["id"], "fabric-0.16.0");
        assert_eq!(json["minecraft"]["modLoaders"][0]["primary"], true);
        assert_eq!(json["files"][0]["projectID"], 123);
        assert_eq!(json["files"][0]["fileID"], 456);
        assert_eq!(json["files"][0]["required"], true);
        assert_eq!(json["overrides"], "overrides");
    }

    #[test]
    fn refresh_excludes_packwiz_ignored_files_and_keeps_negated_files() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-ignore-refresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Ignore Test", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("config/options.json"), b"ignored").unwrap();
        std::fs::write(root.join("config/keep.json"), b"kept").unwrap();
        std::fs::write(root.join("mods/example.jar"), b"mod").unwrap();
        std::fs::write(root.join(".packwizignore"), "config/*.json\n!config/keep.json\n").unwrap();
        assert_eq!(refresh(&root).unwrap(), 2);
        let index = std::fs::read_to_string(root.join("index.toml")).unwrap();
        assert!(!index.contains("config/options.json"));
        assert!(index.contains("config/keep.json"));
        assert!(index.contains("mods/example.jar"));
        assert_eq!(validate(&root).unwrap(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn packwiz_ignore_matches_globs_and_negations() {
        let ignore = PackwizIgnore {
            rules: vec![
                (false, "config/*.json".into()),
                (true, "config/keep.json".into()),
                (false, "**/*.tmp".into()),
                (false, "cache".into()),
            ],
        };
        assert!(ignore.is_ignored("config/options.json"));
        assert!(!ignore.is_ignored("config/keep.json"));
        assert!(ignore.is_ignored("mods/nested/download.tmp"));
        assert!(ignore.is_ignored("download.tmp"));
        assert!(ignore.is_ignored("cache/data.bin"));
        assert!(!ignore.is_ignored("mods/example.jar"));
    }

    #[test]
    fn packwiz_ignore_can_reinclude_a_file_inside_an_ignored_directory() {
        let ignore = PackwizIgnore {
            rules: vec![
                (false, "cache".into()),
                (true, "cache/keep.txt".into()),
            ],
        };
        assert!(ignore.is_ignored("cache/discard.txt"));
        assert!(!ignore.is_ignored("cache/keep.txt"));
    }

    #[test]
    fn refresh_reincludes_a_file_inside_an_ignored_directory() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-ignore-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Ignore Directory Test", "1.21.1", None, None).unwrap();
        std::fs::create_dir_all(root.join("cache")).unwrap();
        std::fs::write(root.join("cache/discard.txt"), b"discard").unwrap();
        std::fs::write(root.join("cache/keep.txt"), b"keep").unwrap();
        std::fs::write(root.join(".packwizignore"), "cache/\n!cache/keep.txt\n").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        let index = std::fs::read_to_string(root.join("index.toml")).unwrap();
        assert!(!index.contains("cache/discard.txt"));
        assert!(index.contains("cache/keep.txt"));
        assert_eq!(validate(&root).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn curseforge_api_response_reads_pagination_metadata() {
        let response: CfApiResponse<Vec<CfSearchFile>> = serde_json::from_str(r#"{
            "data": [],
            "pagination": {"index": 50, "pageSize": 50, "resultCount": 0, "totalCount": 125}
        }"#).unwrap();
        assert_eq!(response.pagination.and_then(|page| page.total_count), Some(125));
    }

    #[test]
    fn version_selection_creates_missing_download_metadata() {
        let mut value: toml::Value = toml::from_str("name = \"Example Mod\"").unwrap();
        set_download_metadata(
            &mut value,
            "https://edge.forgecdn.net/example.jar".into(),
            "sha1".into(),
            "example-hash".into(),
        ).unwrap();
        assert_eq!(value["download"]["url"].as_str(), Some("https://edge.forgecdn.net/example.jar"));
        assert_eq!(value["download"]["hash-format"].as_str(), Some("sha1"));
        assert_eq!(value["download"]["hash"].as_str(), Some("example-hash"));
    }

    #[test]
    fn modrinth_version_reads_required_project_and_pinned_dependencies() {
        let version: ModrinthVersion = serde_json::from_str(r#"{
            "id":"version123",
            "project_id":"project123",
            "version_number":"1.2.3",
            "version_type":"release",
            "game_versions":["1.21.1"],
            "loaders":["fabric"],
            "files":[{"url":"https://cdn.modrinth.com/example.jar","filename":"example.jar","primary":true,"hashes":{"sha1":"abc"}}],
            "dependencies":[
                {"project_id":"required-project","version_id":null,"dependency_type":"required"},
                {"project_id":"pinned-project","version_id":"pinned-version","dependency_type":"required"},
                {"project_id":"optional-project","version_id":null,"dependency_type":"optional"}
            ]
        }"#).unwrap();
        assert_eq!(version.project_id.as_deref(), Some("project123"));
        assert_eq!(version.dependencies.len(), 3);
        assert_eq!(version.dependencies[0].dependency_type, "required");
        assert_eq!(version.dependencies[1].version_id.as_deref(), Some("pinned-version"));
        assert_eq!(version.dependencies[2].dependency_type, "optional");
    }

    #[test]
    fn refresh_supports_a_custom_packwiz_index_path() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-custom-index-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Custom Index Test", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        let mut pack = load_project(&root).unwrap();
        let index_path = root.join("metadata/pack-index.toml");
        std::fs::create_dir_all(index_path.parent().unwrap()).unwrap();
        std::fs::rename(root.join(&pack.index.file), &index_path).unwrap();
        pack.index.file = "metadata/pack-index.toml".into();
        std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack).unwrap()).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/example.jar"), b"example mod").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        assert_eq!(validate(&root).unwrap(), 1);
        assert!(index_path.is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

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
    fn mod_version_pin_can_be_toggled_without_changing_updater_version() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-pin-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Pin Test", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/example.pw.toml"),
            "name = \"Example Mod\"\nfilename = \"example.jar\"\nside = \"both\"\n[download]\nurl = \"https://cdn.modrinth.com/example.jar\"\nhash-format = \"sha1\"\nhash = \"abc\"\n[update.modrinth]\nmod-id = \"project123\"\nversion = \"version123\"\n").unwrap();
        refresh(&root).unwrap();
        assert!(!list_studio_mods(&root).unwrap()[0].pinned);
        set_mod_pinned(&root, "mods/example.pw.toml", true).unwrap();
        let pinned = list_studio_mods(&root).unwrap();
        assert!(pinned[0].pinned);
        assert_eq!(pinned[0].version_id, "version123");
        set_mod_pinned(&root, "mods/example.pw.toml", false).unwrap();
        assert!(!list_studio_mods(&root).unwrap()[0].pinned);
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

    #[test]
    fn mrpack_export_embeds_local_files_and_writes_standard_manifest() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        runtime.block_on(async {
        let root = std::env::temp_dir().join(format!("w1-mrpack-export-test-{}", std::process::id()));
        let dest = std::env::temp_dir().join(format!("w1-mrpack-export-test-{}.mrpack", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&dest);
        init(&root, "Export Test", "1.21.1", Some(("fabric", "0.16.0")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("mods/local.jar"), b"local mod bytes").unwrap();
        std::fs::write(root.join("config/options.txt"), b"configuration").unwrap();
        refresh(&root).unwrap();

        export_mrpack(&root, &dest).await.unwrap();

        let file = std::fs::File::open(&dest).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut manifest_text = String::new();
        archive.by_name("modrinth.index.json").unwrap()
            .read_to_string(&mut manifest_text).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
        assert_eq!(manifest["formatVersion"], 1);
        assert_eq!(manifest["game"], "minecraft");
        assert_eq!(manifest["name"], "Export Test");
        assert_eq!(manifest["dependencies"]["minecraft"], "1.21.1");
        assert_eq!(manifest["dependencies"]["fabric-loader"], "0.16.0");
        assert_eq!(manifest["files"].as_array().unwrap().len(), 0);
        let mut mod_bytes = Vec::new();
        archive.by_name("overrides/mods/local.jar").unwrap()
            .read_to_end(&mut mod_bytes).unwrap();
        assert_eq!(mod_bytes, b"local mod bytes");
        let mut config_bytes = Vec::new();
        archive.by_name("overrides/config/options.txt").unwrap()
            .read_to_end(&mut config_bytes).unwrap();
        assert_eq!(config_bytes, b"configuration");

        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_dir_all(&root);
        });
    }

    #[test]
    fn curseforge_export_embeds_local_files_and_writes_standard_manifest() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        runtime.block_on(async {
        let root = std::env::temp_dir().join(format!("w1-cf-export-test-{}", std::process::id()));
        let dest = std::env::temp_dir().join(format!("w1-cf-export-test-{}.zip", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&dest);
        init(&root, "CurseForge Export Test", "1.20.1", Some(("forge", "47.2.0")), Some("Author")).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/local.jar"), b"local mod bytes").unwrap();
        refresh(&root).unwrap();

        export_curseforge(&root, &dest).await.unwrap();

        let file = std::fs::File::open(&dest).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut manifest_text = String::new();
        archive.by_name("manifest.json").unwrap()
            .read_to_string(&mut manifest_text).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
        assert_eq!(manifest["manifestType"], "minecraftModpack");
        assert_eq!(manifest["manifestVersion"], 1);
        assert_eq!(manifest["name"], "CurseForge Export Test");
        assert_eq!(manifest["author"], "Author");
        assert_eq!(manifest["minecraft"]["version"], "1.20.1");
        assert_eq!(manifest["minecraft"]["modLoaders"][0]["id"], "forge-47.2.0");
        assert_eq!(manifest["files"].as_array().unwrap().len(), 0);
        assert_eq!(manifest["overrides"], "overrides");
        let mut mod_bytes = Vec::new();
        archive.by_name("overrides/mods/local.jar").unwrap()
            .read_to_end(&mut mod_bytes).unwrap();
        assert_eq!(mod_bytes, b"local mod bytes");

        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_dir_all(&root);
        });
    }


    #[test]
    fn curseforge_update_ids_require_positive_integer_ids() {
        let valid: toml::Value = toml::from_str(
            "[update.curseforge]\nproject-id = 1234\nfile-id = 5678\n"
        ).unwrap();
        assert_eq!(cf_update_ids(&valid), Some((1234, 5678)));

        let missing_file: toml::Value = toml::from_str(
            "[update.curseforge]\nproject-id = 1234\n"
        ).unwrap();
        assert_eq!(cf_update_ids(&missing_file), None);

        let string_ids: toml::Value = toml::from_str(
            "[update.curseforge]\nproject-id = \"1234\"\nfile-id = \"5678\"\n"
        ).unwrap();
        assert_eq!(cf_update_ids(&string_ids), None);

        let negative_id: toml::Value = toml::from_str(
            "[update.curseforge]\nproject-id = -1\nfile-id = 5678\n"
        ).unwrap();
        assert_eq!(cf_update_ids(&negative_id), None);
    }

    #[test]
    fn packwiz_source_filenames_reject_path_traversal() {
        assert_eq!(safe_filename("example-mod.jar").unwrap(), "example-mod.jar");
        assert!(safe_filename("").is_err());
        assert!(safe_filename(".").is_err());
        assert!(safe_filename("..").is_err());
        assert!(safe_filename("../outside.jar").is_err());
        assert!(safe_filename("mods\\\\outside.jar").is_err());
        assert!(safe_filename(&format!("bad{}name.jar", char::from(0))).is_err());
    }

    #[test]
    fn export_destination_must_be_outside_project_directory() {
        let root = std::env::temp_dir().join(format!(
            "w1-packwiz-export-destination-test-{}", std::process::id()
        ));
        assert!(export_destination(&root, &root.join("build/pack.mrpack")).is_err());
        assert!(export_destination(&root, &root.join("pack.mrpack")).is_err());

        let outside = root.with_extension("mrpack");
        assert_eq!(export_destination(&root, &outside).unwrap(), outside);
    }


    #[test]
    fn mrpack_environment_handles_optional_and_default_metadata() {
        let client_optional: toml::Value = toml::from_str(
            "side = \"client\"\n[option]\noptional = true\n"
        ).unwrap();
        let env = mrpack_env(&client_optional);
        assert_eq!(env.client, "optional");
        assert_eq!(env.server, "unsupported");

        let server_required: toml::Value = toml::from_str("side = \"server\"\n").unwrap();
        let env = mrpack_env(&server_required);
        assert_eq!(env.client, "unsupported");
        assert_eq!(env.server, "required");

        let unsupported: toml::Value = toml::from_str("side = \"unsupported\"\n").unwrap();
        let env = mrpack_env(&unsupported);
        assert_eq!(env.client, "unsupported");
        assert_eq!(env.server, "unsupported");

        let default_both: toml::Value = toml::from_str("").unwrap();
        let env = mrpack_env(&default_both);
        assert_eq!(env.client, "required");
        assert_eq!(env.server, "required");
    }

    #[test]
    fn mrpack_hashes_include_sha1_and_sha512() {
        let hashes = mrpack_hashes(b"regression test bytes");
        assert_eq!(hashes.len(), 2);
        assert_eq!(hashes.get("sha1").map(String::len), Some(40));
        assert_eq!(hashes.get("sha512").map(String::len), Some(128));
        assert!(hashes.values().all(|value| value.bytes().all(|byte| byte.is_ascii_hexdigit())));
    }

}
