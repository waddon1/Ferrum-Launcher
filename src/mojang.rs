//! Vanilla Minecraft: version manifest, libraries, natives, assets, and version-JSON inheritance.

use crate::util::{self, Download};
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const ASSET_BASE: &str = "https://resources.download.minecraft.net";
const LIB_BASE: &str = "https://libraries.minecraft.net/";

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<ManifestEntry>,
}
#[derive(Deserialize)]
struct ManifestEntry {
    id: String,
    url: String,
    #[serde(rename = "type", default)]
    kind: String,
}

#[derive(Clone, Debug)]
pub struct VersionChoice {
    pub id: String,
    pub kind: String,
}

/// Current release and snapshot IDs from Mojang's official version manifest.
pub async fn available_versions() -> Result<Vec<VersionChoice>> {
    let manifest: Manifest = util::get_json(MANIFEST_URL).await?;
    Ok(manifest.versions.into_iter()
        .filter(|v| v.kind == "release" || v.kind == "snapshot")
        .map(|v| VersionChoice { id: v.id, kind: v.kind })
        .collect())
}

#[derive(Deserialize, Clone, Default, Debug)]
pub struct VersionJson {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    #[serde(rename = "mainClass")]
    pub main_class: Option<String>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(rename = "assetIndex")]
    pub asset_index: Option<AssetIndexRef>,
    pub downloads: Option<Downloads>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
    /// Id of the version whose client jar is used (root of the inheritance chain).
    #[serde(skip)]
    pub jar_id: String,
}

#[derive(Deserialize, Clone, Default, Debug)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Arg>,
    #[serde(default)]
    pub jvm: Vec<Arg>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Ruled {
        rules: Vec<Rule>,
        value: StringOrVec,
    },
}

#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum StringOrVec {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Clone, Debug)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibDownloads>,
    /// Maven base URL (Fabric/Quilt style entries).
    pub url: Option<String>,
    pub sha1: Option<String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct LibDownloads {
    pub artifact: Option<Artifact>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Artifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    #[serde(default)]
    pub url: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Downloads {
    pub client: Option<Artifact>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AssetIndexRef {
    pub id: String,
    pub url: String,
    pub sha1: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct JavaVersion {
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
}
#[derive(Deserialize)]
struct AssetObject {
    hash: String,
}

// ---------------------------------------------------------------------------------------------
// Rules
// ---------------------------------------------------------------------------------------------

fn os_name() -> &'static str {
    if cfg!(target_os = "windows") { "windows" }
    else if cfg!(target_os = "macos") { "osx" }
    else { "linux" }
}

fn arch_matches(a: &str) -> bool {
    match a {
        "x86" => cfg!(target_arch = "x86"),
        "arm64" | "aarch64" => cfg!(target_arch = "aarch64"),
        "x86_64" | "amd64" => cfg!(target_arch = "x86_64"),
        _ => false,
    }
}

fn rule_matches(r: &Rule) -> bool {
    if let Some(os) = &r.os {
        if let Some(n) = &os.name
            && n != os_name()
        {
            return false;
        }
        if let Some(a) = &os.arch
            && !arch_matches(a)
        {
            return false;
        }
    }
    if let Some(f) = &r.features {
        // We run with no optional features (demo mode, custom resolution, quick play).
        if f.values().any(|v| *v) {
            return false;
        }
    }
    true
}

pub fn rules_allow(rules: &[Rule]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for r in rules {
        if rule_matches(r) {
            allowed = r.action == "allow";
        }
    }
    allowed
}

pub fn subst(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

pub fn expand_args(args: &[Arg], vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = vec![];
    for a in args {
        match a {
            Arg::Plain(s) => out.push(subst(s, vars)),
            Arg::Ruled { rules, value } => {
                if rules_allow(rules) {
                    match value {
                        StringOrVec::One(s) => out.push(subst(s, vars)),
                        StringOrVec::Many(v) => out.extend(v.iter().map(|s| subst(s, vars))),
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Version JSON loading / inheritance
// ---------------------------------------------------------------------------------------------

fn version_json_path(id: &str) -> Result<PathBuf> {
    util::validate_simple_id(id)?;
    Ok(util::shared()
        .join("versions")
        .join(id)
        .join(format!("{id}.json")))
}

async fn read_or_fetch(id: &str) -> Result<VersionJson> {
    let path = version_json_path(id)?;
    if !path.exists() {
        let manifest: Manifest = util::get_json(MANIFEST_URL).await?;
        let entry = manifest
            .versions
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(|| {
                anyhow!("version '{id}' is not a Mojang version and is not installed")
            })?;
        let bytes = util::get_bytes(&entry.url).await?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, &bytes)?;
    }
    let data = std::fs::read(&path)?;
    serde_json::from_slice(&data).with_context(|| format!("parsing {}", path.display()))
}

fn merge(mut p: VersionJson, c: VersionJson) -> VersionJson {
    let mut libs = c.libraries;
    libs.extend(std::mem::take(&mut p.libraries));
    p.libraries = libs;
    if c.main_class.is_some() {
        p.main_class = c.main_class;
    }
    if c.minecraft_arguments.is_some() {
        p.minecraft_arguments = c.minecraft_arguments;
    }
    if let Some(ca) = c.arguments {
        let pa = p.arguments.get_or_insert_with(Default::default);
        pa.game.extend(ca.game);
        pa.jvm.extend(ca.jvm);
    }
    if c.asset_index.is_some() {
        p.asset_index = c.asset_index;
    }
    if c.downloads.is_some() {
        p.downloads = c.downloads;
    }
    if c.java_version.is_some() {
        p.java_version = c.java_version;
    }
    p.id = c.id;
    p.inherits_from = None;
    p
}

/// Load a version and flatten its `inheritsFrom` chain.
pub async fn load_merged(id: &str) -> Result<VersionJson> {
    let mut chain = vec![];
    let mut cur = id.to_string();
    loop {
        if chain.len() > 8 {
            bail!("version inheritance chain too deep for {id}");
        }
        let v = read_or_fetch(&cur).await?;
        let parent = v.inherits_from.clone();
        chain.push(v);
        match parent {
            Some(p) => cur = p,
            None => break,
        }
    }
    let mut it = chain.into_iter().rev();
    let mut base = it.next().unwrap();
    base.jar_id.clone_from(&base.id);
    for child in it {
        base = merge(base, child);
    }
    base.id = id.to_string();
    Ok(base)
}

// ---------------------------------------------------------------------------------------------
// Libraries
// ---------------------------------------------------------------------------------------------

fn maven_path(name: &str) -> String {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coords.split(':').collect();
    if p.len() < 3 {
        return coords.replace(':', "/");
    }
    let (g, a, v) = (p[0].replace('.', "/"), p[1], p[2]);
    let file = match p.get(3) {
        Some(c) => format!("{a}-{v}-{c}.{ext}"),
        None => format!("{a}-{v}.{ext}"),
    };
    format!("{g}/{a}/{v}/{file}")
}

/// group:artifact[:classifier] without the version, used to let loader libs override vanilla ones.
fn lib_key(name: &str) -> String {
    let (coords, _) = name.split_once('@').unwrap_or((name, ""));
    let p: Vec<&str> = coords.split(':').collect();
    match p.len() {
        0..=2 => coords.to_string(),
        3 => format!("{}:{}", p[0], p[1]),
        _ => format!("{}:{}:{}", p[0], p[1], p[3]),
    }
}

#[derive(Default)]
struct LibSet {
    downloads: Vec<Download>,
    classpath: Vec<PathBuf>,
}

fn resolve_libs(libs: &[Library]) -> Result<LibSet> {
    let libdir = util::shared().join("libraries");
    let mut set = LibSet::default();
    let mut seen = HashSet::new();

    for lib in libs {
        if !rules_allow(&lib.rules) {
            continue;
        }
        // Loader libraries listed first override vanilla ones with the same group:artifact.
        if !seen.insert(lib_key(&lib.name)) {
            continue;
        }
        let artifact = lib.downloads.as_ref().and_then(|d| d.artifact.clone());
        let (rel, url, sha1, trust) = match artifact {
            Some(a) => (
                a.path.clone().unwrap_or_else(|| maven_path(&lib.name)),
                a.url,
                a.sha1,
                false,
            ),
            None => {
                // Maven-style entry (Fabric, Quilt, Forge-generated).
                let rel = maven_path(&lib.name);
                let base = lib.url.clone().unwrap_or_else(|| LIB_BASE.to_string());
                let base = if base.ends_with('/') {
                    base
                } else {
                    format!("{base}/")
                };
                // Libraries produced locally by a Forge installer have no real URL; keep what exists.
                (
                    rel.clone(),
                    format!("{base}{rel}"),
                    lib.sha1.clone(),
                    lib.url.is_none(),
                )
            }
        };
        let dest = util::safe_join(&libdir, &rel)?;
        if !url.is_empty() {
            let mut d = Download::new(url, dest.clone());
            d.sha1 = sha1;
            d.trust_existing = trust;
            set.downloads.push(d);
        }
        set.classpath.push(dest);
    }
    Ok(set)
}

// ---------------------------------------------------------------------------------------------
// Prepare everything needed to launch a version
// ---------------------------------------------------------------------------------------------

pub struct Prepared {
    pub version: VersionJson,
    pub classpath: Vec<PathBuf>,
    pub assets_root: PathBuf,
    pub assets_id: String,
    pub java_major: u32,
}

pub async fn prepare(id: &str) -> Result<Prepared> {
    let v = load_merged(id).await?;
    let shared = util::shared();

    // The client jar and libraries go in one batch, while the (small) asset index downloads alongside them.
    let client = v
        .downloads
        .as_ref()
        .and_then(|d| d.client.clone())
        .ok_or_else(|| anyhow!("version {id} has no client download"))?;
    let jar = shared
        .join("versions")
        .join(&v.jar_id)
        .join(format!("{}.jar", v.jar_id));
    let mut jar_dl = Download::new(client.url, jar.clone());
    jar_dl.sha1 = client.sha1;

    let ai = v
        .asset_index
        .clone()
        .ok_or_else(|| anyhow!("version {id} has no asset index"))?;
    let assets = shared.join("assets");
    let index_path = assets.join("indexes").join(format!("{}.json", ai.id));
    let mut idx_dl = Download::new(ai.url.clone(), index_path.clone());
    idx_dl.sha1 = ai.sha1.clone();

    let libs = resolve_libs(&v.libraries)?;
    let mut batch = libs.downloads;
    batch.push(jar_dl);
    futures_util::future::try_join(
        util::download_all(batch, "libraries"),
        util::download_one(&idx_dl),
    )
    .await?;

    let mut classpath = libs.classpath;
    classpath.push(jar);

    let index: AssetIndex = serde_json::from_slice(&std::fs::read(&index_path)?)?;

    let objects = assets.join("objects");
    let dls: Vec<Download> = index
        .objects
        .values()
        .map(|o| {
            let p = &o.hash[..2];
            let mut d = Download::new(
                format!("{ASSET_BASE}/{p}/{}", o.hash),
                objects.join(p).join(&o.hash),
            );
            d.sha1 = Some(o.hash.clone());
            d.trust_existing = true;
            d
        })
        .collect();
    util::download_all(dls, "assets").await?;

    let assets_root = assets.clone();

    let java_major = v.java_version.as_ref().map_or(21, |j| j.major_version);
    Ok(Prepared {
        assets_id: ai.id,
        version: v,
        classpath,
        assets_root,
        java_major,
    })
}
