use futures_util::{stream, StreamExt};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{path::{Component, Path, PathBuf}, sync::Arc};
use tokio::fs;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const MAX_DOWNLOAD: usize = 512 * 1024 * 1024;

pub async fn install_vanilla(game_dir: &Path, version: &str, version_id: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/0.1.0")
        .build().map_err(|e| format!("could not create download client: {e}"))?;
    let manifest: Value = client.get(MANIFEST_URL).send().await
        .map_err(|e| format!("could not fetch Minecraft version manifest: {e}"))?
        .error_for_status().map_err(|e| format!("Minecraft version manifest request failed: {e}"))?
        .json().await.map_err(|e| format!("invalid Minecraft version manifest: {e}"))?;
    let version_entry = manifest.get("versions").and_then(Value::as_array)
        .and_then(|items| items.iter().find(|item| item.get("id").and_then(Value::as_str) == Some(version)))
        .ok_or_else(|| format!("Minecraft version {version} was not found in Mojang's version manifest"))?;
    let metadata_url = version_entry.get("url").and_then(Value::as_str)
        .ok_or_else(|| "version manifest entry has no metadata URL".to_owned())?;
    let version_json: Value = client.get(metadata_url).send().await
        .map_err(|e| format!("could not fetch Minecraft version metadata: {e}"))?
        .error_for_status().map_err(|e| format!("Minecraft version metadata request failed: {e}"))?
        .json().await.map_err(|e| format!("invalid Minecraft version metadata: {e}"))?;

    fs::create_dir_all(game_dir).await.map_err(|e| format!("could not create game directory: {e}"))?;
    let versions_dir = game_dir.join("versions").join(version_id);
    fs::create_dir_all(&versions_dir).await.map_err(|e| format!("could not create version directory: {e}"))?;
    let metadata_path = versions_dir.join(format!("{version_id}.json"));
    fs::write(&metadata_path, serde_json::to_vec_pretty(&version_json).map_err(|e| e.to_string())?)
        .await.map_err(|e| format!("could not save version metadata: {e}"))?;

    let client_download = version_json.get("downloads").and_then(|v| v.get("client"))
        .ok_or_else(|| "this Minecraft version does not provide a client download".to_owned())?;
    let client_url = client_download.get("url").and_then(Value::as_str)
        .ok_or_else(|| "Minecraft client download URL is missing".to_owned())?;
    let client_sha1 = client_download.get("sha1").and_then(Value::as_str);
    let client_path = versions_dir.join(format!("{version_id}.jar"));
    download_verified(&client, client_url, &client_path, client_sha1).await?;

    let libraries_dir = game_dir.join("libraries");
    let mut library_jobs = Vec::new();
    if let Some(libraries) = version_json.get("libraries").and_then(Value::as_array) {
        for library in libraries {
            if !library_allowed(library) { continue; }
            if let Some(artifact) = library.get("downloads").and_then(|v| v.get("artifact")) {
                if let (Some(relative), Some(url)) = (
                    artifact.get("path").and_then(Value::as_str),
                    artifact.get("url").and_then(Value::as_str),
                ) {
                    let relative_path = safe_relative(relative)?;
                    let sha = artifact.get("sha1").and_then(Value::as_str).map(str::to_owned);
                    library_jobs.push((url.to_owned(), libraries_dir.join(relative_path), sha));
                }
            }
            let os_name = if cfg!(target_os = "windows") { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" };
            let arch_bits = if cfg!(target_pointer_width = "64") { "64" } else { "32" };
            if let Some(native_key) = library.get("natives").and_then(|v| v.get(os_name)).and_then(Value::as_str) {
                let classifier_key = native_key.replace("${arch}", arch_bits);
                if let Some(classifier) = library.get("downloads").and_then(|v| v.get("classifiers")).and_then(|v| v.get(&classifier_key)) {
                    let Some(relative) = classifier.get("path").and_then(Value::as_str) else { continue; };
                    let relative_path = safe_relative(relative)?;
                    let Some(url) = classifier.get("url").and_then(Value::as_str) else { continue; };
                    let sha = classifier.get("sha1").and_then(Value::as_str).map(str::to_owned);
                    library_jobs.push((url.to_owned(), libraries_dir.join(relative_path), sha));
                }
            }
        }
    }
    download_many(client.clone(), library_jobs).await?;

    if let Some(asset_index) = version_json.get("assetIndex") {
        let index_id = asset_index.get("id").and_then(Value::as_str)
            .ok_or_else(|| "asset index ID is missing".to_owned())?;
        let index_url = asset_index.get("url").and_then(Value::as_str)
            .ok_or_else(|| "asset index URL is missing".to_owned())?;
        let index_sha = asset_index.get("sha1").and_then(Value::as_str);
        let assets_dir = game_dir.join("assets");
        let indexes_dir = assets_dir.join("indexes");
        fs::create_dir_all(&indexes_dir).await.map_err(|e| format!("could not create asset index directory: {e}"))?;
        let index_path = indexes_dir.join(format!("{index_id}.json"));
        download_verified(&client, index_url, &index_path, index_sha).await?;
        let index_bytes = fs::read(&index_path).await.map_err(|e| format!("could not read downloaded asset index: {e}"))?;
        let index: Value = serde_json::from_slice(&index_bytes).map_err(|e| format!("invalid asset index: {e}"))?;
        let objects = index.get("objects").and_then(Value::as_object)
            .ok_or_else(|| "asset index contains no objects map".to_owned())?;
        let mut jobs = Vec::with_capacity(objects.len());
        for object in objects.values() {
            let hash = object.get("hash").and_then(Value::as_str)
                .ok_or_else(|| "asset entry is missing its hash".to_owned())?;
            if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("asset index contains an invalid SHA-1 hash".into());
            }
            let relative = format!("{}/{}", &hash[..2], hash);
            jobs.push((
                format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash),
                assets_dir.join("objects").join(relative),
                Some(hash.to_owned()),
            ));
        }
        download_many(client.clone(), jobs).await?;
    }
    Ok(())
}

fn safe_relative(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if path.as_os_str().is_empty() || value.contains('\\') || value.contains(':') || path.components().any(|part| !matches!(part, Component::Normal(_))) {
        return Err("download metadata contains an unsafe relative path".into());
    }
    Ok(path.to_path_buf())
}

fn library_allowed(library: &Value) -> bool {
    let Some(rules) = library.get("rules").and_then(Value::as_array) else { return true; };
    let os = if cfg!(target_os = "windows") { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" };
    let arch = if cfg!(target_arch = "x86_64") { "x86_64" } else if cfg!(target_arch = "aarch64") { "aarch64" } else { std::env::consts::ARCH };
    let mut allowed = false;
    for rule in rules {
        let os_matches = rule.get("os").is_none_or(|value| {
            value.get("name").and_then(Value::as_str).is_none_or(|name| name == os)
                && value.get("arch").and_then(Value::as_str).is_none_or(|pattern| {
                    if pattern == "x86" { arch == "x86" } else { pattern == arch }
                })
        });
        if os_matches {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

async fn download_many(client: reqwest::Client, jobs: Vec<(String, PathBuf, Option<String>)>) -> Result<(), String> {
    let client = Arc::new(client);
    let results = stream::iter(jobs.into_iter().map(|(url, path, sha)| {
        let client = Arc::clone(&client);
        async move { download_verified(&client, &url, &path, sha.as_deref()).await }
    })).buffer_unordered(12).collect::<Vec<_>>().await;
    for result in results { result?; }
    Ok(())
}

async fn download_verified(client: &reqwest::Client, url: &str, path: &Path, expected_sha1: Option<&str>) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Minecraft download metadata must use HTTPS URLs".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await.map_err(|e| format!("could not create download directory: {e}"))?;
    }
    let response = client.get(url).send().await.map_err(|e| format!("download failed: {e}"))?
        .error_for_status().map_err(|e| format!("download request failed: {e}"))?;
    if response.content_length().is_some_and(|size| size > MAX_DOWNLOAD as u64) {
        return Err(format!("download exceeds the {MAX_DOWNLOAD} byte safety limit: {url}"));
    }
    let bytes = response.bytes().await.map_err(|e| format!("could not read download: {e}"))?;
    if bytes.len() > MAX_DOWNLOAD { return Err(format!("download exceeds the {MAX_DOWNLOAD} byte safety limit: {url}")); }
    if let Some(expected) = expected_sha1 {
        let actual = format!("{:x}", Sha1::digest(&bytes));
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!("SHA-1 verification failed for {url}"));
        }
    }
    let temporary = path.with_extension(format!("download-{}", std::process::id()));
    fs::write(&temporary, &bytes).await.map_err(|e| format!("could not write downloaded file: {e}"))?;
    if let Err(error) = fs::rename(&temporary, path).await {
        let _ = fs::remove_file(&temporary).await;
        return Err(format!("could not publish downloaded file: {error}"));
    }
    Ok(())
}
