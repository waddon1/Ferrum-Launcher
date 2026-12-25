//! Core-owned Nexus file downloads.
//!
//! Nexus API credentials and signed CDN URLs remain inside this process.
//! Modules receive only the completed archive path, byte count and digest.

use anyhow::{bail, Context, Result};
use reqwest::{header::LOCATION, redirect::Policy, Client};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    net::IpAddr,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::{fs as async_fs, io::AsyncWriteExt};

const MASS_EFFECT_MODULE_ID: &str = "io.github.waddon1.mass-effect";
const MASS_EFFECT_GAME_DOMAIN: &str = "masseffectlegendaryedition";
const MASS_EFFECT_LMP_MOD_ID: u64 = 2009;
const MAX_DOWNLOAD_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const EXPECTED_SIZE_TOLERANCE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn ensure_child_directory(parent: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.chars().any(char::is_control)
    {
        bail!("invalid module download directory component");
    }

    let parent = parent.canonicalize()
        .with_context(|| format!("cannot resolve module data parent {}", parent.display()))?;
    let child = parent.join(name);
    match std::fs::symlink_metadata(&child) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            bail!("refusing a symbolic link or non-directory in the Nexus download path");
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&child)
                .with_context(|| format!("cannot create module download directory {}", child.display()))?;
        }
        Err(error) => return Err(error).context("cannot inspect module download directory"),
    }

    let canonical = child.canonicalize()
        .with_context(|| format!("cannot resolve module download directory {}", child.display()))?;
    if canonical.parent() != Some(parent.as_path()) {
        bail!("module download directory resolves outside its approved parent");
    }
    Ok(canonical)
}

fn module_download_directory(data_root: &Path, module_id: &str) -> Result<PathBuf> {
    if module_id != MASS_EFFECT_MODULE_ID {
        bail!("Nexus archive downloads are only enabled for the Mass Effect module");
    }

    let data_root = data_root.canonicalize()
        .context("cannot resolve Ferrum's data root")?;
    let modules_root = data_root.join("modules");
    let modules_metadata = std::fs::symlink_metadata(&modules_root)
        .context("Mass Effect module installation directory does not exist")?;
    if modules_metadata.file_type().is_symlink() || !modules_metadata.is_dir() {
        bail!("Ferrum modules directory is not a real directory");
    }
    let modules_root = modules_root.canonicalize()?;
    if modules_root.parent() != Some(data_root.as_path()) {
        bail!("Ferrum modules directory resolves outside the data root");
    }

    let module_root = ensure_child_directory(&modules_root, module_id)?;
    let data_dir = ensure_child_directory(&module_root, "data")?;
    let download_root = ensure_child_directory(&data_dir, "nexus-downloads")?;
    let game_dir = ensure_child_directory(&download_root, MASS_EFFECT_GAME_DOMAIN)?;
    ensure_child_directory(&game_dir, &MASS_EFFECT_LMP_MOD_ID.to_string())
}

fn safe_archive_filename(raw: &str, file_id: u64) -> Result<String> {
    if raw.trim().is_empty()
        || raw.len() > 240
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains(':')
        || raw.chars().any(char::is_control)
    {
        bail!("Nexus returned an invalid archive filename");
    }

    let path = Path::new(raw);
    let extension = path.extension().and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .context("Nexus file entry does not have an archive extension")?;
    if !matches!(extension.as_str(), "zip" | "7z") {
        bail!("the selected Nexus file is not a supported ZIP or 7z archive");
    }

    let stem = path.file_stem().and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .context("Nexus archive filename has no valid base name")?;
    let mut safe_stem = String::with_capacity(stem.len().min(160));
    for character in stem.chars().take(160) {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ' ' | '(' | ')') {
            safe_stem.push(character);
        } else {
            safe_stem.push('_');
        }
    }
    let safe_stem = safe_stem.trim_matches([' ', '.']);
    if safe_stem.is_empty() || safe_stem == "." || safe_stem == ".." {
        bail!("Nexus archive filename cannot be represented safely");
    }

    Ok(format!("{file_id}-{safe_stem}.{extension}"))
}

fn validate_signed_download_url(raw: &str) -> Result<reqwest::Url> {
    if raw.len() > 16 * 1024 || raw.chars().any(char::is_control) {
        bail!("Nexus returned an invalid file mirror URL");
    }
    let url = reqwest::Url::parse(raw).context("Nexus returned an invalid file mirror URL")?;
    let host = url.host_str().context("Nexus mirror URL has no host")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|port| port != 443)
        || host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.parse::<IpAddr>().is_ok()
    {
        bail!("Nexus returned a mirror URL that is not an approved public HTTPS destination");
    }
    Ok(url)
}

fn download_client() -> Result<Client> {
    Client::builder()
        .user_agent(concat!("FerrumLauncher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(30 * 60))
        // The CDN receives no Nexus API key. Redirects are validated and followed
        // manually so every hop must remain on a public HTTPS destination.
        .redirect(Policy::none())
        .build()
        .context("could not initialise the Nexus file download client")
}

async fn download_mirror_to_temp(
    client: &Client,
    raw_url: &str,
    temp_path: &Path,
    expected_size: Option<u64>,
    on_progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<(u64, String)> {
    let mut temp_created = false;
    let result = async {
        let mut url = validate_signed_download_url(raw_url)?;
        let mut response = None;

        for redirect_count in 0..=MAX_REDIRECTS {
            let current = client.get(url.clone()).send().await
                .map_err(|_| anyhow::anyhow!("connection to the Nexus file mirror failed"))?;
            if current.status().is_redirection() {
                if redirect_count == MAX_REDIRECTS {
                    bail!("Nexus file mirror exceeded the redirect limit");
                }
                let location = current.headers().get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .context("Nexus file mirror returned an invalid redirect")?;
                let next = url.join(location)
                    .context("Nexus file mirror returned an invalid redirect target")?;
                url = validate_signed_download_url(next.as_str())?;
                continue;
            }
            if !current.status().is_success() {
                bail!("Nexus file mirror returned HTTP {}", current.status().as_u16());
            }
            response = Some(current);
            break;
        }

        let mut response = response.context("Nexus file mirror did not return a file response")?;
        if response.content_length().is_some_and(|length| length > MAX_DOWNLOAD_BYTES) {
            bail!("Nexus archive exceeds Ferrum's 8 GiB download limit");
        }
        if let (Some(expected), Some(length)) = (expected_size, response.content_length()) {
            let allowed = expected.saturating_add(EXPECTED_SIZE_TOLERANCE_BYTES);
            if length > allowed {
                bail!("Nexus file mirror size is larger than the selected file metadata");
            }
        }

        let mut file = async_fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temp_path)
            .await
            .context("could not create the temporary Nexus archive file")?;
        temp_created = true;
        let total_bytes = response.content_length();
        let mut hasher = Sha256::new();
        let mut bytes_written = 0u64;

        while let Some(chunk) = response.chunk().await
            .context("reading the Nexus file mirror response")?
        {
            bytes_written = bytes_written.saturating_add(chunk.len() as u64);
            if bytes_written > MAX_DOWNLOAD_BYTES {
                bail!("Nexus archive exceeds Ferrum's 8 GiB download limit");
            }
            if let Some(expected) = expected_size {
                if bytes_written > expected.saturating_add(EXPECTED_SIZE_TOLERANCE_BYTES) {
                    bail!("Nexus archive is larger than the selected file metadata");
                }
            }
            hasher.update(&chunk);
            file.write_all(&chunk).await
                .context("writing the temporary Nexus archive")?;
            on_progress(bytes_written, total_bytes);
        }

        file.flush().await.context("flushing the downloaded Nexus archive")?;
        file.sync_all().await.context("syncing the downloaded Nexus archive")?;
        drop(file);

        if bytes_written == 0 {
            bail!("Nexus returned an empty archive");
        }
        if let Some(expected) = expected_size {
            if bytes_written.abs_diff(expected) > EXPECTED_SIZE_TOLERANCE_BYTES {
                bail!(
                    "downloaded archive size ({bytes_written} bytes) does not match Nexus metadata ({expected} bytes)"
                );
            }
        }

        let digest = hasher.finalize();
        let sha256 = digest.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Ok::<(u64, String), anyhow::Error>((bytes_written, sha256))
    }.await;

    if result.is_err() && temp_created {
        let _ = async_fs::remove_file(temp_path).await;
    }
    result
}

/// Download one explicitly selected Mass Effect Legendary Edition file.
/// Signed URLs are consumed inside Core and never included in the result.
pub(crate) async fn download_module_file(
    data_root: &Path,
    module_id: &str,
    params: &Value,
    on_progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<Value> {
    if module_id != MASS_EFFECT_MODULE_ID {
        bail!("Nexus archive downloads are only enabled for the Mass Effect module");
    }

    let game_domain = params.get("game_domain").and_then(Value::as_str)
        .context("select a Nexus game domain")?;
    let mod_id = params.get("mod_id").and_then(Value::as_u64)
        .context("select a numeric Nexus mod ID")?;
    let file_id = params.get("file_id").and_then(Value::as_u64)
        .context("select a numeric Nexus file ID")?;
    let requested_file_name = params.get("file_name").and_then(Value::as_str)
        .context("Nexus file metadata did not include an archive filename")?;
    let nxm_link = params.get("nxm_link").and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty());
    let requested_size = params.get("expected_size").and_then(Value::as_u64)
        .filter(|value| *value > 0);

    if game_domain != MASS_EFFECT_GAME_DOMAIN || mod_id != MASS_EFFECT_LMP_MOD_ID || file_id == 0 {
        bail!("only files belonging to the Project Milan LMP Nexus mod can be downloaded through this action");
    }
    if requested_size.is_some_and(|size| size > MAX_DOWNLOAD_BYTES) {
        bail!("Nexus file metadata exceeds Ferrum's 8 GiB download limit");
    }

    // Do not trust the module's row data as the authority for filename or size.
    // Re-fetch the fixed mod's file catalog in Core and match the exact file ID.
    let catalogue = crate::nexus::mod_files(game_domain, mod_id).await?;
    let files = catalogue.get("files").and_then(Value::as_array)
        .context("Nexus did not return the LMP file catalogue before download")?;
    let selected = files.iter()
        .find(|file| file.get("file_id").and_then(Value::as_u64) == Some(file_id))
        .context("the selected file ID is not present in the current Nexus LMP file catalogue")?;
    let category = selected.get("category_name").and_then(Value::as_str).unwrap_or("");
    if matches!(category.to_ascii_lowercase().as_str(), "deleted" | "archived") {
        bail!("the selected Nexus LMP file is marked {category} and cannot be downloaded through Ferrum");
    }
    let file_name = selected.get("file_name").and_then(Value::as_str)
        .context("Nexus file metadata does not contain the actual archive filename")?;
    if requested_file_name != file_name {
        bail!("the selected archive filename no longer matches the current Nexus file metadata; refresh the file list");
    }
    let expected_size = selected.get("size_in_bytes").and_then(Value::as_u64)
        .filter(|value| *value > 0);
    if let (Some(requested), Some(official)) = (requested_size, expected_size) {
        if requested.abs_diff(official) > EXPECTED_SIZE_TOLERANCE_BYTES {
            bail!("the selected archive size no longer matches Nexus metadata; refresh the file list");
        }
    }
    if expected_size.is_some_and(|size| size > MAX_DOWNLOAD_BYTES) {
        bail!("Nexus file metadata exceeds Ferrum's 8 GiB download limit");
    }

    let filename = safe_archive_filename(file_name, file_id)?;
    let mirrors = crate::nexus::download_urls(game_domain, mod_id, file_id, nxm_link).await?;
    let download_dir = module_download_directory(data_root, module_id)?;
    let destination = download_dir.join(&filename);
    if std::fs::symlink_metadata(&destination).is_ok() {
        bail!(
            "this Nexus file has already been downloaded to {}; remove or rename it before downloading again",
            destination.display()
        );
    }

    let client = download_client()?;
    let mut completed = None;
    for (index, mirror) in mirrors.iter().enumerate() {
        let temp_path = download_dir.join(format!(
            ".{file_id}.{}.{}.{}.tmp",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed),
            index
        ));
        match download_mirror_to_temp(&client, mirror, &temp_path, expected_size, on_progress).await {
            Ok((size, sha256)) => {
                completed = Some((temp_path, size, sha256));
                break;
            }
            Err(_) => {}
        }
    }

    let (temp_path, size, sha256) = completed
        .context("all Nexus file mirrors failed; no archive was published")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(error) = async_fs::set_permissions(
            &temp_path,
            std::fs::Permissions::from_mode(0o600),
        ).await {
            let _ = async_fs::remove_file(&temp_path).await;
            return Err(error).context("could not restrict permissions on the downloaded Nexus archive");
        }
    }

    if let Err(error) = async_fs::hard_link(&temp_path, &destination).await {
        let _ = async_fs::remove_file(&temp_path).await;
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            bail!("the selected Nexus archive already exists in the Mass Effect module data directory");
        }
        return Err(error).context("could not publish the completed Nexus archive");
    }
    let _ = async_fs::remove_file(&temp_path).await;

    Ok(json!({
        "status": "downloaded",
        "game_domain": game_domain,
        "mod_id": mod_id,
        "file_id": file_id,
        "file_name": filename,
        "download_path": destination.display().to_string(),
        "size_bytes": size,
        "sha256": sha256,
        "message": "Nexus archive downloaded and verified against the selected file size metadata. The archive was not installed."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_filename_is_sanitised_and_limited_to_supported_formats() {
        assert_eq!(
            safe_archive_filename("LMP_1.0.36.zip", 14807).unwrap(),
            "14807-LMP_1.0.36.zip"
        );
        assert_eq!(
            safe_archive_filename("Legendary Edition Multiplayer.7z", 14988).unwrap(),
            "14988-Legendary Edition Multiplayer.7z"
        );
        assert!(safe_archive_filename("../outside.zip", 14807).is_err());
        assert!(safe_archive_filename("payload.exe", 14807).is_err());
        assert!(safe_archive_filename("payload.zip\\n", 14807).is_err());
    }

    #[test]
    fn nexus_mirror_urls_must_be_public_https_without_credentials() {
        assert!(validate_signed_download_url(
            "https://cf-files.nexusmods.com/download?id=14807&key=signed"
        ).is_ok());
        assert!(validate_signed_download_url("http://cf-files.nexusmods.com/file.zip").is_err());
        assert!(validate_signed_download_url("https://localhost/file.zip").is_err());
        assert!(validate_signed_download_url("https://127.0.0.1/file.zip").is_err());
        assert!(validate_signed_download_url("https://user:pass@example.com/file.zip").is_err());
        assert!(validate_signed_download_url("https://example.com:444/file.zip").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn module_download_directory_rejects_symlinked_modules_root() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "ferrum-nexus-download-test-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, root.join("modules")).unwrap();
        assert!(module_download_directory(&root, MASS_EFFECT_MODULE_ID).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
