//! Mod loader installation: Fabric / Quilt (profile JSON) and Forge / NeoForge (official installer).

use crate::{events, java, mojang, util};
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::PathBuf;

fn versions_dir() -> PathBuf {
    util::shared().join("versions")
}

fn installed_versions() -> HashSet<String> {
    std::fs::read_dir(versions_dir()).map_or_default(|rd| {
        rd.filter_map(std::result::Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    })
}


/// Return loader versions compatible with the selected Minecraft version.
/// Fabric and Quilt use their metadata APIs; Forge and NeoForge use Maven metadata.
pub async fn available_versions(loader: &str, mc: &str) -> Result<Vec<String>> {
    let (url, prefix, json_api) = match loader {
        "fabric" => (format!("https://meta.fabricmc.net/v2/versions/loader/{mc}"), String::new(), true),
        "quilt" => (format!("https://meta.quiltmc.org/v3/versions/loader/{mc}"), String::new(), true),
        "forge" => ("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml".to_string(), format!("{mc}-"), false),
        "neoforge" => {
            if mc == "1.20.1" {
                ("https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml".to_string(), format!("{mc}-"), false)
            } else {
                let parts: Vec<&str> = mc.split('.').collect();
                if parts.len() < 3 || parts[0] != "1" {
                    bail!("unsupported Minecraft version format for NeoForge: {mc}");
                }
                let prefix = format!("{}.{}.", parts[1], parts[2]);
                ("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml".to_string(), prefix, false)
            }
        }
        "vanilla" => return Ok(Vec::new()),
        other => bail!("unsupported loader: {other}"),
    };
    let response = util::http().get(&url).send().await?.error_for_status()?;
    let mut versions = if json_api {
        let value: serde_json::Value = response.json().await?;
        value.as_array().into_iter().flatten()
            .filter_map(|entry| entry.get("loader")?.get("version")?.as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    } else {
        let xml = response.text().await?;
        xml.split("<version>").skip(1)
            .filter_map(|part| part.split("</version>").next())
            .filter_map(|v| v.strip_prefix(&prefix).map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let mut seen = HashSet::new();
    versions.retain(|v| !v.is_empty() && seen.insert(v.clone()));
    if !json_api { versions.reverse(); }
    Ok(versions)
}

/// Installs the loader and returns the version id to launch.
pub async fn install(loader: &str, loader_version: &str, mc: &str) -> Result<String> {
    match loader {
        "fabric" => {
            profile_json(&format!(
                "https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader_version}/profile/json"
            ))
            .await
        }
        "quilt" => {
            profile_json(&format!(
                "https://meta.quiltmc.org/v3/versions/loader/{mc}/{loader_version}/profile/json"
            ))
            .await
        }
        "forge" => {
            let full = format!("{mc}-{loader_version}");
            let url = format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"
            );
            run_installer(&url, "forge", loader_version, mc).await
        }
        "neoforge" => {
            // NeoForge for 1.20.1 still used the old "forge" artifact naming.
            let url = if mc == "1.20.1" {
                let full = format!("{mc}-{loader_version}");
                format!(
                    "https://maven.neoforged.net/releases/net/neoforged/forge/{full}/forge-{full}-installer.jar"
                )
            } else {
                format!(
                    "https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"
                )
            };
            run_installer(&url, "neoforge", loader_version, mc).await
        }
        other => bail!("unsupported loader: {other}"),
    }
}

async fn profile_json(url: &str) -> Result<String> {
    let text = util::http()
        .get(url)
        .send()
        .await?
        .error_for_status()
        .with_context(|| format!("loader profile not found: {url}"))?
        .text()
        .await?;
    let v: serde_json::Value = serde_json::from_str(&text)?;
    let id = v["id"]
        .as_str()
        .context("loader profile has no id")?
        .to_string();
    util::validate_simple_id(&id)?;
    let dir = util::safe_join(&versions_dir(), &id)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{id}.json")), text)?;
    Ok(id)
}

async fn run_installer(url: &str, loader: &str, loader_version: &str, mc: &str) -> Result<String> {
    let shared = util::shared();
    std::fs::create_dir_all(&shared)?;

    // The installers insist on a launcher_profiles.json existing in the target directory.
    let profiles = shared.join("launcher_profiles.json");
    if !profiles.exists() {
        std::fs::write(&profiles, r#"{"profiles":{}}"#)?;
    }

    let installer = shared
        .join("installers")
        .join(format!("{loader}-{mc}-{loader_version}-installer.jar"));
    util::download_all(
        vec![util::Download::new(url, installer.clone())],
        "installer",
    )
    .await?;

    let major = mojang::load_merged(mc)
        .await?
        .java_version
        .map_or(21, |j| j.major_version);
    let java = java::resolve(major, None).await?;

    let before = installed_versions();
    events::say(format!(
        "Running {loader} installer (this can take a minute)..."
    ));
    let mut cmd = tokio::process::Command::new(&java);
    cmd.arg("-jar")
        .arg(&installer)
        .arg("--installClient")
        .arg(&shared)
        .current_dir(&shared);
    let status = util::run_command(cmd)
        .await
        .context("failed to start installer")?;
    if !status.success() {
        bail!("{loader} installer exited with {status}");
    }

    let after = installed_versions();
    if let Some(id) = after
        .difference(&before)
        .find(|id| id.contains(loader_version))
    {
        return Ok(id.clone());
    }
    // Already installed from a previous run: find it by name.
    after
        .into_iter()
        .find(|id| id.contains(loader_version) && id.to_lowercase().contains(loader))
        .or_else(|| {
            installed_versions()
                .into_iter()
                .find(|id| id.contains(loader_version))
        })
        .with_context(|| format!("could not locate the version created by the {loader} installer"))
}
