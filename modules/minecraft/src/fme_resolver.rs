//! Provider-neutral FME resolution types and the first provider adapter.
//!
//! Resolution is deliberately separate from manifest parsing and installation.
//! Provider metadata is treated as untrusted input; only HTTPS artifact URLs and
//! safe filenames are returned. Artifact SHA-256 is computed after download,
//! because Modrinth currently publishes SHA-1/SHA-512 rather than SHA-256.

use crate::fme::{Loader, Manifest, Provider};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const MAX_VERSION_RESPONSE: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResolvedArtifact {
    pub provider: Provider,
    pub project_id: String,
    pub version_id: String,
    pub filename: String,
    pub url: String,
    pub destination: String,
    pub size: u64,
    pub hashes: BTreeMap<String, String>,
    /// Populated by the verified download stage, not by Modrinth metadata.
    pub sha256: Option<String>,
    pub primary: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DependencyNotice {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resolution {
    pub minecraft_version: String,
    pub loader: String,
    pub artifacts: Vec<ResolvedArtifact>,
    pub notices: Vec<DependencyNotice>,
}

#[derive(Debug)]
pub struct ResolveError(pub String);

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ResolveError {}

#[derive(Deserialize)]
struct ModrinthVersion {
    id: String,
    project_id: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    files: Vec<ModrinthFile>,
    #[serde(default)]
    dependencies: Vec<ModrinthDependency>,
}

#[derive(Deserialize)]
struct ModrinthFile {
    hashes: BTreeMap<String, String>,
    url: String,
    filename: String,
    size: u64,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
struct ModrinthDependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

fn loader_id(loader: &Loader) -> &'static str {
    match loader {
        Loader::Vanilla => "vanilla",
        Loader::NeoForge => "neoforge",
        Loader::Fabric => "fabric",
        Loader::Quilt => "quilt",
        Loader::Forge => "forge",
    }
}

fn validate_artifact_url(value: &str) -> Result<(), ResolveError> {
    let url = Url::parse(value).map_err(|_| ResolveError("Modrinth returned an invalid artifact URL".into()))?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err(ResolveError("Modrinth artifact URL must be HTTPS and contain no credentials".into()));
    }
    Ok(())
}

fn validate_filename(value: &str) -> Result<(), ResolveError> {
    if value.is_empty() || value.len() > 255 || value == "." || value == ".."
        || value.contains('/') || value.contains('\\')
        || value.chars().any(char::is_control)
    {
        return Err(ResolveError("Modrinth returned an unsafe artifact filename".into()));
    }
    Ok(())
}

/// Resolve every explicitly pinned Modrinth dependency in an FME manifest.
/// Required transitive dependencies are reported so the caller can add exact
/// pins to the manifest before creating a reproducible lockfile.
pub async fn resolve_manifest(manifest: &Manifest) -> Result<Resolution, ResolveError> {
    let client = Client::builder()
        .user_agent("Ferrum-Launcher/FME")
        .https_only(true)
        .build()
        .map_err(|error| ResolveError(format!("could not create Modrinth client: {error}")))?;

    let loader = loader_id(&manifest.minecraft.loader);
    let mut artifacts = Vec::new();
    let mut notices = Vec::new();
    let mut seen = BTreeSet::new();

    for dependency in &manifest.mods {
        if dependency.provider != Provider::Modrinth {
            return Err(ResolveError(format!(
                "provider {:?} is not implemented by the current resolver; Modrinth is the first adapter",
                dependency.provider
            )));
        }
        if !seen.insert((dependency.project_id.clone(), dependency.version_id.clone())) {
            return Err(ResolveError("manifest contains a duplicate Modrinth dependency".into()));
        }

        let endpoint = format!("{MODRINTH_API}/version/{}", dependency.version_id);
        let response = client.get(&endpoint).send().await
            .map_err(|error| ResolveError(format!("could not fetch Modrinth version {}: {error}", dependency.version_id)))?
            .error_for_status()
            .map_err(|error| ResolveError(format!("Modrinth version {} was not found or is unavailable: {error}", dependency.version_id)))?;

        if response.content_length().is_some_and(|length| length > MAX_VERSION_RESPONSE as u64) {
            return Err(ResolveError("Modrinth version metadata response is unexpectedly large".into()));
        }
        let bytes = response.bytes().await
            .map_err(|error| ResolveError(format!("could not read Modrinth version metadata: {error}")))?;
        if bytes.len() > MAX_VERSION_RESPONSE {
            return Err(ResolveError("Modrinth version metadata response is unexpectedly large".into()));
        }
        let version: ModrinthVersion = serde_json::from_slice(&bytes)
            .map_err(|error| ResolveError(format!("Modrinth returned invalid version metadata: {error}")))?;

        if version.id != dependency.version_id || version.project_id != dependency.project_id {
            return Err(ResolveError(format!(
                "Modrinth version {} does not belong to project {}",
                dependency.version_id, dependency.project_id
            )));
        }
        if !version.game_versions.iter().any(|item| item == &manifest.minecraft.version) {
            return Err(ResolveError(format!(
                "Modrinth version {} does not support Minecraft {}",
                version.id, manifest.minecraft.version
            )));
        }
        if !version.loaders.iter().any(|item| item.eq_ignore_ascii_case(loader)) {
            return Err(ResolveError(format!(
                "Modrinth version {} does not support the {} loader",
                version.id, loader
            )));
        }

        let file = version.files.iter()
            .find(|file| file.primary)
            .or_else(|| version.files.first())
            .ok_or_else(|| ResolveError(format!("Modrinth version {} contains no downloadable files", version.id)))?;
        validate_filename(&file.filename)?;
        validate_artifact_url(&file.url)?;
        if file.size == 0 {
            return Err(ResolveError(format!("Modrinth artifact {} has an invalid zero-byte size", file.filename)));
        }
        if !file.hashes.contains_key("sha1") && !file.hashes.contains_key("sha512") {
            return Err(ResolveError(format!("Modrinth artifact {} has no supported integrity hash", file.filename)));
        }

        artifacts.push(ResolvedArtifact {
            provider: Provider::Modrinth,
            project_id: version.project_id,
            version_id: version.id,
            filename: file.filename.clone(),
            url: file.url.clone(),
            destination: dependency.path.clone(),
            size: file.size,
            hashes: file.hashes.clone(),
            sha256: file.hashes.get("sha256").cloned(),
            primary: file.primary,
        });

        for item in version.dependencies {
            if item.dependency_type != "required" {
                notices.push(DependencyNotice {
                    project_id: item.project_id,
                    version_id: item.version_id,
                    kind: item.dependency_type,
                });
            } else {
                let already_pinned = manifest.mods.iter().any(|candidate| {
                    candidate.provider == Provider::Modrinth
                        && item.project_id.as_deref() == Some(candidate.project_id.as_str())
                        && item.version_id.as_deref() == Some(candidate.version_id.as_str())
                });
                if !already_pinned {
                    notices.push(DependencyNotice {
                        project_id: item.project_id,
                        version_id: item.version_id,
                        kind: "required_not_pinned".into(),
                    });
                }
            }
        }
    }

    Ok(Resolution {
        minecraft_version: manifest.minecraft.version.clone(),
        loader: loader.into(),
        artifacts,
        notices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_loader_ids_for_modrinth() {
        assert_eq!(loader_id(&Loader::NeoForge), "neoforge");
        assert_eq!(loader_id(&Loader::Fabric), "fabric");
        assert_eq!(loader_id(&Loader::Vanilla), "vanilla");
    }

    #[test]
    fn rejects_non_https_artifact_urls() {
        assert!(validate_artifact_url("http://cdn.example.org/mod.jar").is_err());
        assert!(validate_artifact_url("https://cdn.example.org/mod.jar").is_ok());
        assert!(validate_artifact_url("https://user:pass@cdn.example.org/mod.jar").is_err());
    }

    #[test]
    fn rejects_path_like_filenames() {
        assert!(validate_filename("../mod.jar").is_err());
        assert!(validate_filename("folder/mod.jar").is_err());
        assert!(validate_filename("mod.jar").is_ok());
    }
}
