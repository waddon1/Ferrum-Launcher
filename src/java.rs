//! Finds or downloads a Java runtime (Eclipse Temurin JRE via the Adoptium API).

use crate::{events, util};
use anyhow::{Context, Result, bail};
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Java installs the user could pick: our managed runtimes first, then system ones.
pub fn detect() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = vec![];
    if let Ok(rd) = std::fs::read_dir(util::runtimes_dir()) {
        let mut dirs: Vec<_> = rd
            .filter_map(std::result::Result::ok)
            .map(|e| e.path())
            .collect();
        dirs.sort();
        for d in dirs {
            if let (Some(bin), Some(name)) =
                (find_java(&d, 0), d.file_name().and_then(|n| n.to_str()))
            {
                out.push((format!("Managed {name}"), bin));
            }
        }
    }
    let exe = if cfg!(target_os = "windows") { "java.exe" } else { "java" };
    let mut candidates: Vec<PathBuf> = std::env::var_os("PATH")
        .map_or_default(|p| std::env::split_paths(&p).map(|d| d.join(exe)).collect());
    if !cfg!(target_os = "windows") && let Ok(rd) = std::fs::read_dir("/usr/lib/jvm") {
        candidates.extend(
            rd.filter_map(std::result::Result::ok)
                .map(|e| e.path().join("bin").join("java")),
        );
    }
    let mut seen: Vec<PathBuf> = out
        .iter()
        .filter_map(|(_, p)| std::fs::canonicalize(p).ok())
        .collect();
    for c in candidates {
        // /usr/bin/java, /bin/java and /usr/lib/jvm/default-java are often the same install.
        if let Ok(real) = std::fs::canonicalize(&c)
            && real.is_file()
            && !seen.contains(&real)
        {
            out.push((format!("System {}", real.display()), real.clone()));
            seen.push(real);
        }
    }
    out
}

pub async fn resolve(major: u32, override_path: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = override_path {
        return Ok(p);
    }
    let feature = if major == 0 { 21 } else { major };
    let dir = util::runtimes_dir().join(format!("java-{feature}"));
    if let Some(bin) = find_java(&dir, 0) {
        return Ok(bin);
    }
    install(feature, &dir).await?;
    find_java(&dir, 0).context("Java binary not found after installing runtime")
}

pub fn find_java(dir: &Path, depth: u32) -> Option<PathBuf> {
    if depth > 4 || !dir.is_dir() {
        return None;
    }
    let exe = if cfg!(target_os = "windows") { "java.exe" } else { "java" };
    let candidate = dir.join("bin").join(exe);
    if candidate.is_file() {
        return Some(candidate);
    }
    for e in std::fs::read_dir(dir).ok()? {
        if let Some(found) = find_java(&e.ok()?.path(), depth + 1) {
            return Some(found);
        }
    }
    None
}

#[derive(serde::Deserialize)]
struct Asset {
    binary: Binary,
}
#[derive(serde::Deserialize)]
struct Binary {
    package: Package,
}
#[derive(serde::Deserialize)]
struct Package {
    link: String,
    checksum: String,
}

/// The runtime is downloaded from GitHub but its sha256 comes from Adoptium's API, so a tampered
/// download is rejected.
async fn install(feature: u32, dir: &Path) -> Result<()> {
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        a => bail!("no managed Java runtime for architecture {a}; pass --java <path>"),
    };
    let (os, image) = if cfg!(target_os = "windows") {
        ("windows", "zip")
    } else if cfg!(target_os = "macos") {
        ("mac", "tar.gz")
    } else {
        ("linux", "tar.gz")
    };
    let meta: Vec<Asset> = util::get_json(&format!(
        "https://api.adoptium.net/v3/assets/latest/{feature}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    ))
    .await
    .with_context(|| format!("looking up a Java {feature} runtime"))?;
    let pkg = meta
        .into_iter()
        .next()
        .with_context(|| format!("no Java {feature} runtime is published for this system"))?
        .binary
        .package;
    let host_ok = reqwest::Url::parse(&pkg.link)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h == "github.com" || h.ends_with(".adoptium.net") || h == "adoptium.net")
        })
        .unwrap_or(false);
    if !host_ok {
        bail!(
            "refusing to download Java from an unexpected host: {}",
            pkg.link
        );
    }
    events::say(format!("Downloading Java {feature} runtime..."));
    let bytes = util::get_bytes(&pkg.link).await?;
    util::verify_sha256(&bytes, &pkg.checksum, "the Java runtime")?;
    std::fs::create_dir_all(dir)?;
    if image == "zip" {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let Some(rel) = file.enclosed_name().map(|p| p.to_owned()) else {
                continue;
            };
            let out = dir.join(rel);
            if file.is_dir() {
                std::fs::create_dir_all(&out)?;
            } else {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut dest = std::fs::File::create(out)?;
                std::io::copy(&mut file, &mut dest)?;
            }
        }
    } else {
        let gz = flate2::read::GzDecoder::new(Cursor::new(bytes));
        tar::Archive::new(gz).unpack(dir)?;
    }
    Ok(())
}
