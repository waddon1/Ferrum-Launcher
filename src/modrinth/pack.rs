//! Reading `.mrpack` files and installing / updating a modpack instance from them.

use super::{Hashes, check_update, fetch_pack, host_allowed, sanitize, supported};
use crate::events;
use crate::instance::Instance;
use crate::util::{self, Download, sha1_file};
use crate::{loaders, mojang};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Index {
    name: String,
    #[serde(rename = "versionId")]
    version_id: String,
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}
#[derive(Deserialize)]
struct PackFile {
    path: String,
    hashes: Hashes,
    env: Option<Env>,
    downloads: Vec<String>,
}
#[derive(Deserialize)]
struct Env {
    client: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// .mrpack helpers shared by install and update
// ---------------------------------------------------------------------------------------------

type PackZip = zip::ZipArchive<Cursor<Vec<u8>>>;

/// Limits against malicious or broken archives ("zip bombs").
const MAX_ENTRIES: usize = 200_000;
const MAX_INDEX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_OVERRIDES_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
const MAX_OVERRIDE_FILE: u64 = 2 * 1024 * 1024 * 1024;

fn open_zip(bytes: Vec<u8>) -> Result<PackZip> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).context("not a valid .mrpack file")?;
    if zip.len() > MAX_ENTRIES {
        bail!(
            "the modpack archive has an unreasonable number of files ({})",
            zip.len()
        );
    }
    Ok(zip)
}

fn parse_index(zip: &mut PackZip) -> Result<Index> {
    let f = zip
        .by_name("modrinth.index.json")
        .context("modrinth.index.json missing; not a Modrinth modpack")?;
    use std::io::Read;
    serde_json::from_reader(f.take(MAX_INDEX_BYTES)).context("parsing modrinth.index.json")
}

fn pack_mc(index: &Index) -> Result<String> {
    index
        .dependencies
        .get("minecraft")
        .cloned()
        .context("pack declares no minecraft version")
}

fn detect_loader(index: &Index) -> (String, Option<String>) {
    [
        ("fabric", "fabric-loader"),
        ("quilt", "quilt-loader"),
        ("forge", "forge"),
        ("neoforge", "neoforge"),
    ]
    .iter()
    .find_map(|(l, key)| {
        index
            .dependencies
            .get(*key)
            .map(|v| (l.to_string(), Some(v.clone())))
    })
    .unwrap_or_else(|| ("vanilla".to_string(), None))
}

fn client_files(index: &Index) -> impl Iterator<Item = &PackFile> {
    index
        .files
        .iter()
        .filter(|f| f.env.as_ref().and_then(|e| e.client.as_deref()) != Some("unsupported"))
}

fn build_downloads(index: &Index, game_dir: &Path) -> Result<Vec<Download>> {
    let mut dls = vec![];
    for f in client_files(index) {
        let dest = util::safe_join(game_dir, &f.path)?;
        let url = f
            .downloads
            .iter()
            .find(|u| host_allowed(u))
            .with_context(|| format!("no download for {} from an allowed host", f.path))?;
        let d = Download::new(url.clone(), dest)
            .with_hashes(f.hashes.sha1.clone(), f.hashes.sha512.clone());
        dls.push(d);
    }
    Ok(dls)
}

/// Every file shipped in `overrides/` and `client-overrides/` (the latter wins):
/// relative path -> (zip entry index, sha1).
fn override_map(zip: &mut PackZip) -> Result<HashMap<String, (usize, String)>> {
    let mut map = HashMap::new();
    let mut budget = MAX_OVERRIDES_TOTAL;
    for prefix in ["overrides/", "client-overrides/"] {
        for i in 0..zip.len() {
            let mut e = zip.by_index(i)?;
            let name = e.name()?.into_owned();
            let Some(rel) = name.strip_prefix(prefix) else {
                continue;
            };
            if rel.is_empty() || e.is_dir() {
                continue;
            }
            // Validate cross-platform paths before accepting archive override entries.
            util::safe_join(Path::new("."), rel)?;
            let hash = util::sha1_reader(&mut e, &mut budget)
                .context("the modpack's override files are unreasonably large")?;
            map.insert(rel.to_string(), (i, hash));
        }
    }
    Ok(map)
}

/// `mods/x.jar` -> `mods/x.jar.disabled`
pub fn disabled_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".disabled");
    PathBuf::from(s)
}

/// True if the file was disabled by the player (renamed to `.disabled`) and is identical to what the pack ships.
fn disabled_copy_matches(d: &Download) -> bool {
    let dis = disabled_path(&d.dest);
    dis.is_file()
        && d.sha1.is_some()
        && sha1_file(&dis) == d.sha1.as_ref().map(|h| h.to_lowercase())
}

/// Write override files. With `old` (an update), files the player has changed are left alone.
fn apply_overrides(
    zip: &mut PackZip,
    game_dir: &Path,
    map: &HashMap<String, (usize, String)>,
    old: Option<&HashMap<String, (usize, String)>>,
) -> Result<()> {
    let mut kept = 0;
    for (rel, (idx, hash)) in map {
        let dest = util::safe_join(game_dir, rel)?;
        if let Some(old) = old
            && dest.exists()
        {
            let current = sha1_file(&dest);
            if current.as_deref() == Some(hash.as_str()) {
                continue; // already up to date
            }
            let untouched = old
                .get(rel)
                .is_some_and(|(_, h)| Some(h.as_str()) == current.as_deref());
            if !untouched {
                kept += 1;
                events::say(format!("Kept your version of {rel}"));
                continue;
            }
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut e = zip.by_index(*idx)?;
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(
            &mut std::io::Read::take(&mut e, MAX_OVERRIDE_FILE),
            &mut out,
        )?;
    }
    if kept > 0 {
        events::say(format!(
            "{kept} config file(s) you changed were kept as they are."
        ));
    }
    Ok(())
}

/// Returns the instance name.
pub async fn install(
    source: &str,
    name: Option<String>,
    version: Option<String>,
) -> Result<String> {
    let (bytes, link) = if Path::new(source).is_file() {
        (std::fs::read(source)?, None)
    } else {
        let f = fetch_pack(source, version.as_deref()).await?;
        (f.bytes, Some((f.slug, f.version_id, f.icon_url)))
    };

    let mut zip = open_zip(bytes)?;
    let index = parse_index(&mut zip)?;
    let mc = pack_mc(&index)?;
    let (loader, loader_version) = detect_loader(&index);

    if !supported(&mc) {
        bail!("this pack targets Minecraft {mc}; waddon1-launcher supports 1.20.1 and newer only");
    }

    let inst_name = sanitize(&name.unwrap_or_else(|| index.name.clone()));
    let inst_dir = Instance::dir_for(&inst_name)?;
    if inst_dir.exists() {
        bail!(
            "instance '{inst_name}' already exists. Use --name to pick another name or `waddon1-launcher remove {inst_name}`."
        );
    }
    let game_dir = inst_dir.join("minecraft");
    std::fs::create_dir_all(&game_dir)?;

    events::say(format!(
        "Installing '{}' {} (Minecraft {mc}, {loader}{})",
        index.name,
        index.version_id,
        loader_version.as_ref().map_or_default(|v| format!(" {v}"))
    ));

    // 1. Vanilla base. Only the Forge/NeoForge installers need it up front; for the other loaders the
    //    final prepare() below fetches everything, so doing it twice would just repeat the checks.
    if matches!(loader.as_str(), "forge" | "neoforge") {
        mojang::prepare(&mc).await?;
    }

    // 2. Loader
    let version_id = match &loader_version {
        Some(lv) => loaders::install(&loader, lv, &mc).await?,
        None => mc.clone(),
    };

    // 3. Pack files
    util::download_all(build_downloads(&index, &game_dir)?, "mods").await?;

    // 4. Overrides (client-overrides win over overrides)
    let map = override_map(&mut zip)?;
    apply_overrides(&mut zip, &game_dir, &map, None)?;

    // 5. Make sure the final version has everything it needs, then record the instance
    mojang::prepare(&version_id).await?;
    let pack_files: Vec<String> = client_files(&index).map(|f| f.path.clone()).collect();
    Instance {
        name: inst_name.clone(),
        pack_name: index.name,
        pack_version: index.version_id,
        mc_version: mc,
        loader,
        loader_version,
        version_id,
        project: link.as_ref().map(|l| l.0.clone()),
        icon_url: link.as_ref().and_then(|l| l.2.clone()),
        launch: Default::default(),
        pack_files,
        source_version: link.map(|l| l.1),
    }
    .save()?;

    Ok(inst_name)
}

/// Update an instance in place. Worlds, screenshots, your options and any config you edited are kept;
/// mods the new pack version no longer includes are removed.
pub async fn update(name: &str) -> Result<String> {
    let mut inst = Instance::load(name)?;
    let info = check_update(&mut inst)
        .await?
        .context("no update available for this instance")?;
    let slug = inst
        .project
        .clone()
        .context("instance is not linked to a Modrinth modpack")?;
    events::say(format!(
        "Updating '{name}': {} -> {}",
        info.current, info.version_number
    ));

    let new_pack = fetch_pack(&slug, Some(&info.version_id)).await?;
    // The version we installed tells us which files are ours to replace or remove.
    let old_bytes = match inst.source_version.clone() {
        Some(old_id) => match fetch_pack(&slug, Some(&old_id)).await {
            Ok(f) => Some(f.bytes),
            Err(e) => {
                events::say(format!(
                    "Could not fetch the old pack version ({e:#}). Old mod files will not be cleaned up; \
                     if the game complains about duplicate mods, remove the old copies from the mods folder."
                ));
                None
            }
        },
        None => None,
    };

    let mut new_zip = open_zip(new_pack.bytes)?;
    let new_index = parse_index(&mut new_zip)?;
    let mc = pack_mc(&new_index)?;
    if mc != inst.mc_version {
        bail!(
            "the new version targets Minecraft {mc}, but this instance uses {}. Install it as a separate instance instead.",
            inst.mc_version
        );
    }
    let (loader, loader_version) = detect_loader(&new_index);
    let game_dir = inst.game_dir();

    // Loader (the pack may require a newer loader build). Only the Forge/NeoForge installers need the
    // vanilla files first; the final prepare() below covers the rest.
    if matches!(loader.as_str(), "forge" | "neoforge") {
        mojang::prepare(&mc).await?;
    }
    let version_id = match &loader_version {
        Some(lv) => loaders::install(&loader, lv, &mc).await?,
        None => mc.clone(),
    };

    // Work out what the old version put on disk
    let (old_paths, old_overrides) = match old_bytes {
        Some(b) => {
            let mut z = open_zip(b)?;
            let idx = parse_index(&mut z)?;
            let paths: Vec<String> = client_files(&idx).map(|f| f.path.clone()).collect();
            (paths, Some(override_map(&mut z)?))
        }
        None => (vec![], None),
    };

    // Remove files the new version no longer ships
    let new_paths: HashSet<&str> = client_files(&new_index).map(|f| f.path.as_str()).collect();
    for p in old_paths.iter().filter(|p| !new_paths.contains(p.as_str())) {
        if let Ok(dest) = util::safe_join(&game_dir, p) {
            // A mod the player disabled lives on as `<name>.jar.disabled`; remove that too.
            for f in [dest.clone(), disabled_path(&dest)] {
                if f.is_file() && std::fs::remove_file(&f).is_ok() {
                    events::say(format!("Removed {p}"));
                }
            }
        }
    }

    // New and changed mods (unchanged ones are verified by hash and skipped)
    let mut downloads = build_downloads(&new_index, &game_dir)?;
    // Keep mods the player disabled, as long as that file is unchanged in the new pack version.
    downloads.retain(|d| d.dest.exists() || !disabled_copy_matches(d));
    util::download_all(downloads, "mods").await?;

    // Config / override files, never overwriting what the player changed
    let new_overrides = override_map(&mut new_zip)?;
    apply_overrides(
        &mut new_zip,
        &game_dir,
        &new_overrides,
        Some(old_overrides.as_ref().unwrap_or(&HashMap::new())),
    )?;
    if let Some(old) = &old_overrides {
        for (rel, (_, hash)) in old.iter().filter(|(r, _)| !new_overrides.contains_key(*r)) {
            if let Ok(dest) = util::safe_join(&game_dir, rel)
                && sha1_file(&dest).as_deref() == Some(hash.as_str())
                && std::fs::remove_file(&dest).is_ok()
            {
                events::say(format!("Removed {rel}"));
            }
        }
    }

    mojang::prepare(&version_id).await?;
    inst.pack_files = client_files(&new_index).map(|f| f.path.clone()).collect();
    inst.pack_name = new_index.name;
    inst.pack_version = new_index.version_id;
    inst.source_version = Some(info.version_id);
    inst.loader = loader;
    inst.loader_version = loader_version;
    inst.version_id = version_id;
    inst.save()?;
    Ok(format!("Updated '{name}' to {}", inst.pack_version))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_zip(files: &[(&str, &str)]) -> PackZip {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, c) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(c.as_bytes()).unwrap();
        }
        open_zip(w.finish().unwrap().into_inner()).unwrap()
    }


    #[test]
    fn curseforge_cdn_hosts_are_allowed_but_lookalikes_are_not() {
        assert!(super::super::host_allowed("https://media.forgecdn.net/files/mod.jar"));
        assert!(super::super::host_allowed("https://mediafilez.forgecdn.net/files/mod.jar"));
        assert!(super::super::host_allowed("https://edge.forgecdn.net/files/mod.jar"));
        assert!(!super::super::host_allowed("https://forgecdn.net.evil.example/mod.jar"));
        assert!(!super::super::host_allowed("http://media.forgecdn.net/files/mod.jar"));
    }

    #[test]
    fn overrides_never_clobber_player_changes() {
        let dir = std::env::temp_dir().join(format!("w1-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();

        // What the OLD version installed, and what is on disk now.
        let mut old = make_zip(&[
            ("overrides/config/untouched.toml", "v1"),
            ("overrides/config/edited.toml", "v1"),
            ("overrides/options.txt", "default"),
            ("overrides/config/dropped.toml", "v1"),
        ]);
        let old_map = override_map(&mut old).unwrap();
        std::fs::write(dir.join("config/untouched.toml"), "v1").unwrap();
        std::fs::write(dir.join("config/edited.toml"), "player edit").unwrap();
        std::fs::write(dir.join("options.txt"), "my settings").unwrap();

        // The NEW version.
        let mut new = make_zip(&[
            ("overrides/config/untouched.toml", "v2"),
            ("overrides/config/edited.toml", "v2"),
            ("overrides/options.txt", "default2"),
            ("overrides/config/added.toml", "v2"),
            ("client-overrides/config/added.toml", "v2-client"),
        ]);
        let new_map = override_map(&mut new).unwrap();
        apply_overrides(&mut new, &dir, &new_map, Some(&old_map)).unwrap();

        let read = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        assert_eq!(read("config/untouched.toml"), "v2"); // unmodified -> updated
        assert_eq!(read("config/edited.toml"), "player edit"); // modified -> kept
        assert_eq!(read("options.txt"), "my settings"); // modified -> kept
        assert_eq!(read("config/added.toml"), "v2-client"); // new file, client-overrides wins
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_mods_survive_updates() {
        use sha1::{Digest, Sha1};
        let dir = std::env::temp_dir().join(format!("w1-dis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        std::fs::write(dir.join("mods/a.jar.disabled"), b"data").unwrap();

        let mut d = Download::new("https://cdn.modrinth.com/x.jar", dir.join("mods/a.jar"));
        d.sha1 = Some(util::hex(Sha1::digest(b"data")));
        assert!(
            disabled_copy_matches(&d),
            "unchanged + disabled: keep it disabled, don't re-download"
        );

        d.sha1 = Some("0".repeat(40));
        assert!(
            !disabled_copy_matches(&d),
            "the pack changed this file: download the new one"
        );

        d.sha1 = None;
        assert!(
            !disabled_copy_matches(&d),
            "no hash to compare: play safe and download"
        );

        assert_eq!(
            disabled_path(Path::new("mods/a.jar")),
            PathBuf::from("mods/a.jar.disabled")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
