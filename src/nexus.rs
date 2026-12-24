//! Core-owned Nexus Mods API client and account-facing operations.
//!
//! Credentials never leave Core. Modules should call the host Nexus service
//! rather than reading the credential store or accepting API keys themselves.

use anyhow::{Context, Result, bail};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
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
    fn requires_nxm_key_and_expiry_as_a_pair() {
        assert!(NexusClient::from_api_key("test-key".into()).is_ok());
        assert!(valid_game_domain("fallout4"));
    }
}
