//! Remote module catalogue parsing and retrieval.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::HashSet;

const MAX_CATALOGUE_BYTES: usize = 4 * 1024 * 1024;

/// Official catalogue published by the standalone Ferrum Modules repository.
pub const OFFICIAL_CATALOGUE_URL: &str = "https://raw.githubusercontent.com/waddon1/Official-Ferrum-Modules/Mass-Effect-Module/repository.json";
pub const OFFICIAL_MINECRAFT_CATALOGUE_URL: &str = "https://raw.githubusercontent.com/waddon1/Official-Ferrum-Modules/Minecraft-Module/repository.json";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RepositoryCatalogue {
    pub schema_version: u32,
    pub repository_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub homepage: Option<String>,
    pub modules: Vec<CatalogueModule>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CatalogueModule {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    /// Optional CI workflow for source builds that are not published as installable releases yet.
    #[serde(default)]
    pub build_workflow: Option<String>,
    /// Optional manually dispatched workflow that publishes an installable release.
    #[serde(default)]
    pub release_workflow: Option<String>,
    pub versions: Vec<CatalogueVersion>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CatalogueVersion {
    pub version: String,
    pub release_metadata: String,
    #[serde(default)]
    pub yanked: bool,
}

impl RepositoryCatalogue {
    /// Parse and validate a catalogue before presenting or installing entries.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_CATALOGUE_BYTES {
            bail!("module catalogue exceeds the 4 MiB size limit");
        }
        let catalogue: Self =
            serde_json::from_slice(bytes).context("module repository returned invalid JSON")?;
        catalogue.validate()?;
        Ok(catalogue)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!(
                "unsupported module catalogue schema {}",
                self.schema_version
            );
        }
        if !valid_reverse_domain_id(&self.repository_id) {
            bail!("invalid module repository identifier");
        }
        if self.name.trim().is_empty() || self.name.len() > 128 {
            bail!("module repository name must contain 1 to 128 characters");
        }
        validate_optional_https_url(self.homepage.as_deref(), "repository homepage")?;

        let mut module_ids = HashSet::new();
        for module in &self.modules {
            if !valid_reverse_domain_id(&module.id) {
                bail!("invalid module identifier '{}'", module.id);
            }
            if !module_ids.insert(&module.id) {
                bail!("duplicate module identifier '{}'", module.id);
            }
            if module.name.trim().is_empty() || module.name.len() > 128 {
                bail!("module '{}' has an invalid name", module.id);
            }
            if module.description.len() > 2000 {
                bail!("module '{}' description is too long", module.id);
            }
            validate_optional_https_url(module.homepage.as_deref(), "module homepage")?;
            validate_optional_https_url(module.source.as_deref(), "module source")?;
            validate_optional_https_url(module.build_workflow.as_deref(), "module build workflow")?;
            validate_optional_https_url(module.release_workflow.as_deref(), "module release workflow")?;

            // A source module may be discoverable before its first installable release.
            // The Module Store displays its source/build workflow until versions are published.
            let mut versions = HashSet::new();
            for version in &module.versions {
                if !valid_version(&version.version) {
                    bail!("module '{}' has an invalid version", module.id);
                }
                if !versions.insert(&version.version) {
                    bail!(
                        "module '{}' has duplicate version '{}'",
                        module.id,
                        version.version
                    );
                }
                validate_https_url(&version.release_metadata, "release metadata URL")?;
            }
        }
        Ok(())
    }

    /// Return published versions that have not been yanked.
    pub fn available_versions<'a>(
        &'a self,
        module_id: &str,
    ) -> impl Iterator<Item = &'a CatalogueVersion> {
        self.modules
            .iter()
            .find(|module| module.id == module_id)
            .into_iter()
            .flat_map(|module| module.versions.iter())
            .filter(|version| !version.yanked)
    }
}

/// Fetch and verify the identity of the configured official module catalogue.
pub async fn fetch_official_catalogue() -> Result<RepositoryCatalogue> {
    // The official modules repository currently publishes game catalogues on
    // separate branches. Merge both validated feeds so Discover does not hide
    // Minecraft simply because the Mass Effect feed was fetched first.
    let minecraft = fetch_catalogue(OFFICIAL_MINECRAFT_CATALOGUE_URL).await?;
    let mass_effect = fetch_catalogue(OFFICIAL_CATALOGUE_URL).await?;
    merge_official_catalogues(minecraft, mass_effect)
}

fn merge_official_catalogues(
    mut primary: RepositoryCatalogue,
    additional: RepositoryCatalogue,
) -> Result<RepositoryCatalogue> {
    const OFFICIAL_REPOSITORY_ID: &str = "io.github.waddon1.ferrum-modules";
    if primary.repository_id != OFFICIAL_REPOSITORY_ID
        || additional.repository_id != OFFICIAL_REPOSITORY_ID
    {
        bail!("official module catalogue returned an unexpected repository identity");
    }
    primary.validate()?;
    additional.validate()?;
    for module in additional.modules {
        if primary.modules.iter().any(|existing| existing.id == module.id) {
            bail!("official module catalogues contain duplicate module ID '{}'", module.id);
        }
        primary.modules.push(module);
    }
    primary.validate()?;
    Ok(primary)
}

/// Fetch a catalogue over HTTPS with a strict response-size limit.
pub async fn fetch_catalogue(url: &str) -> Result<RepositoryCatalogue> {
    validate_https_url(url, "module repository URL")?;
    let bytes = crate::util::get_bytes_capped_fresh(url, MAX_CATALOGUE_BYTES)
        .await
        .with_context(|| format!("failed to download module catalogue from {url}"))?;
    RepositoryCatalogue::parse(&bytes)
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

fn valid_reverse_domain_id(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.as_bytes()[0].is_ascii_lowercase()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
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
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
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
        "repository_id": "io.github.example.modules",
        "name": "Example Modules",
        "modules": [{
            "id": "io.github.example.minecraft",
            "name": "Minecraft",
            "description": "Example game module",
            "versions": [{
                "version": "0.1.0",
                "release_metadata": "https://example.org/releases/0.1.0.json"
            }]
        }]
    }"#;

    #[test]
    fn merges_official_game_catalogues_without_losing_modules() {
        let first_json = VALID.replace(
            "io.github.example.modules",
            "io.github.waddon1.ferrum-modules",
        );
        let second_json = first_json
            .replace("io.github.example.minecraft", "io.github.example.mass-effect")
            .replace("Minecraft", "Mass Effect");
        let first = RepositoryCatalogue::parse(first_json.as_bytes()).unwrap();
        let second = RepositoryCatalogue::parse(second_json.as_bytes()).unwrap();

        let merged = merge_official_catalogues(first, second).unwrap();

        assert_eq!(merged.modules.len(), 2);
        assert!(merged.modules.iter().any(|module| module.id == "io.github.example.minecraft"));
        assert!(merged.modules.iter().any(|module| module.id == "io.github.example.mass-effect"));
    }

    #[test]
    fn rejects_duplicate_ids_across_official_catalogue_feeds() {
        let official_json = VALID.replace(
            "io.github.example.modules",
            "io.github.waddon1.ferrum-modules",
        );
        let first = RepositoryCatalogue::parse(official_json.as_bytes()).unwrap();
        let second = RepositoryCatalogue::parse(official_json.as_bytes()).unwrap();
        assert!(merge_official_catalogues(first, second).is_err());
    }

    #[test]
    fn parses_valid_catalogue() {
        let catalogue = RepositoryCatalogue::parse(VALID.as_bytes()).unwrap();
        assert_eq!(catalogue.modules.len(), 1);
        assert_eq!(
            catalogue
                .available_versions("io.github.example.minecraft")
                .count(),
            1
        );
    }

    #[test]
    fn accepts_source_module_with_ci_build_but_no_published_release() {
        let source_only = VALID.replace(
            r#""versions": [{
                "version": "0.1.0",
                "release_metadata": "https://example.org/releases/0.1.0.json"
            }]"#,
            r#""source": "https://github.com/example/modules/tree/main/modules/game",
            "build_workflow": "https://github.com/example/modules/actions/workflows/build.yml",
            "release_workflow": "https://github.com/example/modules/actions/workflows/release.yml",
            "versions": []"#,
        );
        let catalogue = RepositoryCatalogue::parse(source_only.as_bytes()).unwrap();
        assert_eq!(catalogue.modules[0].versions.len(), 0);
        assert_eq!(
            catalogue.modules[0].build_workflow.as_deref(),
            Some("https://github.com/example/modules/actions/workflows/build.yml")
        );
        assert_eq!(
            catalogue.modules[0].release_workflow.as_deref(),
            Some("https://github.com/example/modules/actions/workflows/release.yml")
        );
    }

    #[test]
    fn rejects_non_https_build_and_release_workflows() {
        let invalid_build = VALID.replace(
            r#""versions": ["#,
            r#""build_workflow": "http://example.org/actions/build.yml",
            "versions": ["#,
        );
        assert!(RepositoryCatalogue::parse(invalid_build.as_bytes()).is_err());

        let invalid_release = VALID.replace(
            r#""versions": ["#,
            r#""release_workflow": "http://example.org/actions/release.yml",
            "versions": ["#,
        );
        assert!(RepositoryCatalogue::parse(invalid_release.as_bytes()).is_err());
    }

    #[test]
    fn rejects_duplicate_module_ids() {
        let duplicate = VALID.replace(
            r#""modules": ["#,
            r#""modules": [{"id":"io.github.example.minecraft","name":"Duplicate","description":"","versions":[{"version":"1","release_metadata":"https://example.org/1.json"}]}, "#,
        );
        assert!(RepositoryCatalogue::parse(duplicate.as_bytes()).is_err());
    }

    #[test]
    fn rejects_versions_that_are_not_safe_path_components() {
        for version in ["../outside", "folder/name", r"C:\\outside", ".", ".."] {
            let invalid = VALID.replace(
                r#""version": "0.1.0""#,
                &format!(r#""version": "{version}""#),
            );
            assert!(RepositoryCatalogue::parse(invalid.as_bytes()).is_err(), "accepted {version}");
        }
    }

    #[test]
    fn rejects_http_release_urls() {
        let invalid = VALID.replace("https://example.org", "http://example.org");
        assert!(RepositoryCatalogue::parse(invalid.as_bytes()).is_err());
    }

    #[test]
    fn rejects_unknown_schema_versions() {
        let invalid = VALID.replace(r#""schema_version": 1"#, r#""schema_version": 2"#);
        assert!(RepositoryCatalogue::parse(invalid.as_bytes()).is_err());
    }

    #[test]
    fn rejects_catalogues_over_size_limit() {
        assert!(RepositoryCatalogue::parse(&vec![b' '; MAX_CATALOGUE_BYTES + 1]).is_err());
    }
}
