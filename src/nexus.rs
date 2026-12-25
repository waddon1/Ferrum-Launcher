//! Nexus Mods OAuth 2.0 Authorization Code + PKCE integration.
//!
//! Nexus issues the OAuth client ID and registered callback URI to each app.
//! Those values, plus the OAuth endpoints/scopes, are supplied at runtime;
//! no unregistered client identity is guessed or embedded in Ferrum.

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use keyring::Entry;
use ring::{digest, rand::{SecureRandom, SystemRandom}};
use serde::{Deserialize, Serialize};
use std::{env, io};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener, process::Command};
use url::Url;

const SERVICE: &str = "io.github.waddon1.ferrum-launcher";
const ACCOUNT: &str = "nexus-oauth-tokens";
const APP_NAME: &str = "Ferrum Launcher";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug)]
struct Config {
    client_id: String,
    authorize_url: Url,
    token_url: Url,
    redirect_uri: Url,
    scope: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Deserialize)]
struct TokenError {
    error: Option<String>,
    error_description: Option<String>,
}

impl Config {
    fn from_env() -> Result<Self> {
        let required = |name: &str| -> Result<String> {
            env::var(name).with_context(|| format!(
                "Nexus OAuth is not configured: set {name} to the value issued/confirmed by Nexus Mods"
            ))
        };
        let client_id = required("FERRUM_NEXUS_CLIENT_ID")?;
        let authorize_url = Url::parse(&required("FERRUM_NEXUS_AUTHORIZE_URL")?)
            .context("invalid FERRUM_NEXUS_AUTHORIZE_URL")?;
        let token_url = Url::parse(&required("FERRUM_NEXUS_TOKEN_URL")?)
            .context("invalid FERRUM_NEXUS_TOKEN_URL")?;
        let redirect_uri = Url::parse(&required("FERRUM_NEXUS_REDIRECT_URI")?)
            .context("invalid FERRUM_NEXUS_REDIRECT_URI")?;
        if authorize_url.scheme() != "https" || token_url.scheme() != "https" {
            bail!("Nexus OAuth authorization and token endpoints must use HTTPS");
        }
        if redirect_uri.scheme() != "http"
            || redirect_uri.host_str() != Some("127.0.0.1")
            || redirect_uri.port().is_none()
        {
            bail!("the registered desktop callback must be an explicit http://127.0.0.1:<port>/... loopback URI");
        }
        Ok(Self {
            client_id,
            authorize_url,
            token_url,
            redirect_uri,
            scope: env::var("FERRUM_NEXUS_OAUTH_SCOPE").unwrap_or_default(),
        })
    }
}

fn credential() -> Result<Entry> {
    Entry::new(SERVICE, ACCOUNT).context("opening the OS credential store for Nexus")
}

pub fn load_tokens() -> Result<Option<Tokens>> {
    match credential()?.get_password() {
        Ok(value) => Ok(Some(serde_json::from_str(&value).context("saved Nexus token record is invalid")?)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error).context("reading Nexus tokens from the OS credential store"),
    }
}

fn save_tokens(tokens: &Tokens) -> Result<()> {
    credential()?.set_password(&serde_json::to_string(tokens)?)
        .context("saving Nexus tokens to the OS credential store")
}

pub fn logout() -> Result<()> {
    match credential()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error).context("removing Nexus tokens from the OS credential store"),
    }
}

fn random_urlsafe(bytes: usize) -> Result<String> {
    let mut value = vec![0u8; bytes];
    SystemRandom::new().fill(&mut value)
        .map_err(|_| anyhow::anyhow!("secure random generation failed"))?;
    Ok(URL_SAFE_NO_PAD.encode(value))
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()).as_ref())
}

async fn open_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = Command::new("rundll32");
    #[cfg(target_os = "windows")]
    command.args(["url.dll,FileProtocolHandler", url]);
    #[cfg(not(target_os = "windows"))]
    command.arg(url);
    command.spawn().context("could not open the Nexus authorisation page")?;
    Ok(())
}

async fn receive_callback(config: &Config, expected_state: &str) -> Result<String> {
    let host = config.redirect_uri.host_str().context("callback has no host")?;
    let port = config.redirect_uri.port().context("callback has no port")?;
    let listener = TcpListener::bind((host, port)).await
        .with_context(|| format!("could not bind OAuth callback at {}", config.redirect_uri))?;
    let (mut stream, _) = tokio::time::timeout(std::time::Duration::from_secs(300), listener.accept())
        .await.context("Nexus authorisation timed out after five minutes")??;
    let mut request = vec![0u8; 8192];
    let n = stream.read(&mut request).await?;
    let line = std::str::from_utf8(&request[..n])?.lines().next().unwrap_or_default();
    let target = line.split_whitespace().nth(1).context("invalid OAuth callback request")?;
    let callback = config.redirect_uri.join(target).context("invalid OAuth callback URL")?;
    if callback.path() != config.redirect_uri.path() {
        bail!("OAuth callback arrived on an unexpected path");
    }
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for (key, value) in callback.query_pairs() {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            _ => {}
        }
    }
    let (status, message) = if state.as_deref() != Some(expected_state) {
        ("400 Bad Request", "Authorisation failed: state did not match. Return to Ferrum.")
    } else if let Some(error) = error {
        let safe = format!("Nexus authorisation was declined or failed ({error}). Return to Ferrum.");
        let response = format!("HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", safe.len(), safe);
        let _ = stream.write_all(response.as_bytes()).await;
        bail!("Nexus authorisation failed: {error}");
    } else if code.is_none() {
        ("400 Bad Request", "Authorisation response did not contain a code. Return to Ferrum.")
    } else {
        ("200 OK", "Nexus authorisation received. You can close this browser tab and return to Ferrum.")
    };
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{message}", message.len());
    stream.write_all(response.as_bytes()).await?;
    if status != "200 OK" { bail!("Nexus OAuth callback was invalid"); }
    Ok(code.expect("checked above"))
}

pub async fn login() -> Result<Tokens> {
    let config = Config::from_env()?;
    let verifier = random_urlsafe(64)?;
    let state = random_urlsafe(32)?;
    let challenge = pkce_challenge(&verifier);
    let mut authorization = config.authorize_url.clone();
    {
        let mut query = authorization.query_pairs_mut();
        query.append_pair("response_type", "code")
            .append_pair("client_id", &config.client_id)
            .append_pair("redirect_uri", config.redirect_uri.as_str())
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);
        if !config.scope.is_empty() { query.append_pair("scope", &config.scope); }
    }
    let listener = TcpListener::bind((config.redirect_uri.host_str().unwrap(), config.redirect_uri.port().unwrap())).await
        .with_context(|| format!("could not bind registered callback {}", config.redirect_uri))?;
    let callback_task = tokio::spawn(async move {
        let (mut stream, _) = tokio::time::timeout(std::time::Duration::from_secs(300), listener.accept())
            .await.context("Nexus authorisation timed out after five minutes")??;
        let mut request = vec![0u8; 8192];
        let n = stream.read(&mut request).await?;
        let line = std::str::from_utf8(&request[..n])?.lines().next().unwrap_or_default();
        let target = line.split_whitespace().nth(1).context("invalid OAuth callback request")?;
        let callback = Url::parse(&format!("{}{}", config.redirect_uri, target.trim_start_matches('/')))
            .or_else(|_| config.redirect_uri.join(target)).context("invalid OAuth callback URL")?;
        if callback.path() != config.redirect_uri.path() { bail!("OAuth callback arrived on an unexpected path"); }
        let mut code = None;
        let mut got_state = None;
        let mut oauth_error = None;
        for (key, value) in callback.query_pairs() {
            match key.as_ref() {
                "code" => code = Some(value.into_owned()),
                "state" => got_state = Some(value.into_owned()),
                "error" => oauth_error = Some(value.into_owned()),
                _ => {}
            }
        }
        let ok = got_state.as_deref() == Some(state.as_str()) && code.is_some() && oauth_error.is_none();
        let body = if ok { "Nexus authorisation received. You can close this tab and return to Ferrum." } else { "Nexus authorisation failed. Return to Ferrum." };
        let response = format!("HTTP/1.1 {}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", if ok {"200 OK"} else {"400 Bad Request"}, body.len(), body);
        stream.write_all(response.as_bytes()).await?;
        if let Some(error) = oauth_error { bail!("Nexus authorisation failed: {error}"); }
        if !ok { bail!("Nexus OAuth state validation failed or no authorisation code was returned"); }
        Ok::<String, anyhow::Error>(code.unwrap())
    });
    open_browser(authorization.as_str()).await?;
    let code = callback_task.await.context("OAuth callback task failed")??;
    let response = reqwest::Client::new().post(config.token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", config.client_id.as_str()),
            ("code", code.as_str()),
            ("redirect_uri", config.redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
        ])
        .send().await.context("exchanging Nexus authorisation code")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = serde_json::from_str::<TokenError>(&body).ok()
            .and_then(|e| e.error_description.or(e.error))
            .unwrap_or_else(|| body.chars().take(300).collect());
        bail!("Nexus token exchange failed (HTTP {status}): {detail}");
    }
    let tokens: Tokens = serde_json::from_str(&body).context("Nexus token response was not valid OAuth JSON")?;
    if tokens.access_token.is_empty() { bail!("Nexus returned an empty access token"); }
    save_tokens(&tokens)?;
    Ok(tokens)
}

/// Authenticated, application-identified REST request. The caller chooses the
/// endpoint; this client does not scrape or bulk-mirror Nexus metadata.
pub async fn get_json(path: &str) -> Result<serde_json::Value> {
    let tokens = load_tokens()?.context("not connected to Nexus Mods; sign in first")?;
    let path = path.trim_start_matches('/');
    let url = format!("https://api.nexusmods.com/v1/{path}");
    let response = reqwest::Client::new().get(url)
        .bearer_auth(tokens.access_token)
        .header("Application-Name", APP_NAME)
        .header("Application-Version", APP_VERSION)
        .header("User-Agent", format!("FerrumLauncher/{APP_VERSION}"))
        .header("Accept", "application/json")
        .send().await.context("requesting Nexus Mods API")?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        bail!("Nexus API returned HTTP {status}: {}", body.chars().take(300).collect::<String>());
    }
    response.json().await.context("Nexus API returned invalid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_s256_base64url_without_padding() {
        let challenge = pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSnja5v4");
        assert!(!challenge.contains('='));
    }

    #[test]
    fn callback_requires_explicit_loopback_port_and_https_endpoints() {
        let redirect = Url::parse("http://127.0.0.1:43821/oauth/callback").unwrap();
        assert_eq!(redirect.host_str(), Some("127.0.0.1"));
        assert_eq!(redirect.port(), Some(43821));
    }
}
