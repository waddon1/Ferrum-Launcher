//! Module-owned port of the original launcher's Fabric, Quilt, Forge and NeoForge installers.
//! Loader profiles and installer output are written into the instance's own .minecraft directory.

use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{
    collections::HashSet,
    path::{Component, Path, PathBuf},
};
use tokio::{fs, process::Command};




fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        || id == "." || id == ".."
    {
        return Err("loader returned an unsafe version ID".into());
    }
    Ok(())
}

fn safe_relative(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty() || value.contains('\\') || value.contains(':')
        || path.components().any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("loader metadata contains an unsafe relative path".into());
    }
    Ok(path.to_path_buf())
}

fn maven_path(coordinate: &str) -> Result<String, String> {
    let parts: Vec<&str> = coordinate.split(':').collect();
    if !(3..=4).contains(&parts.len()) || parts.iter().any(|part| part.is_empty()) {
        return Err(format!("invalid Maven coordinate: {coordinate}"));
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let classifier = parts.get(3).map(|value| format!("-{value}")).unwrap_or_default();
    // Group IDs are path segments; artifact, version and classifier are
    // individual Maven components. '+' is valid in versions (for example,
    // Fabric's sponge-mixin version) but path separators and dot traversal
    // components must remain rejected.
    let valid_component = |value: &str| {
        !value.is_empty()
            && value.split('.').all(|segment| !segment.is_empty())
            && value.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+')
            })
    };
    if !group.split('.').all(|part| {
        !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    }) || !valid_component(artifact)
        || !valid_component(version)
        || parts.get(3).is_some_and(|classifier| !valid_component(classifier))
    {
        return Err(format!("unsafe Maven coordinate: {coordinate}"));
    }
    Ok(format!("{}/{}/{}/{artifact}-{version}{classifier}.jar",
        group.replace('.', "/"), artifact, version))
}

async fn download_libraries(
    client: &reqwest::Client,
    jobs: Vec<(String, PathBuf, Option<String>)>,
) -> Result<(), String> {
    for (url, path, expected_sha1) in jobs {
        if !url.starts_with("https://") {
            return Err("loader library URLs must use HTTPS".into());
        }
        if let Some(expected) = expected_sha1.as_deref() {
            if let Ok(bytes) = fs::read(&path).await {
                let actual = Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
                if actual.eq_ignore_ascii_case(expected) { continue; }
            }
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
        }
        let response = client.get(&url).send().await
            .map_err(|e| format!("loader library download failed: {e}"))?
            .error_for_status().map_err(|e| format!("loader library request failed: {e}"))?;
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() > 512 * 1024 * 1024 {
            return Err(format!("loader library exceeds 512 MiB: {}", path.display()));
        }
        if let Some(expected) = expected_sha1 {
            let actual = Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
            if !actual.eq_ignore_ascii_case(&expected) {
                return Err(format!("loader library SHA-1 verification failed: {}", path.display()));
            }
        }
        fs::write(&path, &bytes).await.map_err(|e| format!("could not save loader library: {e}"))?;
    }
    Ok(())
}

async fn version_ids(directory: &Path) -> Result<HashSet<String>, String> {
    let mut ids = HashSet::new();
    let mut entries = match fs::read_dir(directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(ids),
        Err(error) => return Err(format!("could not read loader versions directory: {error}")),
    };
    while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
        if entry.file_type().await.map_err(|e| e.to_string())?.is_dir() {
            if let Some(id) = entry.file_name().to_str() {
                ids.insert(id.to_owned());
            }
        }
    }
    Ok(ids)
}

/// Port of the original launcher's compatible loader-version discovery.
pub async fn available_versions(loader: &str, minecraft_version: &str) -> Result<Vec<String>, String> {
    if minecraft_version.is_empty() || minecraft_version.len() > 32
        || !minecraft_version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        return Err("invalid Minecraft version".into());
    }
    let (url, prefix, json_api) = match loader {
        "fabric" => (format!("https://meta.fabricmc.net/v2/versions/loader/{minecraft_version}"), String::new(), true),
        "quilt" => (format!("https://meta.quiltmc.org/v3/versions/loader/{minecraft_version}"), String::new(), true),
        "forge" => ("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml".to_owned(), format!("{minecraft_version}-"), false),
        "neoforge" if minecraft_version == "1.20.1" =>
            ("https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml".to_owned(), format!("{minecraft_version}-"), false),
        "neoforge" => {
            let parts: Vec<&str> = minecraft_version.split('.').collect();
            if parts.len() < 3 || parts[0] != "1" {
                return Err(format!("unsupported Minecraft version format for NeoForge: {minecraft_version}"));
            }
            let prefix = format!("{}.{}.", parts[1], parts[2]);
            ("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml".to_owned(), prefix, false)
        }
        "vanilla" => return Ok(Vec::new()),
        other => return Err(format!("unsupported loader: {other}")),
    };
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/0.1.2").build()
        .map_err(|e| format!("could not create loader metadata client: {e}"))?;
    let response = client.get(&url).send().await
        .map_err(|e| format!("could not retrieve {loader} versions: {e}"))?
        .error_for_status().map_err(|e| format!("{loader} version lookup failed: {e}"))?;
    let mut versions: Vec<String> = if json_api {
        let value: Value = response.json().await.map_err(|e| format!("invalid {loader} version metadata: {e}"))?;
        value.as_array().into_iter().flatten()
            .filter_map(|entry| entry.get("loader")?.get("version")?.as_str().map(str::to_owned))
            .collect()
    } else {
        let xml = response.text().await.map_err(|e| format!("could not read {loader} Maven metadata: {e}"))?;
        xml.split("<version>").skip(1)
            .filter_map(|part| part.split("</version>").next())
            .filter_map(|version| version.strip_prefix(&prefix).map(str::to_owned))
            .filter(|version| !version.is_empty() && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
            .collect()
    };
    let mut seen = HashSet::new();
    versions.retain(|version| !version.is_empty() && seen.insert(version.clone()));
    if !json_api { versions.reverse(); }
    Ok(versions)
}

pub async fn install_loader(
    game_dir: &Path,
    loader: &str,
    loader_version: Option<&str>,
    minecraft_version: &str,
) -> Result<String, String> {
    match loader {
        "vanilla" => Ok(minecraft_version.to_owned()),
        "fabric" | "quilt" => {
            let version = loader_version.ok_or_else(|| format!("{loader} version is required"))?;
            install_profile_loader(game_dir, loader, version, minecraft_version).await
        }
        "forge" | "neoforge" => {
            let version = loader_version.ok_or_else(|| format!("{loader} version is required"))?;
            install_java_loader(game_dir, loader, version, minecraft_version).await
        }
        other => Err(format!("unsupported Minecraft loader: {other}")),
    }
}

async fn install_profile_loader(
    game_dir: &Path,
    loader: &str,
    loader_version: &str,
    minecraft_version: &str,
) -> Result<String, String> {
    let url = match loader {
        "fabric" => format!("https://meta.fabricmc.net/v2/versions/loader/{minecraft_version}/{loader_version}/profile/json"),
        "quilt" => format!("https://meta.quiltmc.org/v3/versions/loader/{minecraft_version}/{loader_version}/profile/json"),
        _ => return Err("unsupported profile loader".into()),
    };
    let client = reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/0.1.0")
        .build()
        .map_err(|e| format!("could not create loader download client: {e}"))?;
    let response = client.get(&url).send().await
        .map_err(|e| format!("could not download {loader} profile: {e}"))?
        .error_for_status()
        .map_err(|e| format!("{loader} profile request failed: {e}"))?;
    let profile: Value = response.json().await
        .map_err(|e| format!("invalid {loader} profile: {e}"))?;
    let id = profile.get("id").and_then(Value::as_str)
        .ok_or_else(|| format!("{loader} profile has no version ID"))?;
    validate_id(id)?;
    if profile.get("inheritsFrom").and_then(Value::as_str) != Some(minecraft_version) {
        return Err(format!("{loader} profile does not inherit from Minecraft {minecraft_version}"));
    }

    let versions = game_dir.join("versions");
    let version_dir = versions.join(id);
    fs::create_dir_all(&version_dir).await
        .map_err(|e| format!("could not create {loader} version directory: {e}"))?;
    let json_path = version_dir.join(format!("{id}.json"));
    fs::write(&json_path, serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?)
        .await.map_err(|e| format!("could not save {loader} profile: {e}"))?;

    let libraries = profile.get("libraries").and_then(Value::as_array)
        .ok_or_else(|| format!("{loader} profile contains no libraries list"))?;
    let mut jobs = Vec::new();
    for library in libraries {
        let name = library.get("name").and_then(Value::as_str)
            .ok_or_else(|| format!("{loader} profile contains a library without a Maven coordinate"))?;
        let relative = library.get("downloads").and_then(|v| v.get("artifact"))
            .and_then(|v| v.get("path")).and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or(maven_path(name)?);
        let relative = safe_relative(&relative)?;
        let artifact = library.get("downloads").and_then(|v| v.get("artifact"));
        let default_maven = if loader == "quilt" {
            "https://maven.quiltmc.org/repository/release/"
        } else {
            "https://maven.fabricmc.net/"
        };
        let base = library.get("url").and_then(Value::as_str).unwrap_or(default_maven);
        let url = artifact.and_then(|v| v.get("url")).and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{}{}", base.trim_end_matches('/').to_owned() + "/", relative.to_string_lossy()));
        let sha1 = artifact.and_then(|v| v.get("sha1")).and_then(Value::as_str).map(str::to_owned);
        jobs.push((url, game_dir.join("libraries").join(relative), sha1));
    }
    download_libraries(&client, jobs).await?;
    Ok(id.to_owned())
}

async fn install_java_loader(
    game_dir: &Path,
    loader: &str,
    loader_version: &str,
    minecraft_version: &str,
) -> Result<String, String> {
    let full = format!("{minecraft_version}-{loader_version}");
    let url = match loader {
        "forge" => format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"),
        "neoforge" if minecraft_version == "1.20.1" =>
            format!("https://maven.neoforged.net/releases/net/neoforged/forge/{full}/forge-{full}-installer.jar"),
        "neoforge" => format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"),
        _ => return Err("unsupported Java-based loader".into()),
    };
    let client = reqwest::Client::builder()
        .user_agent("Ferrum-Launcher/0.1.0")
        .build().map_err(|e| e.to_string())?;
    let bytes = client.get(&url).send().await
        .map_err(|e| format!("could not download {loader} installer: {e}"))?
        .error_for_status().map_err(|e| format!("{loader} installer request failed: {e}"))?
        .bytes().await.map_err(|e| format!("could not read {loader} installer: {e}"))?;
    if bytes.is_empty() || bytes.len() > 512 * 1024 * 1024 {
        return Err(format!("{loader} installer archive is empty or too large"));
    }
    let installer_dir = game_dir.join("installers");
    fs::create_dir_all(&installer_dir).await.map_err(|e| e.to_string())?;
    let installer = installer_dir.join(format!("{loader}-{minecraft_version}-{loader_version}.jar"));
    fs::write(&installer, &bytes).await.map_err(|e| format!("could not save {loader} installer: {e}"))?;

    let java = find_managed_java(game_dir, minecraft_version).await?;
    fs::create_dir_all(game_dir).await.map_err(|e| e.to_string())?;
    let profiles = game_dir.join("launcher_profiles.json");
    if fs::metadata(&profiles).await.is_err() {
        fs::write(&profiles, br#"{"profiles":{}}"#).await
            .map_err(|e| format!("could not create launcher_profiles.json for {loader}: {e}"))?;
    }
    let versions_dir = game_dir.join("versions");
    let before = version_ids(&versions_dir).await?;
    // Never inherit the module process stdout: it is the line-delimited JSON
    // RPC channel used by Ferrum Core. Forge/NeoForge installers write progress
    // and log paths to stdout, which otherwise corrupts the next RPC response.
    let output = Command::new(&java)
        .arg("-jar")
        .arg(&installer)
        .arg("--installClient")
        .arg(game_dir)
        .current_dir(game_dir)
        .output().await
        .map_err(|e| format!("could not start {loader} installer using {}: {e}", java.display()))?;
    let log_dir = game_dir.join("logs");
    fs::create_dir_all(&log_dir).await
        .map_err(|e| format!("could not create loader installer log directory: {e}"))?;
    let mut log = output.stdout;
    if !output.stderr.is_empty() {
        log.extend_from_slice(b"\n--- installer stderr ---\n");
        log.extend_from_slice(&output.stderr);
    }
    fs::write(log_dir.join(format!("ferrum-{loader}-installer.log")), &log).await
        .map_err(|e| format!("could not save {loader} installer log: {e}"))?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&log);
        let tail = details.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        return Err(format!("{loader} installer exited with {}. Installer log: {}\n{}",
            output.status, log_dir.join(format!("ferrum-{loader}-installer.log")).display(), tail));
    }
    let after = version_ids(&versions_dir).await?;
    if let Some(id) = after.difference(&before).find(|id| id.contains(loader_version)) {
        return Ok((*id).clone());
    }
    after.into_iter()
        .find(|id| id.contains(loader_version) && id.to_lowercase().contains(loader))
        .ok_or_else(|| format!("the {loader} installer completed but its launch profile could not be found"))
}



#[derive(serde::Deserialize)]
struct AdoptiumAsset {
    binary: AdoptiumBinary,
}
#[derive(serde::Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}
#[derive(serde::Deserialize)]
struct AdoptiumPackage {
    link: String,
    checksum: String,
}

/// Port of the original launcher's managed Temurin JRE resolver.
/// The runtime is cached under the Minecraft module data root.
async fn resolve_managed_java(runtime_root: &Path, feature: u32) -> Result<PathBuf, String> {
    let directory = runtime_root.join(format!("java-{feature}"));
    if let Some(java) = find_java(&directory, 0) {
        return Ok(java);
    }
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        other => return Err(format!("managed Java is unavailable for architecture {other}")),
    };
    let (os, archive) = if cfg!(target_os = "windows") {
        ("windows", "zip")
    } else if cfg!(target_os = "macos") {
        ("mac", "tar.gz")
    } else {
        ("linux", "tar.gz")
    };
    let url = format!(
        "https://api.adoptium.net/v3/assets/latest/{feature}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    );
    let client = reqwest::Client::builder().user_agent("Ferrum-Launcher/0.1.1").build()
        .map_err(|e| format!("could not create Java runtime client: {e}"))?;
    let assets: Vec<AdoptiumAsset> = client.get(&url).send().await
        .map_err(|e| format!("could not look up Java {feature}: {e}"))?
        .error_for_status().map_err(|e| format!("Java {feature} lookup failed: {e}"))?
        .json().await.map_err(|e| format!("invalid Java {feature} metadata: {e}"))?;
    let package = assets.into_iter().next()
        .ok_or_else(|| format!("no Java {feature} runtime is available for this platform"))?.binary.package;
    let host_ok = reqwest::Url::parse(&package.link).ok().and_then(|u| {
        u.host_str().map(|h| h == "github.com" || h == "adoptium.net" || h.ends_with(".adoptium.net"))
    }).unwrap_or(false);
    if !host_ok { return Err("refusing Java runtime download from an unexpected host".into()); }
    let bytes = client.get(&package.link).send().await
        .map_err(|e| format!("could not download Java {feature}: {e}"))?
        .error_for_status().map_err(|e| format!("Java download failed: {e}"))?
        .bytes().await.map_err(|e| format!("could not read Java archive: {e}"))?;
    if bytes.is_empty() || bytes.len() > 512 * 1024 * 1024 {
        return Err("Java runtime archive is empty or exceeds 512 MiB".into());
    }
    let digest = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if !digest.eq_ignore_ascii_case(&package.checksum) {
        return Err("Java runtime SHA-256 verification failed".into());
    }
    fs::create_dir_all(&directory).await.map_err(|e| format!("could not create runtime directory: {e}"))?;
    if archive == "zip" {
        let directory_clone = directory.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let cursor = std::io::Cursor::new(bytes);
            let mut zip = zip::ZipArchive::new(cursor).map_err(|e| format!("invalid Java ZIP: {e}"))?;
            for index in 0..zip.len() {
                let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
                let Some(relative) = entry.enclosed_name().map(|p| p.to_owned()) else { continue; };
                let destination = directory_clone.join(relative);
                if entry.is_dir() {
                    std::fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
                } else {
                    if let Some(parent) = destination.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
                    let mut output = std::fs::File::create(&destination).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }).await.map_err(|e| format!("Java ZIP extraction task failed: {e}"))??;
    } else {
        let directory_clone = directory.clone();
        tokio::task::spawn_blocking(move || {
            let decoder = flate2::read::GzDecoder::new(std::io::Cursor::new(bytes));
            tar::Archive::new(decoder).unpack(&directory_clone)
                .map_err(|e| format!("could not extract Java runtime: {e}"))
        }).await.map_err(|e| format!("Java extraction task failed: {e}"))??;
    }
    find_java(&directory, 0).ok_or_else(|| "Java binary not found after runtime installation".into())
}

async fn find_managed_java(game_dir: &Path, minecraft_version: &str) -> Result<PathBuf, String> {
    let feature = java_feature_for_minecraft(minecraft_version);
    let runtime_root = game_dir.ancestors().nth(3)
        .ok_or_else(|| "could not resolve Minecraft module data root for managed Java".to_owned())?
        .join("runtimes");
    if let Ok(java) = resolve_managed_java(&runtime_root, feature).await {
        return Ok(java);
    }
    let executable = if cfg!(target_os = "windows") { "java.exe" } else { "java" };
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let candidate = PathBuf::from(home).join("bin").join(executable);
        if candidate.is_file() { return Ok(candidate); }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join(executable);
            if candidate.is_file() { return Ok(candidate); }
        }
    }
    Err(format!("could not install managed Java {feature} and no system Java was found"))
}

fn find_java(directory: &Path, depth: u32) -> Option<PathBuf> {
    if depth > 5 || !directory.is_dir() { return None; }
    let executable = if cfg!(target_os = "windows") { "java.exe" } else { "java" };
    let candidate = directory.join("bin").join(executable);
    if candidate.is_file() { return Some(candidate); }
    for entry in std::fs::read_dir(directory).ok()? {
        let entry = entry.ok()?;
        if entry.file_type().ok()?.is_dir() {
            if let Some(found) = find_java(&entry.path(), depth + 1) { return Some(found); }
        }
    }
    None
}

fn java_feature_for_minecraft(version: &str) -> u32 {
    let mut parts = version.split('.').filter_map(|part| part.parse::<u32>().ok());
    let first = parts.next().unwrap_or(1);
    let second = parts.next().unwrap_or(0);
    let third = parts.next().unwrap_or(0);
    if first >= 26 { 25 }
    else if first > 1 || second > 20 || (second == 20 && third >= 5) { 21 }
    else if second >= 18 { 17 }
    else if second == 17 { 16 }
    else { 8 }
}


/// Resolve or install the managed Java runtime needed by a dedicated server.
pub async fn managed_java_for_minecraft(runtime_root: &Path, minecraft_version: &str) -> Result<PathBuf, String> {
    if minecraft_version.is_empty() || minecraft_version.len() > 32
        || !minecraft_version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err("invalid Minecraft version for Java runtime selection".into());
    }
    resolve_managed_java(runtime_root, java_feature_for_minecraft(minecraft_version)).await
}

#[cfg(test)]
mod tests {
    use super::{maven_path, safe_relative};

    #[test]
    fn converts_maven_coordinates_to_artifact_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.10").unwrap(),
            "net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-linux").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar"
        );
        assert_eq!(
            maven_path("net.fabricmc:sponge-mixin:0.17.5+mixin.0.8.7").unwrap(),
            "net/fabricmc/sponge-mixin/0.17.5+mixin.0.8.7/sponge-mixin-0.17.5+mixin.0.8.7.jar"
        );
        assert_eq!(
            maven_path("net.fabricmc:intermediary:1.21.1+build.3").unwrap(),
            "net/fabricmc/intermediary/1.21.1+build.3/intermediary-1.21.1+build.3.jar"
        );
    }

    #[test]
    fn rejects_unsafe_maven_coordinates() {
        for coordinate in [
            "net.fabricmc:artifact:../outside",
            "net.fabricmc:../artifact:1.0",
            "net.fabricmc:artifact:1.0:../classifier",
            "net..fabricmc:artifact:1.0",
            "net.fabricmc:artifact:1..0",
            "net.fabricmc:artifact:1.0/../../outside",
            "net.fabricmc:artifact:1.0\\\\outside",
        ] {
            assert!(maven_path(coordinate).is_err(), "accepted {coordinate:?}");
        }
    }

    #[test]
    fn selects_java_runtime_for_minecraft_generation() {
        assert_eq!(super::java_feature_for_minecraft("1.16.5"), 8);
        assert_eq!(super::java_feature_for_minecraft("1.17.1"), 16);
        assert_eq!(super::java_feature_for_minecraft("1.20.4"), 17);
        assert_eq!(super::java_feature_for_minecraft("1.20.5"), 21);
        assert_eq!(super::java_feature_for_minecraft("1.21.4"), 21);
        assert_eq!(super::java_feature_for_minecraft("26.4"), 25);
    }

    #[test]
    fn rejects_unsafe_library_paths() {
        assert!(safe_relative("../outside.jar").is_err());
        assert!(safe_relative("/absolute.jar").is_err());
        assert!(safe_relative("C:/outside.jar").is_err());
        assert!(safe_relative("group/library/1.0/library-1.0.jar").is_ok());
    }
}
