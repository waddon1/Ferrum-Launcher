//! Modrinth API client and .mrpack (modpack) installer.

use crate::events;
use crate::instance::Instance;
use crate::util;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static SEARCH_CACHE: OnceLock<Mutex<Option<(Instant, String, u32, Vec<Hit>)>>> = OnceLock::new();
static FEATURED_CACHE: OnceLock<Mutex<Option<(Instant, Vec<Featured>)>>> = OnceLock::new();
static CONTENT_SEARCH_CACHE: OnceLock<Mutex<Option<(Instant, String, String, String, Vec<ContentHit>)>>> = OnceLock::new();

mod pack;
pub use pack::{install, update};

const API: &str = "https://api.modrinth.com/v2";

/// Hosts the .mrpack spec allows pack files to be downloaded from.
const ALLOWED_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

#[derive(Deserialize)]
struct SearchResult {
    hits: Vec<Hit>,
}
#[derive(Deserialize, Clone, Debug)]
pub struct Hit {
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Deserialize)]
struct Project {
    id: String,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    slug: String,
    project_type: String,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    downloads: u64,
}

/// One version of a Modrinth project (a modpack or a mod).
#[derive(Deserialize, Clone)]
pub struct Version {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default = "release")]
    pub version_type: String,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    pub files: Vec<VFile>,
}

fn release() -> String {
    "release".into()
}

impl Version {
    /// The file Modrinth marks as primary, or the first one.
    pub fn primary_file(&self) -> Option<&VFile> {
        self.files.iter().find(|f| f.primary).or(self.files.first())
    }
}

#[derive(Deserialize, Clone)]
pub struct Dependency {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    /// "required", "optional", "incompatible" or "embedded".
    pub dependency_type: String,
}

#[derive(Deserialize, Clone)]
pub struct VFile {
    pub url: String,
    #[serde(default)]
    pub filename: String,
    pub primary: bool,
    pub hashes: Hashes,
}

#[derive(Deserialize, Default, Clone)]
pub struct Hashes {
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}


#[derive(Deserialize, Clone, Debug)]
pub struct ContentHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Deserialize)]
struct ContentSearchResult {
    hits: Vec<ContentHit>,
}

/// Search Modrinth resource packs or shaders for the selected Minecraft version.
pub async fn search_content(query: &str, mc: &str, kind: &str) -> Result<Vec<ContentHit>> {
    if kind != "resourcepack" && kind != "shader" {
        bail!("unsupported content type: {kind}");
    }
    let query = query.trim();
    {
        let cache = CONTENT_SEARCH_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock()
            && let Some((saved_at, saved_query, saved_mc, saved_kind, hits)) = guard.as_ref()
            && saved_at.elapsed() < Duration::from_secs(90)
            && saved_query == query
            && saved_mc == mc
            && saved_kind == kind
        {
            return Ok(hits.clone());
        }
    }

    let facets = serde_json::json!([
        [format!("project_type:{kind}")],
        [format!("versions:{mc}")]
    ]);
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let result: ContentSearchResult = util::http()
        .get(format!("{API}/search"))
        .query(&[
            ("query", query.trim().to_string()),
            ("facets", facets.to_string()),
            ("limit", "25".to_string()),
            ("index", index.to_string()),
        ])
        .send().await?.error_for_status()?.json().await?;
    if let Ok(mut guard) = CONTENT_SEARCH_CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = Some((
            Instant::now(),
            query.to_string(),
            mc.to_string(),
            kind.to_string(),
            result.hits.clone(),
        ));
    }
    Ok(result.hits)
}

/// Install the newest compatible resource pack or shader archive into one instance.
pub async fn install_content(inst: &Instance, project: &str, kind: &str) -> Result<String> {
    if kind != "resourcepack" && kind != "shader" {
        bail!("unsupported content type: {kind}");
    }
    let versions = project_versions(project, &[], Some(&inst.mc_version)).await?;
    let version = versions.iter().find(|v| v.version_type == "release")
        .or(versions.first()).context("no version is available for this Minecraft version")?;
    let file = version.primary_file().context("project version has no downloadable file")?;
    if std::path::Path::new(&file.filename).file_name().and_then(|n| n.to_str()) != Some(file.filename.as_str())
        || !file.filename.to_ascii_lowercase().ends_with(".zip")
    {
        bail!("unexpected archive filename '{}'", file.filename);
    }
    if !icon_host_ok(&file.url) {
        bail!("refusing to download content from an untrusted host");
    }
    let folder = if kind == "resourcepack" { "resourcepacks" } else { "shaderpacks" };
    let dir = inst.game_dir().join(folder);
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(&file.filename);
    let disabled = dir.join(format!("{}.disabled", file.filename));
    if dest.exists() || disabled.exists() {
        bail!("'{}' is already installed", file.filename);
    }
    util::download_all(
        vec![util::Download::new(file.url.clone(), dest)
            .with_hashes(file.hashes.sha1.clone(), file.hashes.sha512.clone())],
        if kind == "resourcepack" { "resource pack" } else { "shader pack" },
    ).await?;
    Ok(format!("Installed {} '{}'.", if kind == "resourcepack" { "resource pack" } else { "shader pack" }, file.filename))
}

pub async fn search_hits(query: &str, limit: u32) -> Result<Vec<Hit>> {
    {
        let cache = SEARCH_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock()
            && let Some((saved_at, saved_query, saved_limit, hits)) = guard.as_ref()
            && saved_at.elapsed() < Duration::from_secs(120)
            && saved_query == query
            && *saved_limit == limit
        {
            return Ok(hits.clone());
        }
    }

    let resp: SearchResult = util::http()
        .get(format!("{API}/search"))
        .query(&[
            ("query", query),
            ("facets", r#"[["project_type:modpack"]]"#),
            ("limit", &limit.to_string()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    {
        let cache = SEARCH_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((Instant::now(), query.to_string(), limit, resp.hits.clone()));
        }
    }
    Ok(resp.hits)
}

pub async fn search(query: &str, limit: u32) -> Result<()> {
    let hits = search_hits(query, limit).await?;
    if hits.is_empty() {
        println!("No modpacks found.");
    }
    for h in hits {
        println!(
            "{}  ({} downloads)\n  {}\n  waddon1-launcher install {}\n",
            h.title, h.downloads, h.description, h.slug
        );
    }
    Ok(())
}

fn host_allowed(url: &str) -> bool {
    match reqwest::Url::parse(url) {
        Ok(u) => u.scheme() == "https" && u.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h)),
        Err(_) => false,
    }
}

/// Accepts a slug, a project id, or a modrinth.com/modpack/<slug> URL.
fn normalize_slug(s: &str) -> String {
    if s.starts_with("http")
        && let Ok(u) = reqwest::Url::parse(s)
        && let Some(mut seg) = u.path_segments()
        && let Some(slug) = seg.nth(1)
    {
        return slug.to_string();
    }
    s.to_string()
}

struct Fetched {
    bytes: Vec<u8>,
    slug: String,
    version_id: String,
    icon_url: Option<String>,
}

/// A project's versions, newest first, optionally filtered by loader(s) and Minecraft version.
pub async fn project_versions(
    slug: &str,
    loaders: &[&str],
    mc: Option<&str>,
) -> Result<Vec<Version>> {
    let mut q = vec![("include_changelog", "false".to_string())];
    if !loaders.is_empty() {
        q.push(("loaders", serde_json::to_string(loaders)?));
    }
    if let Some(m) = mc {
        q.push(("game_versions", serde_json::to_string(&[m])?));
    }
    Ok(util::http()
        .get(format!("{API}/project/{slug}/version"))
        .query(&q)
        .send()
        .await?
        .error_for_status()
        .with_context(|| format!("could not list versions of '{slug}'"))?
        .json()
        .await?)
}

/// Resolve a Modrinth pack URL, slug or project ID to the latest supported version for Theseus.
pub async fn latest_modpack_install_target(
    source: &str,
) -> Result<(String, String, Option<String>, String)> {
    let slug = normalize_slug(source.trim());
    let project: Project = util::get_json(&format!("{API}/project/{slug}"))
        .await
        .with_context(|| format!("Modrinth modpack '{slug}' was not found"))?;
    if project.project_type != "modpack" {
        bail!("'{}' is a {}, not a modpack", project.title, project.project_type);
    }
    let versions = project_versions(&slug, &[], None).await?;
    let index = versions.iter()
        .position(|version| version.version_type == "release" && usable(version))
        .or_else(|| pick_default(&versions))
        .context("this modpack has no supported version for the current launcher")?;
    let version = versions.get(index).context("selected Modrinth version is missing")?;
    Ok((project.id, project.title, project.icon_url, version.id.clone()))
}

async fn fetch_pack(slug: &str, wanted: Option<&str>) -> Result<Fetched> {
    let slug = normalize_slug(slug);
    let proj: Project = util::get_json(&format!("{API}/project/{slug}"))
        .await
        .with_context(|| {
            format!("'{slug}' was not found on Modrinth (and is not a local .mrpack file)")
        })?;
    if proj.project_type != "modpack" {
        bail!("'{}' is a {}, not a modpack", proj.title, proj.project_type);
    }
    let versions = project_versions(&slug, &[], None).await?;
    let v = match wanted {
        Some(w) => versions
            .into_iter()
            .find(|v| v.id == w || v.version_number == w)
            .with_context(|| format!("version '{w}' not found"))?,
        None => {
            let idx = pick_default(&versions).with_context(|| {
                "this modpack has no version for Minecraft 1.20.1 or newer with a supported loader"
            })?;
            versions.into_iter().nth(idx).unwrap()
        }
    };
    let file = v.primary_file().context("version has no files")?;
    if !host_allowed(&file.url) {
        bail!("refusing to download from {}", file.url);
    }
    events::say(format!(
        "Downloading {} {}...",
        proj.title, v.version_number
    ));
    let bytes = util::get_bytes(&file.url).await?;
    util::verify_hashes(
        &bytes,
        file.hashes.sha1.as_deref(),
        file.hashes.sha512.as_deref(),
        "modpack",
    )?;
    let canonical = if proj.slug.is_empty() {
        slug
    } else {
        proj.slug
    };
    Ok(Fetched {
        bytes,
        slug: canonical,
        version_id: v.id,
        icon_url: proj.icon_url,
    })
}

/// Minecraft 1.20.1 or newer (also accepts the year-based 26.x scheme).
pub fn supported(mc: &str) -> bool {
    let parts: Vec<u32> = mc.split('.').map_while(|x| x.parse().ok()).collect();
    !parts.is_empty() && parts >= vec![1, 20, 1]
}

const LOADERS: &[&str] = &["fabric", "quilt", "forge", "neoforge"];

fn usable(v: &Version) -> bool {
    v.game_versions.iter().any(|g| supported(g))
        && v.loaders.iter().any(|l| LOADERS.contains(&l.as_str()))
}

/// Newest usable version, preferring the long-established 1.x releases over brand-new ones.
fn pick_default(versions: &[Version]) -> Option<usize> {
    let is_classic = |v: &Version| {
        v.game_versions
            .iter()
            .any(|g| g.starts_with("1.") && supported(g))
    };
    versions
        .iter()
        .position(|v| usable(v) && is_classic(v))
        .or_else(|| versions.iter().position(usable))
}

// ---------------------------------------------------------------------------------------------
// Featured modpacks
// ---------------------------------------------------------------------------------------------

pub const FEATURED: &[&str] = &[
    "technical-electrical",
    "waddon1sperformancemodpack",
    "waddon1-and-rhysmcs-cobblemon-pack",
    "quantum-freedom",
    "hellminers",
];

#[derive(Clone, Debug)]
pub struct PackVersion {
    pub id: String,
    pub number: String,
    /// Supported Minecraft versions this pack version targets.
    pub mc: Vec<String>,
    pub loaders: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Featured {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    /// Newest supported release version (not beta or alpha).
    pub latest_release: Option<String>,
    /// Usable versions, newest first.
    pub versions: Vec<PackVersion>,
    /// Index into `versions` that is selected by default.
    pub default: usize,
}

async fn load_one(slug: &str) -> Result<Featured> {
    let proj: Project = util::get_json(&format!("{API}/project/{slug}")).await?;
    if proj.project_type != "modpack" {
        bail!("{slug} is not a modpack");
    }
    let all: Vec<Version> = util::get_json(&format!(
        "{API}/project/{slug}/version?include_changelog=false"
    ))
    .await?;
    // Modrinth returns project versions newest-published first. Prefer the newest
    // supported release as the card's selected/default version; keep beta/alpha versions
    // available in the version selector.
    let latest_release_idx = all.iter().position(|v| v.version_type == "release" && usable(v));
    let latest_release = latest_release_idx.map(|i| all[i].version_number.clone());
    let default = latest_release_idx.or_else(|| pick_default(&all));
    let mut versions = vec![];
    let mut default_idx = 0;
    for (i, v) in all.iter().enumerate().filter(|(_, v)| usable(v)) {
        if Some(i) == default {
            default_idx = versions.len();
        }
        versions.push(PackVersion {
            id: v.id.clone(),
            number: v.version_number.clone(),
            mc: v
                .game_versions
                .iter()
                .filter(|g| supported(g))
                .cloned()
                .collect(),
            loaders: v
                .loaders
                .iter()
                .filter(|l| LOADERS.contains(&l.as_str()))
                .cloned()
                .collect(),
        });
        if versions.len() >= 60 {
            break;
        }
    }
    if versions.is_empty() {
        bail!(
            "{} has no version for Minecraft 1.20.1 or newer",
            proj.title
        );
    }
    Ok(Featured {
        project_id: proj.id,
        slug: slug.to_string(),
        title: proj.title,
        description: proj.description,
        downloads: proj.downloads,
        icon_url: proj.icon_url,
        latest_release,
        versions,
        default: default_idx,
    })
}

/// Loads every featured pack; packs that fail to load are skipped (and logged).
pub async fn load_featured(force_refresh: bool) -> Vec<Featured> {
    {
        let cache = FEATURED_CACHE.get_or_init(|| Mutex::new(None));
        if !force_refresh
            && let Ok(guard) = cache.lock()
            && let Some((saved_at, featured)) = guard.as_ref()
            && saved_at.elapsed() < Duration::from_secs(600)
        {
            return featured.clone();
        }
    }
    let results = futures_util::future::join_all(FEATURED.iter().map(|s| load_one(s))).await;
    let mut out = vec![];
    for (slug, r) in FEATURED.iter().zip(results) {
        match r {
            Ok(f) => out.push(f),
            Err(e) => events::say(format!("Could not load featured pack '{slug}': {e:#}")),
        }
    }
    if !out.is_empty() {
        let cache = FEATURED_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((Instant::now(), out.clone()));
        }
    }
    out
}

pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() { "modpack".into() } else { s }
}

// ---------------------------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub instance: String,
    /// Installed pack version (display).
    pub current: String,
    pub version_id: String,
    pub version_number: String,
}

fn rank(version_type: &str) -> u8 {
    match version_type {
        "release" => 0,
        "beta" => 1,
        _ => 2,
    }
}

/// Instances made before update support (or from a local file) have no Modrinth link. Try to find
/// it: the pack's title must match a modpack exactly AND it must have a version with the same number.
async fn ensure_link(inst: &mut Instance) -> Result<bool> {
    // FME-managed instances are updated through the module's manifest/lockfile
    // workflow, never through this legacy Modrinth archive updater.
    if inst.game_directory.as_deref() == Some(".minecraft") {
        return Ok(false);
    }
    if inst.source_provider.as_deref().is_some_and(|provider| provider != "modrinth") {
        return Ok(false);
    }
    if inst.project.is_some() && inst.source_version.is_some() {
        return Ok(true);
    }
    let hits = search_hits(&inst.pack_name, 10).await?;
    let Some(hit) = hits
        .iter()
        .find(|h| h.title.eq_ignore_ascii_case(&inst.pack_name))
    else {
        return Ok(false);
    };
    let versions = project_versions(&hit.slug, &[], Some(&inst.mc_version)).await?;
    let Some(v) = versions
        .iter()
        .find(|v| v.version_number == inst.pack_version)
    else {
        return Ok(false);
    };
    inst.source_provider = Some("modrinth".into());
    inst.project = Some(hit.slug.clone());
    inst.source_version = Some(v.id.clone());
    inst.icon_url.clone_from(&hit.icon_url);
    inst.save()?;
    Ok(true)
}

/// Index of the version to update to (list is newest first), or None if already up to date.
/// Stays on the same release channel: someone on a release is not offered betas.
fn pick_update(versions: &[Version], installed: &str) -> Option<usize> {
    let max_rank = versions
        .iter()
        .find(|v| v.id == installed)
        .map_or(0, |v| rank(&v.version_type));
    let idx = versions
        .iter()
        .position(|v| rank(&v.version_type) <= max_rank && usable(v))?;
    (versions[idx].id != installed).then_some(idx)
}

/// Is there a newer version of this instance's pack for the same Minecraft version and loader?
pub async fn check_update(inst: &mut Instance) -> Result<Option<UpdateInfo>> {
    if !ensure_link(inst).await? {
        return Ok(None);
    }
    let slug = inst.project.clone().unwrap();
    let installed = inst.source_version.clone().unwrap();
    // Instances installed before icons existed: fetch the icon once.
    if inst.icon_url.is_none()
        && let Ok(p) = util::get_json::<Project>(&format!("{API}/project/{slug}")).await
        && p.icon_url.is_some()
    {
        inst.icon_url = p.icon_url;
        let _ = inst.save();
    }
    let loader = (inst.loader != "vanilla").then(|| inst.loader.clone());
    let versions = project_versions(
        &slug,
        &loader.iter().map(String::as_str).collect::<Vec<_>>(),
        Some(&inst.mc_version),
    )
    .await?;

    let Some(idx) = pick_update(&versions, &installed) else {
        return Ok(None);
    };
    let newest = &versions[idx];
    Ok(Some(UpdateInfo {
        instance: inst.name.clone(),
        current: inst.pack_version.clone(),
        version_id: newest.id.clone(),
        version_number: newest.version_number.clone(),
    }))
}

/// Checks every installed instance. Returns the updates found and how many checks failed
/// (failures are logged).
pub async fn check_all() -> (Vec<UpdateInfo>, usize) {
    let instances = Instance::list().unwrap_or_default();
    let results = futures_util::future::join_all(instances.into_iter().map(|mut i| async move {
        let name = i.name.clone();
        (name, check_update(&mut i).await)
    }))
    .await;
    let mut out = vec![];
    let mut failed = 0;
    for (name, r) in results {
        match r {
            Ok(Some(u)) => out.push(u),
            Ok(None) => {}
            Err(e) => {
                failed += 1;
                events::say(format!("Update check for '{name}' failed: {e:#}"));
            }
        }
    }
    (out, failed)
}

/// Pack icons are only fetched from Modrinth's own CDN.
pub fn icon_host_ok(url: &str) -> bool {
    match reqwest::Url::parse(url) {
        Ok(u) => {
            u.scheme() == "https"
                && u.host_str()
                    .is_some_and(|h| h == "modrinth.com" || h.ends_with(".modrinth.com"))
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ver(mc: &[&str], loaders: &[&str]) -> Version {
        Version {
            id: "x".into(),
            project_id: String::new(),
            dependencies: vec![],
            version_number: "1".into(),
            game_versions: mc.iter().map(std::string::ToString::to_string).collect(),
            loaders: loaders
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
            version_type: "release".into(),
            files: vec![],
        }
    }

    #[test]
    fn version_floor() {
        for ok in [
            "1.20.1", "1.20.4", "1.21", "1.21.1", "1.21.8", "26.1.2", "26.2",
        ] {
            assert!(supported(ok), "{ok}");
        }
        for bad in ["1.20", "1.19.2", "1.18.2", "1.16.5", "24w14a"] {
            assert!(!supported(bad), "{bad}");
        }
    }

    #[test]
    fn default_prefers_classic_release() {
        let v = vec![
            ver(&["26.2"], &["neoforge"]),
            ver(&["1.21.1"], &["neoforge"]),
            ver(&["1.20.1"], &["forge"]),
        ];
        assert_eq!(pick_default(&v), Some(1));
        assert_eq!(pick_default(&v[..1]), Some(0));
        assert_eq!(pick_default(&[ver(&["1.19.2"], &["forge"])]), None);
        assert_eq!(pick_default(&[ver(&["1.21.1"], &["bukkit"])]), None);
    }

    fn verx(id: &str, kind: &str) -> Version {
        Version {
            id: id.into(),
            version_type: kind.into(),
            ..ver(&["1.21.1"], &["fabric"])
        }
    }

    #[test]
    fn update_choice() {
        let list = vec![
            verx("v3", "beta"),
            verx("v2", "release"),
            verx("v1", "release"),
        ];
        assert_eq!(pick_update(&list, "v1"), Some(1)); // release user skips the beta
        assert_eq!(pick_update(&list, "v2"), None);
        assert_eq!(pick_update(&list, "v3"), None);
        let list = vec![
            verx("v4", "beta"),
            verx("v3", "beta"),
            verx("v2", "release"),
        ];
        assert_eq!(pick_update(&list, "v3"), Some(0)); // a beta user is offered the newer beta
        assert_eq!(pick_update(&list, "v2"), None); // a release user is not
        assert_eq!(pick_update(&list, "gone"), Some(2)); // unknown installed id: newest release
        assert_eq!(pick_update(&[], "v1"), None);
    }

    #[test]
    fn instance_names_are_made_safe() {
        assert_eq!(sanitize("My Pack 1.21"), "My Pack 1.21");
        assert_eq!(sanitize("a/b:c"), "a_b_c");
        for hostile in ["../..", "..", ".", "/etc", "a/../b", "\\x"] {
            let n = sanitize(hostile);
            assert!(
                !n.is_empty() && n != "." && n != ".." && !n.contains(['/', '\\']),
                "{hostile:?} -> {n:?}"
            );
        }
        assert_eq!(sanitize("   "), "modpack");
    }
}
