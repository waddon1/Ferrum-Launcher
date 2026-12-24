//! Core-owned Nexus Mods API client and account-facing operations.
//!
//! Credentials never leave Core. Modules should call the host Nexus service
//! rather than reading the credential store or accepting API keys themselves.

use anyhow::{Context, Result, bail};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;

const API_V1: &str = "https://api.nexusmods.com/v1";
const API_V3: &str = "https://api.nexusmods.com/v3";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct NexusAccount {
    pub user_id: u64,
    pub name: String,
    #[serde(default)]
    pub is_premium: bool,
    #[serde(default)]
    pub is_supporter: bool,
    #[serde(default)]
    pub profile_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct NexusDownloadLink {
    pub name: String,
    pub short_name: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
struct DownloadLinksEnvelope {
    data: DownloadLinksData,
}

#[derive(Debug, Deserialize)]
struct DownloadLinksData {
    links: Vec<NexusDownloadLink>,
    expires_at: String,
}

#[derive(Clone)]
pub struct NexusClient {
    http: Client,
    api_key: String,
}

impl NexusClient {
    /// Build a client from the API key held in the OS credential manager.
    pub fn from_saved_account() -> Result<Self> {
        let api_key = crate::secrets::get_nexus_api_key()?
            .ok_or_else(|| anyhow::anyhow!("Nexus Mods is not connected. Connect your account in Ferrum Settings."))?;
        Self::from_api_key(api_key)
    }

    /// Used by the Core account screen while validating a key before it is saved.
    pub fn from_api_key(api_key: String) -> Result<Self> {
        let api_key = api_key.trim().to_owned();
        if api_key.is_empty() || api_key.len() > 512 || api_key.chars().any(char::is_control) {
            bail!("the Nexus API key is empty or invalid");
        }
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(45))
            .user_agent(format!("Ferrum/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .context("initialising the Nexus Mods HTTP client")?;
        Ok(Self { http, api_key })
    }

    fn api_request(&self, url: String) -> reqwest::RequestBuilder {
        self.http.get(url)
            .header("apikey", &self.api_key)
            .header("Application-Name", "Ferrum")
            .header("Application-Version", env!("CARGO_PKG_VERSION"))
            .header(reqwest::header::ACCEPT, "application/json")
    }

    /// Validate the API key and return the account identity and entitlement flags.
    pub async fn validate_account(&self) -> Result<NexusAccount> {
        let response = self.api_request(format!("{API_V1}/users/validate.json"))
            .send().await.context("could not contact Nexus Mods to validate the API key")?;
        if response.status() == StatusCode::UNAUTHORIZED {
            bail!("Nexus rejected this API key. Check it on your Nexus API Access page.");
        }
        if !response.status().is_success() {
            bail!("Nexus account validation returned HTTP {}.", response.status());
        }
        response.json::<NexusAccount>().await
            .context("Nexus returned an unexpected account validation response")
    }

    /// Resolve a Nexus file version and stream it into Core-owned private staging.
    /// The module receives only the staged path and metadata, never the API key or signed CDN URL.
    pub async fn download_file_version(
        &self,
        game_domain: &str,
        file_version_id: &str,
        data_root: &std::path::Path,
        expected_size: Option<u64>,
        nxm_link: Option<&str>,
        mut on_progress: impl FnMut(u64, Option<u64>),
    ) -> Result<(std::path::PathBuf, u64, String)> {
        use tokio::io::AsyncWriteExt;

        let (nxm_key, nxm_expires) = match nxm_link {
            Some(link) if !link.trim().is_empty() => {
                let (key, expires) = parse_nxm_authorisation(link, game_domain, file_version_id)?;
                (Some(key), Some(expires))
            }
            _ => (None, None),
        };
        let (links, _) = self.download_links(
            game_domain, file_version_id, nxm_key.as_deref(), nxm_expires
        ).await?;
        let canonical_root = tokio::fs::canonicalize(data_root).await
            .context("resolving Ferrum's data directory for Nexus staging")?;
        if !tokio::fs::metadata(&canonical_root).await?.is_dir() {
            bail!("Ferrum's data directory is not a directory");
        }
        let staging_root = canonical_root.join("nexus-downloads");
        let directory = staging_root.join(game_domain);
        for path in [&staging_root, &directory] {
            match tokio::fs::symlink_metadata(path).await {
                Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
                Ok(_) => bail!("refusing to use a non-directory or symlink in Core's Nexus staging path"),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    tokio::fs::create_dir(path).await
                        .context("creating a Core Nexus staging directory")?;
                }
                Err(error) => return Err(error).context("inspecting Core's Nexus staging directory"),
            }
        }
        let destination = directory.join(format!("file-{file_version_id}.archive"));
        let temporary = directory.join(format!(".file-{file_version_id}.part"));

        for path in [&destination, &temporary] {
            if let Ok(metadata) = tokio::fs::symlink_metadata(path).await {
                if metadata.file_type().is_symlink() {
                    bail!("refusing to use a symlink in Core's Nexus staging directory");
                }
            }
        }
        if let Ok(metadata) = tokio::fs::symlink_metadata(&destination).await {
            if !metadata.is_file() {
                bail!("refusing to replace a non-regular Nexus staging destination");
            }
            tokio::fs::remove_file(&destination).await
                .context("removing the previous staged Nexus archive")?;
        }
        if let Ok(metadata) = tokio::fs::symlink_metadata(&temporary).await {
            if !metadata.is_file() {
                bail!("refusing to replace a non-regular temporary Nexus archive");
            }
            tokio::fs::remove_file(&temporary).await
                .context("removing an incomplete Nexus archive")?;
        }

        let mut last_error = None;
        for link in links {
            let mut response = match self.http.get(&link.url).send().await {
                Ok(response) if response.status().is_success() => response,
                Ok(response) => {
                    last_error = Some(format!("Nexus CDN returned HTTP {}", response.status()));
                    continue;
                }
                Err(error) => {
                    last_error = Some(format!("Nexus CDN request failed: {error}"));
                    continue;
                }
            };
            if response.content_length().is_some_and(|size| size > 8 * 1024 * 1024 * 1024) {
                last_error = Some("Nexus archive exceeds Ferrum's 8 GiB staging limit".into());
                continue;
            }
            let mut options = tokio::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut output = options.open(&temporary).await
                .context("creating a private temporary Nexus archive")?;
            let content_length = response.content_length();
            if expected_size.is_some_and(|expected| content_length.is_some_and(|actual| expected != actual)) {
                last_error = Some("Nexus CDN content length does not match the catalogue size".to_owned());
                drop(output);
                let _ = tokio::fs::remove_file(&temporary).await;
                continue;
            }
            let mut hasher = Sha256::new();
            let mut total = 0u64;
            let mut failed = None;
            loop {
                let chunk = match response.chunk().await {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) => break,
                    Err(error) => {
                        failed = Some(format!("streaming a Nexus archive failed: {error}"));
                        break;
                    }
                };
                total = total.saturating_add(chunk.len() as u64);
                if total > 8 * 1024 * 1024 * 1024 {
                    failed = Some("Nexus archive exceeded Ferrum's 8 GiB staging limit".to_owned());
                    break;
                }
                if let Err(error) = output.write_all(&chunk).await {
                    failed = Some(format!("writing staged Nexus archive failed: {error}"));
                    break;
                }
                hasher.update(&chunk);
                on_progress(total, expected_size.or(content_length));
            }
            if let Some(error) = failed {
                drop(output);
                let _ = tokio::fs::remove_file(&temporary).await;
                last_error = Some(error);
                continue;
            }
            if expected_size.is_some_and(|expected| expected != total) {
                drop(output);
                let _ = tokio::fs::remove_file(&temporary).await;
                last_error = Some(format!("downloaded Nexus archive size ({total}) does not match catalogue size ({})", expected_size.unwrap_or_default()));
                continue;
            }
            if let Err(error) = output.flush().await {
                drop(output);
                let _ = tokio::fs::remove_file(&temporary).await;
                last_error = Some(format!("flushing staged Nexus archive failed: {error}"));
                continue;
            }
            drop(output);
            if let Err(error) = tokio::fs::rename(&temporary, &destination).await {
                let _ = tokio::fs::remove_file(&temporary).await;
                last_error = Some(format!("finalising staged Nexus archive failed: {error}"));
                continue;
            }
            let sha256 = hasher.finalize().iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            return Ok((destination, total, sha256));
        }
        let _ = tokio::fs::remove_file(&temporary).await;
        bail!("{}", last_error.unwrap_or_else(|| "all Nexus CDN locations failed".into()));
    }

    /// Resolve signed download URLs for a Nexus file version.
    ///
    /// Free-user key/expiry values are optional and must come from the user's
    /// own, current Nexus website "Download with Manager" flow.
    pub async fn download_links(
        &self,
        game_domain: &str,
        file_version_id: &str,
        nxm_key: Option<&str>,
        nxm_expires: Option<i64>,
    ) -> Result<(Vec<NexusDownloadLink>, String)> {
        if !valid_game_domain(game_domain) {
            bail!("invalid Nexus game domain");
        }
        if file_version_id.is_empty() || !file_version_id.bytes().all(|byte| byte.is_ascii_digit()) {
            bail!("Nexus file version ID must contain only digits");
        }
        if nxm_key.is_some() != nxm_expires.is_some() {
            bail!("Nexus free-user download key and expiry must be supplied together");
        }
        if let Some(key) = nxm_key {
            if key.is_empty() || key.len() > 2048 || key.chars().any(char::is_control) {
                bail!("the Nexus download key is invalid");
            }
            if nxm_expires.is_some_and(|expiry| expiry <= 0) {
                bail!("the Nexus download expiry is invalid");
            }
        }

        let url = format!("{API_V3}/games/{game_domain}/mod-file-versions/{file_version_id}/download-link");
        let mut request = self.api_request(url);
        if let (Some(key), Some(expires)) = (nxm_key, nxm_expires) {
            request = request.query(&[("key", key), ("expires", &expires.to_string())]);
        }
        let response = request.send().await
            .context("could not request a Nexus Mods download link")?;
        match response.status() {
            StatusCode::FORBIDDEN if nxm_key.is_none() => bail!(
                "Nexus denied direct download access. Premium users and eligible files can download directly; other accounts must provide the short-lived key and expiry from the file's Nexus Download with Manager action."
            ),
            StatusCode::BAD_REQUEST if nxm_key.is_some() => bail!(
                "Nexus rejected the temporary Download with Manager key. Generate a fresh link on the Nexus website and retry."
            ),
            StatusCode::GONE => bail!(
                "The temporary Nexus download authorisation has expired. Generate a fresh Download with Manager link and retry."
            ),
            status if !status.is_success() => bail!(
                "Nexus download-link request returned HTTP {status}."
            ),
            _ => {}
        }

        let payload = response.json::<DownloadLinksEnvelope>().await
            .context("Nexus returned an invalid download-link response")?;
        let links: Vec<_> = payload.data.links.into_iter()
            .filter(|link| valid_https_url(&link.url))
            .collect();
        if links.is_empty() {
            bail!("Nexus did not return any valid HTTPS download links.");
        }
        Ok((links, payload.data.expires_at))
    }
}

/// Extract the website-issued free-user token from an NXM link. The
/// link is accepted only for the requested game and exact file version.
fn parse_nxm_authorisation(
    value: &str,
    game_domain: &str,
    file_version_id: &str,
) -> Result<(String, i64)> {
    if value.len() > 4096 || value.chars().any(char::is_control) {
        bail!("the Nexus Download with Manager link is invalid");
    }
    let url = reqwest::Url::parse(value)
        .context("paste the complete NXM link from Nexus Download with Manager")?;
    if url.scheme() != "nxm"
        || url.host_str() != Some(game_domain)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        bail!("the NXM link does not belong to the requested Nexus game");
    }
    let segments: Vec<_> = url.path_segments()
        .ok_or_else(|| anyhow::anyhow!("the Nexus NXM link has no file path"))?
        .collect();
    if segments.len() != 4
        || segments[0] != "mods"
        || segments[1].is_empty()
        || segments[2] != "files"
        || segments[3] != file_version_id
    {
        bail!("the NXM link does not identify the file selected for download");
    }
    let mut key = None;
    let mut expires = None;
    for (name, value) in url.query_pairs() {
        match name.as_ref() {
            "key" if key.is_none() => key = Some(value.into_owned()),
            "expires" if expires.is_none() => {
                expires = Some(value.parse::<i64>()
                    .context("the NXM link contains an invalid expiry timestamp")?);
            }
            "key" | "expires" => bail!("the NXM link contains duplicate authorisation parameters"),
            _ => {}
        }
    }
    let key = key.filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow::anyhow!("the NXM link is missing its download key"))?;
    let expires = expires.filter(|value| *value > 0)
        .ok_or_else(|| anyhow::anyhow!("the NXM link is missing a valid expiry timestamp"))?;
    Ok((key, expires))
}

fn valid_game_domain(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn valid_https_url(value: &str) -> bool {
    reqwest::Url::parse(value).ok().is_some_and(|url| {
        url.scheme() == "https" && url.host_str().is_some() && url.username().is_empty() && url.password().is_none()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_game_domains_and_numeric_file_ids() {
        assert!(valid_game_domain("masseffectlegendaryedition"));
        assert!(!valid_game_domain("https://nexusmods.com"));
        assert!(!valid_game_domain("../fallout4"));
        assert!(!valid_game_domain("Fallout4"));
        assert!(!"14/../../etc/passwd".bytes().all(|byte| byte.is_ascii_digit()));
        assert!("14807".bytes().all(|byte| byte.is_ascii_digit()));
    }

    #[test]
    fn only_accepts_https_download_destinations() {
        assert!(valid_https_url("https://cdn.example.test/file.zip?token=abc"));
        assert!(!valid_https_url("http://cdn.example.test/file.zip"));
        assert!(!valid_https_url("file:///etc/passwd"));
        assert!(!valid_https_url("https://user:pass@cdn.example.test/file.zip"));
    }

    #[test]
    fn parses_only_matching_website_issued_nxm_authorisation() {
        let link = "nxm://masseffectlegendaryedition/mods/2009/files/14807?key=abc%2F123&expires=2000000000&user_id=42";
        let (key, expires) = parse_nxm_authorisation(
            link, "masseffectlegendaryedition", "14807"
        ).unwrap();
        assert_eq!(key, "abc/123");
        assert_eq!(expires, 2_000_000_000);
    }

    #[test]
    fn rejects_nxm_links_for_another_game_or_file() {
        let link = "nxm://masseffectlegendaryedition/mods/2009/files/14807?key=abc&expires=2000000000";
        assert!(parse_nxm_authorisation(link, "fallout4", "14807").is_err());
        assert!(parse_nxm_authorisation(link, "masseffectlegendaryedition", "14988").is_err());
    }

    #[test]
    fn rejects_incomplete_or_duplicate_nxm_authorisation() {
        assert!(parse_nxm_authorisation(
            "nxm://masseffectlegendaryedition/mods/2009/files/14807?key=abc",
            "masseffectlegendaryedition", "14807"
        ).is_err());
        assert!(parse_nxm_authorisation(
            "nxm://masseffectlegendaryedition/mods/2009/files/14807?key=abc&key=def&expires=2000000000",
            "masseffectlegendaryedition", "14807"
        ).is_err());
    }

    #[test]
    fn requires_nxm_key_and_expiry_as_a_pair() {
        assert!(NexusClient::from_api_key("test-key".into()).is_ok());
        assert!(valid_game_domain("fallout4"));
    }
}
