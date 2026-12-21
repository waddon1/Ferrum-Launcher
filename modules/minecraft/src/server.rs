//! Packwiz-to-server package builder. Builds into a fresh staging directory and
//! publishes a ZIP only after the server runtime and eligible mods are installed.
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha512};
use std::{io::{Read, Write}, path::{Component, Path, PathBuf}, process::Stdio};
use tokio::process::Command;

fn safe_relative(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    if value.is_empty() || value.contains('\\') || value.contains(':')
        || path.components().any(|c| !matches!(c, Component::Normal(_))) {
        bail!("unsafe path in Packwiz metadata");
    }
    Ok(path.to_path_buf())
}
fn checked_url(value: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(value).context("invalid mod download URL")?;
    if url.scheme() != "https" || url.host_str().is_none() { bail!("server mod downloads must use HTTPS"); }
    Ok(url)
}
fn digest(format: &str, bytes: &[u8]) -> Result<String> {
    let value = match format.to_ascii_lowercase().as_str() {
        "sha1" => Sha1::digest(bytes).iter().map(|b|format!("{b:02x}")).collect(),
        "sha256" => Sha256::digest(bytes).iter().map(|b|format!("{b:02x}")).collect(),
        "sha512" => Sha512::digest(bytes).iter().map(|b|format!("{b:02x}")).collect(),
        other => bail!("unsupported mod checksum format '{other}'"),
    };
    Ok(value)
}
async fn fetch(client: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>> {
    let url = checked_url(url)?;
    let response = client.get(url).send().await?.error_for_status()?;
    if response.content_length().is_some_and(|n| n > limit as u64) { bail!("download exceeds size limit"); }
    let bytes = response.bytes().await?;
    if bytes.is_empty() || bytes.len() > limit { bail!("download is empty or exceeds size limit"); }
    Ok(bytes.to_vec())
}
fn copy_project_files(project: &Path, stage: &Path) -> Result<()> {
    fn walk(root: &Path, dir: &Path, stage: &Path) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_symlink() { bail!("Packwiz project contains a symbolic link"); }
            let relative = path.strip_prefix(root)?;
            let first = relative.components().next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
            if matches!(first, ".ferrum" | ".git" | "mods" | "pack.toml" | "index.toml") { continue; }
            if kind.is_dir() { walk(root, &path, stage)?; }
            else if kind.is_file() {
                let target = stage.join(relative);
                if let Some(parent) = target.parent() { std::fs::create_dir_all(parent)?; }
                std::fs::copy(&path, target)?;
            }
        }
        Ok(())
    }
    walk(project, project, stage)
}
async fn install_runtime(stage: &Path, loader: &str, mc: &str, version: &str, client: &reqwest::Client) -> Result<()> {
    let java = std::env::var_os("JAVA_HOME").map(PathBuf::from)
        .map(|p| p.join("bin").join(if cfg!(windows) {"java.exe"} else {"java"}))
        .filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(if cfg!(windows) {"java.exe"} else {"java"}));
    match loader {
        "neoforge" => {
            let (artifact, url) = if mc == "1.20.1" {
                let full = format!("{mc}-{version}");
                (format!("neoforge-{full}-installer.jar"),
                 format!("https://maven.neoforged.net/releases/net/neoforged/forge/{full}/forge-{full}-installer.jar"))
            } else {
                (format!("neoforge-{version}-installer.jar"),
                 format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"))
            };
            let bytes = fetch(client, &url, 512 * 1024 * 1024).await?;
            let installer = stage.join(&artifact);
            tokio::fs::write(&installer, bytes).await?;
            let status = Command::new(&java).arg("-jar").arg(&installer).arg("--installServer")
                .current_dir(stage).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                .status().await.context("could not run NeoForge server installer; install Java and ensure it is on PATH")?;
            let _ = tokio::fs::remove_file(&installer).await;
            if !status.success() { bail!("NeoForge server installer exited with {status}"); }
        }
        "fabric" => {
            let installers: Value = client.get("https://meta.fabricmc.net/v2/versions/installer")
                .send().await?.error_for_status()?.json().await.context("reading Fabric installer versions")?;
            let installer_version = installers.as_array().and_then(|a| a.first())
                .and_then(|v| v.get("version")).and_then(Value::as_str)
                .context("Fabric installer version list was empty")?;
            let url = format!("https://maven.fabricmc.net/net/fabricmc/fabric-installer/{installer_version}/fabric-installer-{installer_version}.jar");
            let bytes = fetch(client, &url, 128 * 1024 * 1024).await?;
            let installer = stage.join("fabric-installer.jar");
            tokio::fs::write(&installer, bytes).await?;
            let status = Command::new(&java).arg("-jar").arg(&installer).arg("server")
                .arg("-mcversion").arg(mc).arg("-loader").arg(version).arg("-downloadMinecraft")
                .current_dir(stage).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
                .status().await.context("could not run Fabric server installer; install Java and ensure it is on PATH")?;
            let _ = tokio::fs::remove_file(&installer).await;
            if !status.success() { bail!("Fabric server installer exited with {status}"); }
        }
        other => bail!("server export currently supports NeoForge and Fabric, not '{other}'"),
    }
    Ok(())
}
fn archive_directory(root: &Path, destination: &Path) -> Result<usize> {
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(destination)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    fn walk(root: &Path, dir: &Path, zip: &mut zip::ZipWriter<std::fs::File>, options: zip::write::SimpleFileOptions, count: &mut usize) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_symlink() { bail!("staging directory unexpectedly contains a symbolic link"); }
            let rel = path.strip_prefix(root)?;
            let name = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            if kind.is_dir() { walk(root, &path, zip, options, count)?; }
            else if kind.is_file() {
                zip.start_file(name, options)?;
                let mut input = std::fs::File::open(&path)?;
                std::io::copy(&mut input, zip)?;
                *count += 1;
            }
        }
        Ok(())
    }
    let mut count = 0;
    walk(root, root, &mut zip, options, &mut count)?;
    zip.finish()?;
    Ok(count)
}

/// Generate a portable dedicated-server ZIP from a Packwiz project.
/// Unknown-side mods are deliberately excluded and reported to the caller.
pub async fn build_packwiz_server(project: &Path, destination: &Path) -> Result<(PathBuf, usize, usize)> {
    crate::packwiz::validate(project).context("validating Packwiz project before server export")?;
    let pack = crate::packwiz::open(project)?;
    let loader = if pack.versions.neoforge.is_some() { "neoforge" }
        else if pack.versions.fabric.is_some() { "fabric" }
        else { bail!("select a NeoForge or Fabric loader in the Packwiz project before exporting a server"); };
    let loader_version = if loader == "neoforge" { pack.versions.neoforge.as_deref().unwrap() } else { pack.versions.fabric.as_deref().unwrap() };
    let inventory = crate::packwiz::server_mod_inventory(project)?;
    let eligible: Vec<_> = inventory.iter().filter(|m| m.included).collect();
    let excluded = inventory.len().saturating_sub(eligible.len());
    if eligible.is_empty() { bail!("no mods are explicitly marked server-side or both; refusing to create an empty modded server"); }
    let destination = if destination.is_absolute() { destination.to_path_buf() } else { std::env::current_dir()?.join(destination) };
    if destination.extension().and_then(|s|s.to_str()) != Some("zip") { bail!("server export destination must end in .zip"); }
    if destination.exists() { bail!("server ZIP already exists; choose a new destination"); }
    let parent = destination.parent().context("server ZIP must have a parent directory")?;
    std::fs::create_dir_all(parent)?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let stage = parent.join(format!(".ferrum-server-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&stage)?;
    let client = reqwest::Client::builder().user_agent("FerrumLauncher/0.1.29 (Packwiz Server Export)").build()?;
    let result: Result<usize> = async {
        install_runtime(&stage, loader, &pack.versions.minecraft, loader_version, &client).await?;
        copy_project_files(project, &stage)?;
        let mods_dir = stage.join("mods");
        tokio::fs::create_dir_all(&mods_dir).await?;
        for item in eligible {
            let meta_path = project.join(safe_relative(&item.file)?);
            let meta_text = tokio::fs::read_to_string(&meta_path).await?;
            let meta: toml::Value = toml::from_str(&meta_text).context("parsing server mod metafile")?;
            let download = meta.get("download").context("eligible mod has no [download] metadata")?;
            let url = download.get("url").and_then(toml::Value::as_str).context("eligible mod has no download URL")?;
            let filename = meta.get("filename").and_then(toml::Value::as_str)
                .or_else(|| Path::new(&item.file).file_stem().and_then(|s|s.to_str()))
                .context("eligible mod has no safe filename")?;
            let filename = if filename.ends_with(".jar") { filename.to_owned() } else { format!("{filename}.jar") };
            let target_name = Path::new(&filename).file_name().and_then(|s|s.to_str()).context("invalid mod filename")?;
            if target_name != filename || filename.chars().any(|c| matches!(c, '/' | '\\\\' | ':')) { bail!("unsafe mod filename in {}", item.file); }
            let bytes = fetch(&client, url, 512 * 1024 * 1024).await.context(format!("downloading {}", item.name))?;
            let format = download.get("hash-format").and_then(toml::Value::as_str)
                .context("server mod download metadata is missing hash-format")?;
            let expected = download.get("hash").and_then(toml::Value::as_str)
                .context("server mod download metadata is missing its checksum")?;
            let actual = digest(format, &bytes)?;
            if !actual.eq_ignore_ascii_case(expected) { bail!("checksum mismatch for {}", item.name); }
            let target = mods_dir.join(filename);
            if target.exists() { bail!("two server mods resolve to the same filename: {}", target.file_name().unwrap_or_default().to_string_lossy()); }
            tokio::fs::write(target, bytes).await?;
        }
        std::fs::write(stage.join("eula.txt"), "eula=false\n")?;
        #[cfg(unix)]
        {
            let script = if loader == "neoforge" {
                "#!/usr/bin/env sh\ncd \"$(dirname \"$0\")\"\nexec sh ./run.sh nogui\n"
            } else {
                "#!/usr/bin/env sh\ncd \"$(dirname \"$0\")\"\nexec java -Xms2G -Xmx4G -jar fabric-server-launch.jar nogui\n"
            };
            std::fs::write(stage.join("start.sh"), script)?;
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(stage.join("start.sh"), std::fs::Permissions::from_mode(0o755))?;
        }
        #[cfg(windows)]
        {
            let script = if loader == "neoforge" {
                "@echo off\r\ncall run.bat nogui\r\npause\r\n"
            } else {
                "@echo off\r\njava -Xms2G -Xmx4G -jar fabric-server-launch.jar nogui\r\npause\r\n"
            };
            std::fs::write(stage.join("start.bat"), script)?;
        }
        let count = archive_directory(&stage, &destination)?;
        Ok(count)
    }.await;
    let _ = std::fs::remove_dir_all(&stage);
    match result {
        Ok(count) => Ok((destination, count, excluded)),
        Err(error) => { let _ = std::fs::remove_file(&destination); Err(error) }
    }
}
