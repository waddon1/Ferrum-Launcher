//! Validated release metadata and current-platform asset selection.

use crate::module_system::manifest::{Architecture, OperatingSystem};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::HashSet;

const MAX_RELEASE_METADATA_BYTES: usize = 1024 * 1024;
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModuleRelease {
    pub schema_version: u32,
    pub module_id: String,
    pub version: String,
    pub manifest_url: String,
    pub assets: Vec<ReleaseAsset>,
    #[serde(default)]
    pub changelog_url: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReleaseAsset {
    pub os: OperatingSystem,
    pub architecture: Architecture,
    pub archive_url: String,
    pub sha256: String,
    #[serde(default)]
    pub signature_url: Option<String>,
    #[serde(default)]
    pub archive_format: Option<ArchiveFormat>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFormat {
    #[serde(rename = "tar.zst")]
    TarZst,
    #[serde(rename = "tar.gz")]
    TarGz,
    Zip,
}

impl ModuleRelease {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_RELEASE_METADATA_BYTES {
            bail!("module release metadata exceeds the 1 MiB size limit");
        }
        let release: Self = serde_json::from_slice(bytes)
            .context("module release metadata is invalid JSON")?;
        release.validate()?;
        Ok(release)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!("unsupported module release schema {}", self.schema_version);
        }
        if !valid_module_id(&self.module_id) {
            bail!("invalid module identifier in release metadata");
        }
        if !valid_version(&self.version) {
            bail!("invalid module release version");
        }
        validate_https_url(&self.manifest_url, "module manifest URL")?;
        if self.assets.is_empty() {
            bail!("module release has no downloadable assets");
        }
        let mut targets = HashSet::new();
        for asset in &self.assets {
            if !targets.insert((asset.os, asset.architecture)) {
                bail!("module release contains duplicate platform assets");
            }
            validate_https_url(&asset.archive_url, "module archive URL")?;
            if asset.sha256.len() != 64
                || !asset.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            {
                bail!("module archive SHA-256 must contain exactly 64 hexadecimal characters");
            }
            validate_optional_https_url(asset.signature_url.as_deref(), "module signature URL")?;
        }
        validate_optional_https_url(self.changelog_url.as_deref(), "module changelog URL")?;
        Ok(())
    }

    pub fn asset_for(
        &self,
        os: OperatingSystem,
        architecture: Architecture,
    ) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|asset| asset.os == os && asset.architecture == architecture)
    }
}

/// Fetch and validate release metadata referenced by a trusted catalogue entry.
pub async fn fetch_release(url: &str) -> Result<ModuleRelease> {
    validate_https_url(url, "module release metadata URL")?;
    let bytes = crate::util::get_bytes_capped(url, MAX_RELEASE_METADATA_BYTES).await
        .with_context(|| format!("failed to download module release metadata from {url}"))?;
    ModuleRelease::parse(&bytes)
}

/// Fetch mutable release metadata while bypassing intermediary HTTP caches.
/// Used when preparing and revalidating an explicit permission review.
pub async fn fetch_release_fresh(url: &str) -> Result<ModuleRelease> {
    validate_https_url(url, "module release metadata URL")?;
    let bytes = crate::util::get_bytes_capped_fresh(url, MAX_RELEASE_METADATA_BYTES).await
        .with_context(|| format!("failed to fetch fresh module release metadata from {url}"))?;
    ModuleRelease::parse(&bytes)
}

pub fn current_platform() -> (OperatingSystem, Architecture) {
    let os = if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    };
    let architecture = if cfg!(target_arch = "aarch64") {
        Architecture::Aarch64
    } else {
        Architecture::X86_64
    };
    (os, architecture)
}

fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
        })
        && version != "."
        && version != ".."
}

fn valid_module_id(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 3 && parts.iter().all(|part| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_lowercase()
            && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !part.ends_with('-')
    })
}

fn validate_optional_https_url(value: Option<&str>, label: &str) -> Result<()> {
    if let Some(value) = value {
        validate_https_url(value, label)?;
    }
    Ok(())
}

fn validate_https_url(value: &str, label: &str) -> Result<()> {
    let url = reqwest::Url::parse(value).with_context(|| format!("invalid {label}"))?;
    if url.scheme() != "https" || url.host_str().is_none()
        || !url.username().is_empty() || url.password().is_some()
    {
        bail!("{label} must be an HTTPS URL without embedded credentials");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{
        "schema_version": 1,
        "module_id": "io.github.example.minecraft",
        "version": "0.1.0",
        "manifest_url": "https://example.org/module.json",
        "assets": [{
            "os": "linux",
            "architecture": "x86_64",
            "archive_url": "https://example.org/module.tar.gz",
            "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "archive_format": "tar.gz"
        }]
    }"#;

    #[test]
    fn parses_and_selects_platform_asset() {
        let release = ModuleRelease::parse(VALID.as_bytes()).unwrap();
        assert!(release.asset_for(OperatingSystem::Linux, Architecture::X86_64).is_some());
        assert!(release.asset_for(OperatingSystem::Windows, Architecture::X86_64).is_none());
    }

    #[test]
    fn rejects_versions_that_could_escape_install_directory() {
        for version in ["../outside", "folder/name", r"C:\\outside", ".", ".."] {
            let invalid = VALID.replace(r#""version": "0.1.0""#, &format!(r#""version": "{version}""#));
            assert!(ModuleRelease::parse(invalid.as_bytes()).is_err(), "accepted {version}");
        }
    }

    #[test]
    fn rejects_http_urls() {
        assert!(ModuleRelease::parse(VALID.replace("https://", "http://").as_bytes()).is_err());
    }

    #[test]
    fn rejects_bad_hashes() {
        let invalid = VALID.replace(&"a".repeat(64), "not-a-hash");
        assert!(ModuleRelease::parse(invalid.as_bytes()).is_err());
    }

    #[test]
    fn rejects_duplicate_platform_assets() {
        let asset = r#"{"os":"linux","architecture":"x86_64","archive_url":"https://example.org/a.zip","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;
        let invalid = VALID.replace(
            r#""assets": ["#,
            &format!(r#""assets": [{asset}, "#),
        );
        assert!(ModuleRelease::parse(invalid.as_bytes()).is_err());
    }
}
