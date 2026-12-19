//! Per-pack mod management: list the mods, enable/disable them, and search Modrinth to add more
//! (required dependencies are resolved automatically).

use crate::events;
use crate::instance::Instance;
use crate::modrinth::{self, Version};
use crate::util::{self, Download};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

const API: &str = "https://api.modrinth.com/v2";
/// Mod metadata files inside a jar are tiny; never read more than this.
const MAX_META_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ModProject {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ModEntry {
    /// File name on disk: `sodium.jar` when enabled, `sodium.jar.disabled` when disabled.
    pub file: String,
    pub enabled: bool,
    /// Name and version read from the jar itself.
    pub name: String,
    pub version: String,
    pub sha1: String,
    /// Filled in from Modrinth when the file is recognised.
    pub project: Option<ModProject>,
    /// Some(true): shipped by the modpack. Some(false): added by you. None: unknown (older instance).
    pub from_pack: Option<bool>,
}

impl ModEntry {
    pub fn display_name(&self) -> &str {
        match &self.project {
            Some(p) => &p.title,
            None => &self.name,
        }
    }
}

pub fn mods_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("mods")
}

// ---------------------------------------------------------------------------------------------
// Local listing
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct Meta {
    name: Option<String>,
    version: Option<String>,
}

fn read_entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let e = zip.by_name(name).ok()?;
    let mut s = String::new();
    e.take(MAX_META_BYTES).read_to_string(&mut s).ok()?;
    Some(s)
}

/// First `key = "value"` inside the first `[[mods]]` table of a mods.toml (no TOML library needed).
fn toml_field(toml: &str, key: &str) -> Option<String> {
    let mut in_mods = false;
    for line in toml.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_mods = l == "[[mods]]";
            continue;
        }
        if in_mods
            && let Some(rest) = l.strip_prefix(key)
            && let Some(rest) = rest.trim_start().strip_prefix('=')
        {
            let v = rest.trim().trim_matches(['"', '\'']).to_string();
            return Some(v);
        }
    }
    None
}

fn read_meta(path: &Path) -> Meta {
    let Ok(file) = std::fs::File::open(path) else {
        return Meta::default();
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return Meta::default();
    };
    let mut meta = Meta::default();
    if let Some(s) = read_entry(&mut zip, "fabric.mod.json")
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s)
    {
        meta.name = v["name"].as_str().map(str::to_owned);
        meta.version = v["version"].as_str().map(str::to_owned);
    } else if let Some(s) = read_entry(&mut zip, "quilt.mod.json")
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s)
    {
        meta.name = v["quilt_loader"]["metadata"]["name"]
            .as_str()
            .map(str::to_owned);
        meta.version = v["quilt_loader"]["version"].as_str().map(str::to_owned);
    } else {
        for f in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
            if let Some(s) = read_entry(&mut zip, f) {
                meta.name = toml_field(&s, "displayName");
                meta.version = toml_field(&s, "version");
                break;
            }
        }
        // Forge mods usually write `${file.jarVersion}`, which the build tool fills in from the manifest.
        if meta.version.as_deref().is_none_or(|v| v.starts_with("${"))
            && let Some(mf) = read_entry(&mut zip, "META-INF/MANIFEST.MF")
        {
            meta.version = mf
                .lines()
                .find_map(|l| l.strip_prefix("Implementation-Version:"))
                .map(|v| v.trim().to_string());
        }
    }
    if meta.version.as_deref().is_some_and(|v| v.starts_with("${")) {
        meta.version = None;
    }
    meta.name = meta.name.filter(|n| !n.trim().is_empty());
    meta
}

/// Build the list entry for one file in the mods folder (`None` if it isn't a mod jar).
fn entry_for(file: &str, path: &Path, pack_files: &[String]) -> Option<ModEntry> {
    let (base, enabled) = if let Some(b) = file.strip_suffix(".jar.disabled") {
        (format!("{b}.jar"), false)
    } else if file.ends_with(".jar") {
        (file.to_string(), true)
    } else {
        return None;
    };
    let meta = read_meta(path);
    let from_pack = if pack_files.is_empty() {
        None
    } else {
        let wanted = format!("mods/{base}");
        Some(pack_files.contains(&wanted))
    };
    Some(ModEntry {
        enabled,
        name: meta
            .name
            .unwrap_or_else(|| base.trim_end_matches(".jar").to_string()),
        version: meta.version.unwrap_or_default(),
        sha1: util::sha1_file(path).unwrap_or_default(),
        project: None,
        from_pack,
        file: file.to_string(),
    })
}

/// Every `.jar` / `.jar.disabled` in the pack's mods folder, sorted by name. Reading and hashing the jars
/// is spread over several threads, which is what makes a 150-mod pack list quickly.
/// Detect obvious local conflicts without making network requests. Only enabled mods are
/// considered; identical hashes and duplicate mod names are reported as review candidates.
pub fn detect_conflicts(entries: &[ModEntry]) -> Vec<String> {
    let mut names: HashMap<String, Vec<&ModEntry>> = HashMap::new();
    let mut hashes: HashMap<&str, Vec<&ModEntry>> = HashMap::new();
    for entry in entries.iter().filter(|entry| entry.enabled) {
        let name = entry.display_name().trim().to_lowercase();
        if !name.is_empty() {
            names.entry(name).or_default().push(entry);
        }
        if !entry.sha1.is_empty() {
            hashes.entry(&entry.sha1).or_default().push(entry);
        }
    }
    let mut conflicts = Vec::new();
    for group in names.values().filter(|group| group.len() > 1) {
        let files = group.iter().map(|entry| entry.file.as_str()).collect::<Vec<_>>().join(", ");
        conflicts.push(format!("Duplicate mod name '{}': {files}", group[0].display_name()));
    }
    for group in hashes.values().filter(|group| group.len() > 1) {
        let files = group.iter().map(|entry| entry.file.as_str()).collect::<Vec<_>>().join(", ");
        conflicts.push(format!("Identical mod files detected: {files}"));
    }
    conflicts.sort();
    conflicts.dedup();
    conflicts
}

pub fn list_local(game_dir: &Path, pack_files: &[String]) -> Vec<ModEntry> {
    let Ok(rd) = std::fs::read_dir(mods_dir(game_dir)) else {
        return vec![];
    };
    let files: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.file_name().to_str()?.to_owned(), e.path())))
        .collect();
    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .min(8);
    let chunk = files.len().div_ceil(workers).max(1);
    let mut out: Vec<ModEntry> = std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|(file, path)| entry_for(file, path, pack_files))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    out.sort_by_key(|m| m.display_name().to_lowercase());
    out
}

fn check_name(n: &str) -> Result<()> {
    if n.is_empty() || n.contains(['/', '\\']) || n == "." || n == ".." {
        bail!("invalid file name '{n}'");
    }
    Ok(())
}

/// Enable or disable one mod by renaming it (`x.jar` <-> `x.jar.disabled`). Returns the new file name.
pub fn set_enabled(game_dir: &Path, file: &str, enable: bool) -> Result<String> {
    check_name(file)?;
    let new = if enable {
        file.strip_suffix(".disabled").map(str::to_owned)
    } else if file.ends_with(".jar") {
        Some(format!("{file}.disabled"))
    } else {
        None
    }
    .with_context(|| format!("'{file}' is already in that state"))?;
    let dir = mods_dir(game_dir);
    if dir.join(&new).exists() {
        bail!("'{new}' already exists");
    }
    std::fs::rename(dir.join(file), dir.join(&new))?;
    Ok(new)
}

pub fn remove(game_dir: &Path, file: &str) -> Result<()> {
    check_name(file)?;
    std::fs::remove_file(mods_dir(game_dir).join(file))?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Recognising files on Modrinth (names, icons, which project a file belongs to)
// ---------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct FileVersion {
    project_id: String,
}

#[derive(Deserialize)]
struct ProjectInfo {
    id: String,
    slug: String,
    title: String,
    #[serde(default)]
    icon_url: Option<String>,
}

/// file sha1 -> Modrinth project. Files Modrinth does not know are simply absent. Network errors are
/// not fatal: the list then shows the names read from the jars.
pub async fn enrich(hashes: &[String]) -> HashMap<String, ModProject> {
    let mut by_hash: HashMap<String, String> = HashMap::new();
    for chunk in hashes.chunks(200) {
        let body = serde_json::json!({ "hashes": chunk, "algorithm": "sha1" });
        let Ok(resp) = util::http()
            .post(format!("{API}/version_files"))
            .json(&body)
            .send()
            .await
        else {
            continue;
        };
        let Ok(resp) = resp.error_for_status() else {
            continue;
        };
        if let Ok(map) = resp.json::<HashMap<String, FileVersion>>().await {
            by_hash.extend(map.into_iter().map(|(h, v)| (h, v.project_id)));
        }
    }
    let ids: Vec<String> = by_hash
        .values()
        .cloned()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut projects: HashMap<String, ProjectInfo> = HashMap::new();
    for chunk in ids.chunks(100) {
        let Ok(ids_json) = serde_json::to_string(chunk) else {
            continue;
        };
        let Ok(resp) = util::http()
            .get(format!("{API}/projects"))
            .query(&[("ids", ids_json)])
            .send()
            .await
        else {
            continue;
        };
        let Ok(resp) = resp.error_for_status() else {
            continue;
        };
        if let Ok(list) = resp.json::<Vec<ProjectInfo>>().await {
            projects.extend(list.into_iter().map(|p| (p.id.clone(), p)));
        }
    }
    by_hash
        .into_iter()
        .filter_map(|(h, pid)| {
            let p = projects.get(&pid)?;
            Some((
                h,
                ModProject {
                    project_id: p.id.clone(),
                    slug: p.slug.clone(),
                    title: p.title.clone(),
                    icon_url: p.icon_url.clone(),
                },
            ))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Searching and adding mods
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
pub struct ModHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Deserialize)]
struct SearchResp {
    hits: Vec<ModHit>,
}

/// Quilt can run Fabric mods.
fn loader_set(loader: &str) -> Vec<String> {
    match loader {
        "quilt" => vec!["quilt".into(), "fabric".into()],
        l => vec![l.to_string()],
    }
}

/// Search Modrinth for client-side mods that work with this pack's Minecraft version and loader.
pub async fn search_mods(query: &str, mc: &str, loader: &str) -> Result<Vec<ModHit>> {
    let cats: Vec<String> = loader_set(loader)
        .iter()
        .map(|l| format!("categories:{l}"))
        .collect();
    let facets = serde_json::json!([
        ["project_type:mod"],
        [format!("versions:{mc}")],
        cats,
        ["client_side:required", "client_side:optional"]
    ]);
    let index = if query.trim().is_empty() {
        "downloads"
    } else {
        "relevance"
    };
    let resp: SearchResp = util::http()
        .get(format!("{API}/search"))
        .query(&[
            ("query", query.trim().to_string()),
            ("facets", facets.to_string()),
            ("limit", "25".to_string()),
            ("index", index.to_string()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(resp.hits)
}

/// The newest version of a mod for this Minecraft version and loader(s): a stable release if there is one,
/// otherwise the newest beta or alpha.
async fn newest_version(project: &str, loaders: &[String], mc: &str) -> Result<Option<Version>> {
    let loaders: Vec<&str> = loaders.iter().map(String::as_str).collect();
    let versions = modrinth::project_versions(project, &loaders, Some(mc)).await?;
    Ok(versions
        .iter()
        .find(|v| v.version_type == "release")
        .or(versions.first())
        .cloned())
}

async fn version_by_id(id: &str) -> Result<Version> {
    util::get_json::<Version>(&format!("{API}/version/{id}")).await
}

async fn project_title(project: &str) -> String {
    util::get_json::<ProjectInfo>(&format!("{API}/project/{project}"))
        .await
        .map_or_else(|_| project.to_string(), |p| p.title)
}

enum Want {
    Project(String),
    Version(String),
}

/// Install a mod and everything it requires. `installed` holds the Modrinth project ids already in the pack
/// (enabled or disabled). Returns a one-line summary.
pub async fn add_mod(
    inst: &Instance,
    project: &str,
    installed: &HashSet<String>,
) -> Result<String> {
    if inst.loader == "vanilla" {
        bail!("this pack has no mod loader, so it can't have mods");
    }
    let loaders = loader_set(&inst.loader);
    let mc = inst.mc_version.as_str();

    let mut plan: Vec<(String, Version)> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    let mut warnings: Vec<String> = vec![];
    let mut queue = vec![Want::Project(project.to_string())];
    let mut first = true;
    while let Some(want) = queue.pop() {
        let v = match want {
            Want::Project(pid) => match newest_version(&pid, &loaders, mc).await? {
                Some(v) => v,
                None => {
                    let title = project_title(&pid).await;
                    bail!(
                        "{title} has no version for Minecraft {mc} ({})",
                        inst.loader
                    );
                }
            },
            Want::Version(vid) => version_by_id(&vid).await?,
        };
        if !seen.insert(v.project_id.clone()) {
            continue;
        }
        if installed.contains(&v.project_id) {
            if first {
                bail!("this mod is already in the pack (it may just be disabled)");
            }
            continue;
        }
        first = false;
        let title = project_title(&v.project_id).await;
        for d in &v.dependencies {
            let target = match (&d.project_id, &d.version_id) {
                (_, Some(vid)) => Want::Version(vid.clone()),
                (Some(pid), None) => Want::Project(pid.clone()),
                _ => continue,
            };
            match d.dependency_type.as_str() {
                "required" => queue.push(target),
                "incompatible" => {
                    if let Some(pid) = &d.project_id
                        && installed.contains(pid)
                    {
                        warnings.push(format!(
                            "{title} is marked incompatible with {}, which is installed",
                            project_title(pid).await
                        ));
                    }
                }
                _ => {}
            }
        }
        plan.push((title, v));
    }

    // Check the reverse direction too: an already-installed mod may declare the
    // newly selected project incompatible even when the new mod does not.
    let new_projects: HashSet<String> = plan.iter().map(|(_, v)| v.project_id.clone()).collect();
    for installed_project in installed {
        if new_projects.contains(installed_project) { continue; }
        if let Some(existing_version) = newest_version(installed_project, &loaders, mc).await? {
            for dependency in &existing_version.dependencies {
                if dependency.dependency_type == "incompatible"
                    && dependency.project_id.as_ref().is_some_and(|id| new_projects.contains(id))
                {
                    let existing_title = project_title(installed_project).await;
                    let conflicting_title = if let Some(id) = &dependency.project_id {
                        project_title(id).await
                    } else {
                        "the selected mod".to_string()
                    };
                    warnings.push(format!(
                        "{existing_title} declares {conflicting_title} incompatible with it"
                    ));
                }
            }
        }
    }

    let dir = mods_dir(&inst.game_dir());
    std::fs::create_dir_all(&dir)?;
    let mut downloads = vec![];
    for (title, v) in &plan {
        let f = v
            .primary_file()
            .with_context(|| format!("{title} has no downloadable file"))?;
        if Path::new(&f.filename).file_name().and_then(|n| n.to_str()) != Some(f.filename.as_str())
            || !f.filename.ends_with(".jar")
        {
            bail!("{title} has an unexpected file name '{}'", f.filename);
        }
        if !modrinth::icon_host_ok(&f.url) {
            bail!("refusing to download {title} from {}", f.url);
        }
        let dest = dir.join(&f.filename);
        let disabled = dir.join(format!("{}.disabled", f.filename));
        if dest.exists() {
            bail!(
                "a file named '{}' already exists in the mods folder",
                f.filename
            );
        }
        if disabled.exists() {
            std::fs::remove_file(&disabled)?;
        }
        let d = Download::new(f.url.clone(), dest)
            .with_hashes(f.hashes.sha1.clone(), f.hashes.sha512.clone());
        downloads.push(d);
    }
    util::download_all(downloads, "mods").await?;

    let (main, deps) = plan.split_first().map_or_default(|(m, d)| {
        (
            m.0.clone(),
            d.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>(),
        )
    });
    // plan[0] is the requested mod only when it came off the queue first, which it always does.
    for w in &warnings {
        events::say(format!("Warning: {w}"));
    }
    let version = plan
        .first()
        .map_or_default(|(_, v)| v.version_number.clone());
    Ok(if deps.is_empty() {
        format!("Added {main} {version}")
    } else {
        format!(
            "Added {main} {version} and {} required mod{}: {}",
            deps.len(),
            if deps.len() == 1 { "" } else { "s" },
            deps.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_duplicate_enabled_mods_and_identical_files() {
        let entry = |file: &str, name: &str, sha1: &str, enabled: bool| ModEntry {
            file: file.into(), enabled, name: name.into(), version: "1".into(),
            sha1: sha1.into(), project: None, from_pack: None,
        };
        let entries = vec![
            entry("one.jar", "Example Mod", "same-hash", true),
            entry("two.jar", "example mod", "same-hash", true),
            entry("three.jar.disabled", "Example Mod", "different-hash", false),
        ];
        let conflicts = detect_conflicts(&entries);
        assert_eq!(conflicts.len(), 2);
        assert!(conflicts.iter().any(|c| c.contains("Duplicate mod name")));
        assert!(conflicts.iter().any(|c| c.contains("Identical mod files")));
    }

    #[test]
    fn reads_forge_toml() {
        let t = "modLoader=\"javafml\"\n[[mods]]\nmodId=\"jade\"\nversion=\"${file.jarVersion}\"\ndisplayName=\"Jade\"\n[[dependencies.jade]]\nmodId=\"x\"\nversion=\"9\"\n";
        assert_eq!(toml_field(t, "displayName").as_deref(), Some("Jade"));
        assert_eq!(
            toml_field(t, "version").as_deref(),
            Some("${file.jarVersion}")
        );
        assert_eq!(toml_field(t, "modId").as_deref(), Some("jade"));
    }

    #[test]
    fn toggling_renames_and_validates() {
        let dir = std::env::temp_dir().join(format!("w1-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        std::fs::write(dir.join("mods/a.jar"), b"x").unwrap();
        assert_eq!(set_enabled(&dir, "a.jar", false).unwrap(), "a.jar.disabled");
        assert!(dir.join("mods/a.jar.disabled").exists() && !dir.join("mods/a.jar").exists());
        assert_eq!(set_enabled(&dir, "a.jar.disabled", true).unwrap(), "a.jar");
        assert!(set_enabled(&dir, "a.jar", true).is_err(), "already enabled");
        assert!(
            set_enabled(&dir, "../evil.jar", false).is_err(),
            "path traversal rejected"
        );
        assert!(remove(&dir, "a/b.jar").is_err());
        let listed = list_local(&dir, &["mods/a.jar".to_string()]);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].from_pack, Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
