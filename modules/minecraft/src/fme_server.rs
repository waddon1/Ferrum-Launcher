//! Native FME dedicated-server deployment.
//!
//! Server dependencies are resolved independently from client-only dependencies.
//! Deployments are staged beside the destination and published only after every
//! artifact has passed its provider checksum and the generated server lock verifies.

use anyhow::{bail, Context, Result};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::{collections::BTreeSet, fs, path::{Component, Path, PathBuf}, process::Stdio};
use tokio::process::Command;

fn safe_relative(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    if value.is_empty() || value.contains('\\') || value.contains(':')
        || path.components().any(|part| !matches!(part, Component::Normal(_))) {
        bail!("unsafe relative path in FME server project");
    }
    Ok(path.to_path_buf())
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn verify_provider_hashes(artifact: &crate::fme_resolver::ResolvedArtifact, bytes: &[u8]) -> Result<()> {
    if artifact.size != bytes.len() as u64 {
        bail!("download size mismatch for {}", artifact.filename);
    }
    for (algorithm, expected) in &artifact.hashes {
        let actual = match algorithm.to_ascii_lowercase().as_str() {
            "sha1" => Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "md5" => Md5::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "sha512" => Sha512::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            other => bail!("unsupported provider checksum algorithm '{other}'"),
        };
        if !actual.eq_ignore_ascii_case(expected) {
            bail!("provider checksum mismatch for {}", artifact.filename);
        }
    }
    Ok(())
}

async fn download_artifact(client: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>> {
    let parsed = reqwest::Url::parse(url).context("invalid provider download URL")?;
    if parsed.scheme() != "https" || parsed.host_str().is_none()
        || !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("FME server artifact URLs must be HTTPS without embedded credentials");
    }
    let response = client.get(parsed).send().await?.error_for_status()?;
    if response.content_length().is_some_and(|size| size > limit as u64) {
        bail!("server mod download exceeds the size limit");
    }
    let bytes = response.bytes().await?;
    if bytes.is_empty() || bytes.len() > limit { bail!("server mod download is empty or too large"); }
    Ok(bytes.to_vec())
}

fn copy_tree(source: &Path, destination: &Path, replace_existing: bool) -> Result<()> {
    let metadata = match fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        bail!("override directory must be a real directory: {}", source.display());
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_symlink() { bail!("symbolic links are not allowed in FME server overrides"); }
        let name = entry.file_name();
        let target = destination.join(name);
        if kind.is_dir() {
            if target.exists() {
                let target_meta = fs::symlink_metadata(&target)?;
                if target_meta.file_type().is_symlink() || !target_meta.is_dir() {
                    bail!("override path collides with a non-directory: {}", target.display());
                }
            } else {
                fs::create_dir(&target)?;
            }
            copy_tree(&source_path, &target, replace_existing)?;
        } else if kind.is_file() {
            match fs::symlink_metadata(&target) {
                Ok(existing) if existing.file_type().is_symlink() || !existing.is_file() =>
                    bail!("override destination is not a regular file: {}", target.display()),
                Ok(_) if !replace_existing =>
                    bail!("override file collides with generated server content: {}", target.display()),
                Ok(_) => {},
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
                Err(error) => return Err(error.into()),
            }
            if let Some(parent) = target.parent() { fs::create_dir_all(parent)?; }
            fs::copy(&source_path, &target)?;
        }
    }
    Ok(())
}

async fn install_neoforge_runtime(stage: &Path, minecraft: &str, version: &str, client: &reqwest::Client) -> Result<()> {
    let java = crate::loaders::managed_java_for_minecraft(&crate::module_root(), minecraft).await
        .map_err(anyhow::Error::msg)
        .context("resolving the managed Java runtime for the FME server")?;
    let (artifact, url) = if minecraft == "1.20.1" {
        let full = format!("{minecraft}-{version}");
        (format!("neoforge-{full}-installer.jar"),
         format!("https://maven.neoforged.net/releases/net/neoforged/forge/{full}/forge-{full}-installer.jar"))
    } else {
        (format!("neoforge-{version}-installer.jar"),
         format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"))
    };
    let bytes = download_artifact(client, &url, 512 * 1024 * 1024).await?;
    let installer = stage.join(&artifact);
    tokio::fs::write(&installer, bytes).await?;
    let status = Command::new(&java).arg("-jar").arg(&installer).arg("--installServer")
        .current_dir(stage).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().await.context("could not run the NeoForge server installer")?;
    let _ = tokio::fs::remove_file(&installer).await;
    if !status.success() { bail!("NeoForge server installer exited with {status}"); }
    Ok(())
}

/// Build a native FME dedicated-server directory. Client-only dependencies are
/// excluded; both/server dependencies are installed and recorded in a server lock.
pub async fn build_fme_server(project: &Path, destination: &Path, curseforge_key: Option<&str>) -> Result<(PathBuf, usize, usize)> {
    let project_meta = fs::symlink_metadata(project).context("inspecting FME project directory")?;
    if project_meta.file_type().is_symlink() || !project_meta.is_dir() {
        bail!("FME project path must be a real directory");
    }
    let manifest_path = project.join(crate::fme::MANIFEST_FILE);
    let manifest_meta = fs::symlink_metadata(&manifest_path)?;
    if manifest_meta.file_type().is_symlink() || !manifest_meta.is_file() || manifest_meta.len() > 1024 * 1024 {
        bail!("FME manifest must be a regular file no larger than 1 MiB");
    }
    let manifest_bytes = fs::read(&manifest_path)?;
    let manifest_text = std::str::from_utf8(&manifest_bytes).context("FME manifest is not UTF-8")?;
    let manifest = crate::fme::Manifest::parse(manifest_text).map_err(|issues| anyhow::anyhow!(
        "invalid FME manifest: {}", issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; ")
    ))?;
    if manifest.minecraft.loader != crate::fme::Loader::NeoForge {
        bail!("native FME server deployment currently supports NeoForge first; this project selects {:?}",
            manifest.minecraft.loader);
    }
    let loader_version = manifest.minecraft.loader_version.as_deref()
        .context("FME project must pin an exact NeoForge loader version before server deployment")?;
    let server_mods = manifest.mods.iter().filter(|dependency|
        matches!(&dependency.side, &crate::fme::ModSide::Both | &crate::fme::ModSide::Server)
    ).cloned().collect::<Vec<_>>();
    let excluded = manifest.mods.len().saturating_sub(server_mods.len());
    if server_mods.iter().any(|dependency| dependency.provider == crate::fme::Provider::Direct) {
        bail!("direct-file server dependencies need explicit URL and checksum metadata; remove or convert them before deployment");
    }
    if server_mods.is_empty() {
        bail!("no dependencies are marked both-side or server-side; refusing to deploy an empty modded server");
    }
    let mut server_manifest = manifest.clone();
    server_manifest.mods = server_mods;
    let (_expanded_server_manifest, resolution) =
        crate::fme_resolver::resolve_manifest_with_dependencies_and_key(&server_manifest, curseforge_key).await
            .map_err(|error| anyhow::anyhow!("resolving FME server dependencies: {error}"))?;

    let destination = if destination.is_absolute() { destination.to_path_buf() } else { std::env::current_dir()?.join(destination) };
    if destination.exists() { bail!("server destination already exists; choose an empty new directory"); }
    let parent = destination.parent().context("server destination must have a parent directory")?;
    fs::create_dir_all(parent)?;
    let parent_meta = fs::symlink_metadata(parent)?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        bail!("server destination parent must be a real directory");
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let stage = parent.join(format!(".fme-server-{}-{nonce}", std::process::id()));
    fs::create_dir(&stage)?;
    let client = reqwest::Client::builder().user_agent("FerrumLauncher/FME-Server")
        .https_only(true).build()?;

    let result: Result<(usize, usize)> = async {
        install_neoforge_runtime(&stage, &manifest.minecraft.version, loader_version, &client).await?;
        let mods_dir = stage.join("mods");
        tokio::fs::create_dir_all(&mods_dir).await?;
        let mut lock_entries = Vec::with_capacity(resolution.artifacts.len());
        let mut destinations = BTreeSet::new();
        for artifact in &resolution.artifacts {
            let relative = safe_relative(&artifact.destination)?;
            if !destinations.insert(artifact.destination.to_ascii_lowercase()) {
                bail!("two FME server artifacts target the same path: {}", artifact.destination);
            }
            let bytes = download_artifact(&client, &artifact.url, 512 * 1024 * 1024).await
                .with_context(|| format!("downloading server mod {}", artifact.filename))?;
            verify_provider_hashes(artifact, &bytes)?;
            let sha256 = sha_hex(&bytes);
            let target = stage.join(&relative);
            if let Some(parent) = target.parent() { tokio::fs::create_dir_all(parent).await?; }
            if target.exists() { bail!("server mod path collides with generated runtime content: {}", artifact.destination); }
            tokio::fs::write(&target, &bytes).await?;
            lock_entries.push(crate::fme::LockEntry {
                provider: artifact.provider.clone(),
                project_id: artifact.project_id.clone(),
                version_id: artifact.version_id.clone(),
                path: artifact.destination.clone(),
                url: artifact.url.clone(),
                sha256,
                size: bytes.len() as u64,
                filename: artifact.filename.clone(),
            });
        }
        copy_tree(&project.join("overrides"), &stage, false)?;
        copy_tree(&project.join("server-overrides"), &stage, true)?;
        let server_lock = crate::fme::Lockfile {
            schema: crate::fme::LOCK_SCHEMA,
            manifest_sha256: crate::fme::sha256_hex(&manifest_bytes),
            entries: lock_entries,
        };
        let issues = server_lock.validate_structure();
        if !issues.is_empty() {
            bail!("generated server lock is invalid: {}", issues.into_iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "));
        }
        let lock_text = server_lock.to_toml().map_err(|issues| anyhow::anyhow!(
            "could not serialize server lock: {}", issues.into_iter().map(|issue| issue.message).collect::<Vec<_>>().join("; ")
        ))?;
        tokio::fs::write(stage.join("ferrum-server.lock"), lock_text).await?;
        tokio::fs::write(stage.join("eula.txt"), "eula=false\n").await?;
        #[cfg(unix)]
        {
            tokio::fs::write(stage.join("start.sh"), "#!/usr/bin/env sh\ncd \"$(dirname \"$0\")\"\nexec sh ./run.sh nogui\n").await?;
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(stage.join("start.sh"), fs::Permissions::from_mode(0o755))?;
        }
        #[cfg(windows)]
        tokio::fs::write(stage.join("start.bat"), "@echo off\r\ncall run.bat nogui\r\npause\r\n").await?;
        let lock = fs::read_to_string(stage.join("ferrum-server.lock"))?;
        let parsed = crate::fme::Lockfile::parse(&lock).map_err(|issues| anyhow::anyhow!(
            "server lock verification failed: {}", issues.into_iter().map(|issue| issue.message).collect::<Vec<_>>().join("; ")
        ))?;
        let issues = parsed.verify_files(&stage);
        if !issues.is_empty() {
            bail!("server files failed lock verification: {}", issues.into_iter().map(|issue| issue.message).collect::<Vec<_>>().join("; "));
        }
        Ok((parsed.entries.len(), excluded))
    }.await;

    match result {
        Ok((installed, excluded_count)) => {
            fs::rename(&stage, &destination).context("publishing completed FME server directory")?;
            Ok((destination, installed, excluded_count))
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&stage);
            Err(error)
        }
    }
}
