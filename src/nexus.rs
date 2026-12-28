//! Nexus Mods API, OAuth and application-review integration.
//!
//! The personal-API-key path is compiled only into the application-review
//! build. Production authentication is expected to use the mechanism Nexus
//! registers for Ferrum (normally its application SSO slug); OAuth remains
//! configurable until Nexus confirms Ferrum's production client details.

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use futures_util::{SinkExt, StreamExt};
use keyring_core::{Entry, Error as KeyringError};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    env,
    sync::OnceLock,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    process::Command,
    sync::Mutex,
};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;

const SERVICE: &str = "io.github.waddon1.FerrumLauncher";
const ACCOUNT: &str = "nexus-oauth-tokens";
const APP_NAME: &str = "Ferrum Launcher";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);
const API_REQUEST_INTERVAL: Duration = Duration::from_millis(50);
const TOKEN_REFRESH_SKEW_SECS: u64 = 60;
const SSO_ENDPOINT: &str = "wss://sso.nexusmods.com";
const SSO_LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const SSO_READ_INTERVAL: Duration = Duration::from_secs(30);
const SSO_MAX_RECONNECTS: usize = 3;
const SSO_MAX_MESSAGE_BYTES: usize = 16 * 1024;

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
    #[serde(default)]
    obtained_at: u64,
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    token_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Identity {
    pub username: String,
    pub user_id: Option<u64>,
}

impl Identity {
    fn from_value(value: &Value) -> Self {
        let username = value
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| value.get("username").and_then(Value::as_str))
            .or_else(|| value.pointer("/user/username").and_then(Value::as_str))
            .unwrap_or("Nexus account")
            .to_string();
        let user_id = value
            .get("user_id")
            .and_then(Value::as_u64)
            .or_else(|| value.get("user_id").and_then(Value::as_str).and_then(|s| s.parse().ok()))
            .or_else(|| value.pointer("/user/id").and_then(Value::as_u64));
        Self { username, user_id }
    }
}

impl Config {
    fn from_env() -> Result<Self> {
        let required = |name: &str| -> Result<String> {
            env::var(name).with_context(|| format!(
                "Nexus OAuth is not configured: set {name} to the value issued or confirmed by Nexus Mods"
            ))
        };

        let client_id = required("FERRUM_NEXUS_CLIENT_ID")?;
        if client_id.trim().is_empty() || client_id.chars().any(char::is_control) {
            bail!("FERRUM_NEXUS_CLIENT_ID is empty or contains control characters");
        }

        let authorize_url = validate_oauth_endpoint(
            &required("FERRUM_NEXUS_AUTHORIZE_URL")?,
            "FERRUM_NEXUS_AUTHORIZE_URL",
            "/oauth/authorize",
        )?;
        let token_url = validate_oauth_endpoint(
            &required("FERRUM_NEXUS_TOKEN_URL")?,
            "FERRUM_NEXUS_TOKEN_URL",
            "/oauth/token",
        )?;
        if authorize_url.host_str() != token_url.host_str() {
            bail!("Nexus OAuth authorization and token endpoints must use the same Nexus user-service host");
        }

        let redirect_uri = validate_redirect_uri(&required("FERRUM_NEXUS_REDIRECT_URI")?)?;
        let scope = env::var("FERRUM_NEXUS_OAUTH_SCOPE").unwrap_or_default();
        if scope.chars().any(char::is_control) {
            bail!("FERRUM_NEXUS_OAUTH_SCOPE contains control characters");
        }

        Ok(Self { client_id, authorize_url, token_url, redirect_uri, scope })
    }
}

fn validate_oauth_endpoint(raw: &str, variable: &str, expected_path: &str) -> Result<Url> {
    let url = Url::parse(raw).with_context(|| format!("invalid {variable}"))?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https"
        || !matches!(host, "users.nexusmods.com" | "users.nexusmods.dev")
        || url.path() != expected_path
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        bail!(
            "{variable} must be the official HTTPS Nexus user-service endpoint at {expected_path}"
        );
    }
    Ok(url)
}

fn validate_redirect_uri(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).context("invalid FERRUM_NEXUS_REDIRECT_URI")?;
    if url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.port().is_none()
        || url.port() == Some(0)
        || !url.path().starts_with('/')
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        bail!(
            "the registered desktop callback must be http://127.0.0.1:<non-zero-port>/<path> without credentials, query or fragment"
        );
    }
    Ok(url)
}

fn credential() -> Result<Entry> {
    crate::secrets::entry_for(SERVICE, ACCOUNT).context("opening the OS credential store for Nexus")
}

pub fn load_tokens() -> Result<Option<Tokens>> {
    match credential()?.get_password() {
        Ok(value) => {
            let tokens: Tokens =
                serde_json::from_str(&value).context("saved Nexus token record is invalid")?;
            if tokens.access_token.trim().is_empty() {
                bail!("saved Nexus token record contains an empty access token");
            }
            Ok(Some(tokens))
        }
        Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(error).context("reading Nexus tokens from the OS credential store"),
    }
}

fn save_tokens(tokens: &Tokens) -> Result<()> {
    credential()?
        .set_password(&serde_json::to_string(tokens)?)
        .context("saving Nexus tokens to the OS credential store")
}

pub fn logout() -> Result<()> {
    match credential()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(error) => return Err(error).context("removing Nexus tokens from the OS credential store"),
    }
    crate::secrets::delete_nexus_api_key()?;
    Ok(())
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn random_urlsafe(bytes: usize) -> Result<String> {
    let mut value = vec![0u8; bytes];
    SystemRandom::new()
        .fill(&mut value)
        .map_err(|_| anyhow::anyhow!("secure random generation failed"))?;
    Ok(URL_SAFE_NO_PAD.encode(value))
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()).as_ref())
}

fn http_client() -> Result<&'static reqwest::Client> {
    static CLIENT: OnceLock<std::result::Result<reqwest::Client, String>> = OnceLock::new();
    match CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            // Never forward an API key or bearer token to a redirect target.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| error.to_string())
    }) {
        Ok(client) => Ok(client),
        Err(error) => bail!("could not initialise the Nexus HTTP client: {error}"),
    }
}

fn identify_application(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    request
        .header("Application-Name", APP_NAME)
        .header("Application-Version", APP_VERSION)
        .header(reqwest::header::USER_AGENT, format!("FerrumLauncher/{APP_VERSION}"))
        .header(reqwest::header::ACCEPT, "application/json")
}

fn response_detail(body: &[u8]) -> String {
    if let Ok(value) = serde_json::from_slice::<Value>(body) {
        for key in ["error_description", "message", "errorMessage", "error"] {
            if let Some(message) = value.get(key).and_then(Value::as_str) {
                if !message.trim().is_empty() {
                    return message.chars().take(300).collect();
                }
            }
        }
    }
    String::from_utf8_lossy(body).chars().take(300).collect()
}

async fn response_json(mut response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    if response.content_length().is_some_and(|length| length > MAX_RESPONSE_BYTES as u64) {
        bail!("Nexus response exceeded the {} MiB safety limit", MAX_RESPONSE_BYTES / 1024 / 1024);
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.context("reading Nexus response body")? {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            bail!("Nexus response exceeded the {} MiB safety limit", MAX_RESPONSE_BYTES / 1024 / 1024);
        }
        body.extend_from_slice(&chunk);
    }

    if !status.is_success() {
        let detail = response_detail(&body);
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            match retry_after {
                Some(delay) => bail!("Nexus rate limit reached (HTTP 429). Retry-After: {delay}. Ferrum did not retry automatically."),
                None => bail!("Nexus rate limit reached (HTTP 429). Reduce request frequency; Ferrum did not retry automatically."),
            }
        }
        if status == reqwest::StatusCode::UNAUTHORIZED {
            bail!("Nexus rejected the saved credentials (HTTP 401): {detail}");
        }
        bail!("Nexus returned HTTP {status}: {detail}");
    }

    serde_json::from_slice(&body).context("Nexus returned invalid JSON")
}

fn api_url(path: &str) -> Result<Url> {
    let path = path.strip_prefix('/').unwrap_or(path);
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('?')
        || path.contains('#')
        || path.contains('\\')
    {
        bail!("Nexus API path must be a non-empty relative path without query or fragment");
    }
    for segment in path.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || !segment.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
            })
        {
            bail!("Nexus API path contains an invalid or unsafe segment");
        }
    }
    let url = Url::parse(&format!("https://api.nexusmods.com/v1/{path}"))?;
    if url.scheme() != "https"
        || url.host_str() != Some("api.nexusmods.com")
        || !url.path().starts_with("/v1/")
    {
        bail!("refusing to send Nexus credentials outside the official REST API origin");
    }
    Ok(url)
}

async fn wait_for_api_slot() {
    static NEXT_SLOT: OnceLock<Mutex<Instant>> = OnceLock::new();
    let limiter = NEXT_SLOT.get_or_init(|| Mutex::new(Instant::now()));
    let mut next = limiter.lock().await;
    let now = Instant::now();
    let slot = if *next > now { *next } else { now };
    *next = slot + API_REQUEST_INTERVAL;
    let delay = slot.saturating_duration_since(now);
    drop(next);
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
}

async fn api_get_with_key(url: &Url, api_key: &str) -> Result<Value> {
    wait_for_api_slot().await;
    let response = identify_application(http_client()?.get(url.clone()))
        .header("APIKEY", api_key)
        .send()
        .await
        .context("requesting Nexus Mods REST API with the locally stored API key")?;
    response_json(response).await
}

async fn exchange_token(token_url: &Url, form: &[(&str, &str)]) -> Result<Tokens> {
    let response = identify_application(http_client()?.post(token_url.clone()))
        .form(form)
        .send()
        .await
        .context("requesting a Nexus OAuth token")?;
    let value = response_json(response).await?;
    let mut tokens: Tokens =
        serde_json::from_value(value).context("Nexus token response was not valid OAuth JSON")?;
    if tokens.access_token.trim().is_empty() {
        bail!("Nexus returned an empty access token");
    }
    if !tokens.token_type.is_empty() && !tokens.token_type.eq_ignore_ascii_case("bearer") {
        bail!("Nexus returned an unsupported OAuth token type");
    }
    tokens.token_type = "Bearer".to_string();
    tokens.obtained_at = now_unix();
    tokens.token_url = Some(token_url.to_string());
    Ok(tokens)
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
    command
        // The review-only personal API key must never be inherited by a browser
        // launcher process, even when Ferrum itself was started from that shell.
        .env_remove("FERRUM_NEXUS_TEST_API_KEY")
        .spawn()
        .context("could not open the Nexus authorisation page")?;
    Ok(())
}

async fn callback_response(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    body: &str,
) -> Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    Ok(())
}

async fn read_callback_request(stream: &mut tokio::net::TcpStream) -> Result<String> {
    let mut request = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            bail!("Nexus callback connection closed before sending an HTTP request");
        }
        request.extend_from_slice(&chunk[..read]);
        if request.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if request.len() > 8192 {
            bail!("Nexus OAuth callback request headers exceeded the safety limit");
        }
    }
    String::from_utf8(request).context("Nexus callback request was not valid HTTP text")
}

async fn receive_authorisation_code(
    listener: TcpListener,
    callback_base: Url,
    expected_state: String,
) -> Result<String> {
    tokio::time::timeout(CALLBACK_TIMEOUT, async move {
        loop {
            let (mut stream, peer) = listener.accept().await?;
            if !peer.ip().is_loopback() {
                continue;
            }

            let request = read_callback_request(&mut stream).await?;
            let line = request.lines().next().unwrap_or_default();
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or_default();
            let target = parts.next().unwrap_or_default();

            if method != "GET" || !target.starts_with('/') || target.starts_with("//") {
                callback_response(&mut stream, "400 Bad Request", "Invalid callback request.").await?;
                continue;
            }

            let callback = match callback_base.join(target) {
                Ok(url) => url,
                Err(_) => {
                    callback_response(&mut stream, "400 Bad Request", "Invalid callback URL.").await?;
                    continue;
                }
            };
            if callback.scheme() != callback_base.scheme()
                || callback.host_str() != callback_base.host_str()
                || callback.port() != callback_base.port()
                || callback.path() != callback_base.path()
                || callback.fragment().is_some()
            {
                callback_response(&mut stream, "404 Not Found", "Callback path not found.").await?;
                continue;
            }

            let mut code = None;
            let mut state = None;
            let mut oauth_error = None;
            for (key, value) in callback.query_pairs() {
                match key.as_ref() {
                    "code" => code = Some(value.into_owned()),
                    "state" => state = Some(value.into_owned()),
                    "error" => oauth_error = Some(value.into_owned()),
                    _ => {}
                }
            }

            if state.as_deref() != Some(expected_state.as_str()) {
                callback_response(&mut stream, "400 Bad Request", "Nexus authorisation state did not match.").await?;
                bail!("Nexus OAuth state validation failed");
            }
            if let Some(error) = oauth_error {
                callback_response(&mut stream, "400 Bad Request", "Nexus authorisation failed. Return to Ferrum.").await?;
                bail!("Nexus authorisation failed: {}", error.chars().take(120).collect::<String>());
            }
            let code = code.context("Nexus callback did not include an authorisation code")?;
            if code.is_empty() {
                callback_response(&mut stream, "400 Bad Request", "Nexus did not return an authorisation code.").await?;
                bail!("Nexus callback returned an empty authorisation code");
            }
            callback_response(
                &mut stream,
                "200 OK",
                "Nexus authorisation received. You can close this tab and return to Ferrum.",
            )
            .await?;
            return Ok::<String, anyhow::Error>(code);
        }
    })
    .await
    .context("Nexus authorisation timed out after five minutes")?
}

pub async fn login() -> Result<Tokens> {
    let config = Config::from_env()?;
    let verifier = random_urlsafe(64)?;
    let state = random_urlsafe(32)?;
    let challenge = pkce_challenge(&verifier);
    let mut authorization = config.authorize_url.clone();
    {
        let mut query = authorization.query_pairs_mut();
        query
            .append_pair("response_type", "code")
            .append_pair("client_id", &config.client_id)
            .append_pair("redirect_uri", config.redirect_uri.as_str())
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);
        if !config.scope.is_empty() {
            query.append_pair("scope", &config.scope);
        }
    }

    let listener = TcpListener::bind((
        config.redirect_uri.host_str().unwrap_or("127.0.0.1"),
        config.redirect_uri.port().context("Nexus callback URI has no port")?,
    ))
    .await
    .with_context(|| format!("could not bind the registered callback {}", config.redirect_uri))?;

    let callback_task = tokio::spawn(receive_authorisation_code(
        listener,
        config.redirect_uri.clone(),
        state,
    ));
    if let Err(error) = open_browser(authorization.as_str()).await {
        callback_task.abort();
        let _ = callback_task.await;
        return Err(error);
    }
    let code = callback_task
        .await
        .context("Nexus OAuth callback task failed")??;

    let form = [
        ("grant_type", "authorization_code"),
        ("client_id", config.client_id.as_str()),
        ("code", code.as_str()),
        ("redirect_uri", config.redirect_uri.as_str()),
        ("code_verifier", verifier.as_str()),
    ];
    let mut tokens = exchange_token(&config.token_url, &form).await?;
    tokens.client_id = Some(config.client_id);
    tokens.token_url = Some(config.token_url.to_string());
    save_tokens(&tokens)?;
    Ok(tokens)
}

fn token_is_expiring(tokens: &Tokens) -> bool {
    match tokens.expires_in {
        Some(lifetime) => {
            tokens.obtained_at == 0
                || now_unix() >= tokens.obtained_at.saturating_add(lifetime.saturating_sub(TOKEN_REFRESH_SKEW_SECS))
        }
        None => false,
    }
}

async fn refresh_tokens(rejected_token: Option<&str>) -> Result<Option<Tokens>> {
    static REFRESH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let lock = REFRESH_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock().await;

    let current = load_tokens()?.context("not connected to Nexus Mods; sign in first")?;
    if let Some(rejected) = rejected_token {
        // Another concurrent request may already have replaced this token.
        if current.access_token != rejected {
            return Ok(Some(current));
        }
    } else if !token_is_expiring(&current) {
        return Ok(Some(current));
    }

    let Some(refresh_token) = current.refresh_token.as_deref() else {
        return Ok(None);
    };

    let (client_id, token_url) = match (&current.client_id, &current.token_url) {
        (Some(client_id), Some(token_url)) => (
            client_id.clone(),
            validate_oauth_endpoint(token_url, "saved Nexus token URL", "/oauth/token")?,
        ),
        _ => {
            let config = Config::from_env()?;
            (config.client_id, config.token_url)
        }
    };

    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", client_id.as_str()),
        ("refresh_token", refresh_token),
    ];
    let mut renewed = exchange_token(&token_url, &form).await?;
    if renewed.refresh_token.is_none() {
        renewed.refresh_token = current.refresh_token.clone();
    }
    renewed.client_id = Some(client_id);
    renewed.token_url = Some(token_url.to_string());
    if renewed.scope.is_none() {
        renewed.scope = current.scope;
    }
    save_tokens(&renewed)?;
    Ok(Some(renewed))
}

async fn current_oauth_tokens() -> Result<Tokens> {
    let tokens = load_tokens()?.context("not connected to Nexus Mods; sign in first")?;
    if !token_is_expiring(&tokens) {
        return Ok(tokens);
    }
    refresh_tokens(None)
        .await?
        .context("the Nexus access token has expired and no refresh token is available; run nexus-login again")
}

async fn oauth_get(url: &Url) -> Result<Value> {
    let tokens = current_oauth_tokens().await?;
    wait_for_api_slot().await;
    let response = identify_application(http_client()?.get(url.clone()))
        .bearer_auth(&tokens.access_token)
        .send()
        .await
        .context("requesting an authenticated Nexus endpoint")?;

    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        let rejected = tokens.access_token.clone();
        if let Some(renewed) = refresh_tokens(Some(&rejected)).await? {
            wait_for_api_slot().await;
            let retry = identify_application(http_client()?.get(url.clone()))
                .bearer_auth(&renewed.access_token)
                .send()
                .await
                .context("retrying a Nexus request with the refreshed OAuth token")?;
            return response_json(retry).await;
        }
    }
    response_json(response).await
}

async fn get_authenticated_json(url: &Url) -> Result<Value> {
    if let Some(api_key) = crate::secrets::get_nexus_api_key()? {
        return api_get_with_key(url, &api_key).await;
    }
    oauth_get(url).await
}

async fn get_json(path: &str) -> Result<Value> {
    let url = api_url(path)?;
    get_authenticated_json(&url).await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NxmDownloadAuth {
    pub key: Option<String>,
    pub expires: Option<u64>,
}

fn parse_nxm_download_auth(
    raw: Option<&str>,
    game_domain: &str,
    mod_id: u64,
    file_id: u64,
) -> Result<NxmDownloadAuth> {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(NxmDownloadAuth { key: None, expires: None });
    };
    if raw.len() > 8192 || raw.chars().any(char::is_control) {
        bail!("Nexus Download with Manager link is invalid or too large");
    }
    let url = Url::parse(raw).context("could not parse the Nexus Download with Manager link")?;
    if url.scheme() != "nxm"
        || url.host_str() != Some(game_domain)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        bail!("Download with Manager link does not belong to the selected Nexus game");
    }
    let segments: Vec<_> = url.path_segments()
        .context("Download with Manager link has no path")?
        .collect();
    if segments.len() != 4
        || segments[0] != "mods"
        || segments[1] != mod_id.to_string()
        || segments[2] != "files"
        || segments[3] != file_id.to_string()
    {
        bail!("Download with Manager link does not match the selected Nexus mod and file");
    }

    let mut key = None;
    let mut expires = None;
    for (name, value) in url.query_pairs() {
        match name.as_ref() {
            "key" => {
                if key.is_some() {
                    bail!("Download with Manager link contains duplicate key parameters");
                }
                let value = value.into_owned();
                if value.is_empty() || value.len() > 2048 || value.chars().any(char::is_control) {
                    bail!("Download with Manager link contains an invalid key");
                }
                key = Some(value);
            }
            "expires" => {
                if expires.is_some() {
                    bail!("Download with Manager link contains duplicate expiry parameters");
                }
                let parsed = value.parse::<u64>()
                    .context("Download with Manager link contains an invalid expiry time")?;
                if parsed <= now_unix() {
                    bail!("Download with Manager link has expired; copy a fresh link from Nexus");
                }
                expires = Some(parsed);
            }
            _ => {}
        }
    }

    match (&key, expires) {
        (Some(_), Some(_)) | (None, None) => {}
        _ => bail!("Download with Manager link must contain both key and expires parameters"),
    }
    Ok(NxmDownloadAuth { key, expires })
}

/// Request the signed Nexus file mirrors for one user-selected file. Returned
/// URLs are crate-private and must never be sent to a module or written to logs.
pub(crate) async fn download_urls(
    game_domain: &str,
    mod_id: u64,
    file_id: u64,
    nxm_link: Option<&str>,
) -> Result<Vec<String>> {
    let domain = validate_game_domain(game_domain)?;
    if mod_id == 0 || file_id == 0 {
        bail!("Nexus mod and file IDs must be positive integers");
    }
    let auth = parse_nxm_download_auth(nxm_link, &domain, mod_id, file_id)?;
    let mut url = api_url(&format!(
        "games/{domain}/mods/{mod_id}/files/{file_id}/download_link"
    ))?;
    if let (Some(key), Some(expires)) = (auth.key.as_deref(), auth.expires) {
        url.query_pairs_mut()
            .append_pair("key", key)
            .append_pair("expires", &expires.to_string());
    }
    // Download-link query parameters may contain the user's short-lived NXM key.
    // Require a saved Nexus API key and redact the transport error so the query
    // string can never appear in a reqwest error chain.
    let api_key = crate::secrets::get_nexus_api_key()?
        .context("connect a Nexus account before requesting an archive download")?;
    wait_for_api_slot().await;
    let response = identify_application(http_client()?.get(url))
        .header("APIKEY", api_key)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("the Nexus download-link request failed before an HTTP response was received"))?;
    let response = response_json(response).await?;

    let candidates = response.as_array()
        .or_else(|| response.get("download_links").and_then(Value::as_array))
        .cloned()
        .unwrap_or_else(|| {
            response.get("download_link").cloned()
                .into_iter().collect()
        });
    if candidates.is_empty() {
        bail!("Nexus did not return any download mirrors for the selected file");
    }
    if candidates.len() > 10 {
        bail!("Nexus returned too many mirrors for one file request");
    }
    let mut urls = Vec::with_capacity(candidates.len());
    for candidate in &candidates {
        let raw = candidate
            .get("URI")
            .and_then(Value::as_str)
            .context("Nexus returned a download mirror without a URI")?;
        urls.push(validate_download_mirror(raw)?);
    }
    if urls.is_empty() {
        bail!("Nexus returned download mirrors in an unsupported format");
    }
    Ok(urls)
}

/// Signed archive mirrors are bearer-like download capabilities. Keep them
/// HTTPS-only and reject malformed origins before any downstream downloader
/// can open them. Callers must not log or persist these URLs.
fn validate_download_mirror(raw: &str) -> Result<String> {
    if raw.is_empty() || raw.len() > 8192 || raw.chars().any(char::is_control) {
        bail!("Nexus returned an invalid or oversized download mirror URL");
    }
    let url = Url::parse(raw).context("Nexus returned a malformed download mirror URL")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|port| port != 443)
        || url.fragment().is_some()
    {
        bail!("Nexus returned a download mirror that does not use a safe HTTPS URL");
    }
    Ok(url.to_string())
}


fn validate_game_domain(game_domain: &str) -> Result<String> {
    let domain = game_domain.trim().to_ascii_lowercase();
    if domain.is_empty()
        || domain.len() > 100
        || !domain.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        bail!("invalid Nexus game domain");
    }
    Ok(domain)
}

fn project_file_fields(value: &Value, fields: &[&str]) -> Value {
    let mut projected = serde_json::Map::new();
    if let Some(source) = value.as_object() {
        for field in fields {
            if let Some(value) = source.get(*field) {
                projected.insert((*field).to_string(), value.clone());
            }
        }
    }
    Value::Object(projected)
}

/// Return only the metadata needed by Ferrum's file-list and update-chain UI.
/// In particular, this projection never returns download URLs or other opaque
/// link data. Downloads must be a separate user-triggered operation.
fn project_mod_file_catalog(value: Value) -> Result<Value> {
    const MAX_FILES: usize = 500;
    const FILE_FIELDS: &[&str] = &[
        "file_id",
        "category_id",
        "category_name",
        "name",
        "description",
        "version",
        "size",
        "size_kb",
        "file_name",
        "uploaded_timestamp",
        "uploaded_time",
        "mod_version",
        "is_primary",
    ];
    const UPDATE_FIELDS: &[&str] = &[
        "new_file_id",
        "new_file_name",
        "old_file_id",
        "old_file_name",
        "uploaded_timestamp",
        "uploaded_time",
    ];

    let object = value
        .as_object()
        .context("Nexus returned an invalid mod-file catalog")?;
    let files = object
        .get("files")
        .and_then(Value::as_array)
        .context("Nexus mod-file response did not contain a files array")?;
    if files.len() > MAX_FILES {
        bail!("Nexus returned too many file entries for a single mod request");
    }
    let updates = object
        .get("file_updates")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if updates.len() > MAX_FILES {
        bail!("Nexus returned too many update-chain entries for a single mod request");
    }

    let projected_files: Vec<Value> = files.iter().map(|file| {
        let mut projected = project_file_fields(file, FILE_FIELDS);
        let size_kb = file.get("size_kb").and_then(Value::as_f64)
            .or_else(|| file.get("size").and_then(Value::as_f64));
        if let Some(size_kb) = size_kb.filter(|size| size.is_finite() && *size > 0.0) {
            let bytes = (size_kb * 1024.0).round();
            if bytes <= u64::MAX as f64 {
                projected["size_in_bytes"] = Value::from(bytes as u64);
            }
        }
        projected
    }).collect();

    Ok(serde_json::json!({
        "files": projected_files,
        "file_updates": updates.iter().map(|item| project_file_fields(item, UPDATE_FIELDS)).collect::<Vec<_>>()
    }))
}

/// List a mod's files. Call only in response to an explicit user request; do
/// not use this helper to crawl or mirror mod catalogues.
pub async fn mod_files(game_domain: &str, mod_id: u64) -> Result<Value> {
    let domain = validate_game_domain(game_domain)?;
    if mod_id == 0 {
        bail!("invalid Nexus mod ID");
    }
    let response = get_json(&format!("games/{domain}/mods/{mod_id}/files")).await?;
    project_mod_file_catalog(response)
}

async fn validate_api_key(api_key: &str) -> Result<Identity> {
    let value = api_get_with_key(&api_url("users/validate")?, api_key).await?;
    Ok(Identity::from_value(&value))
}

/// Read the personal API key from a shell environment variable, validate it
/// against Nexus, then store it locally for the application-review build.
#[cfg(feature = "nexus-testing-personal-api-key")]
pub async fn set_test_api_key() -> Result<Identity> {
    let api_key = env::var("FERRUM_NEXUS_TEST_API_KEY")
        .context("set FERRUM_NEXUS_TEST_API_KEY in the environment for this one command; do not put the key in command arguments")?;
    let api_key = api_key.trim();
    if api_key.is_empty() {
        bail!("FERRUM_NEXUS_TEST_API_KEY is empty");
    }
    let identity = validate_api_key(api_key).await?;
    crate::secrets::set_nexus_api_key(api_key)?;
    Ok(identity)
}

pub async fn whoami() -> Result<Option<String>> {
    if let Some(api_key) = crate::secrets::get_nexus_api_key()? {
        let identity = validate_api_key(&api_key).await?;
        return Ok(Some(identity.username));
    }

    if load_tokens()?.is_none() {
        return Ok(None);
    }

    let tokens = current_oauth_tokens().await?;
    let host = tokens
        .token_url
        .as_deref()
        .and_then(|value| Url::parse(value).ok())
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| "users.nexusmods.com".to_string());
    let userinfo = Url::parse(&format!("https://{host}/oauth/userinfo"))?;
    let value = oauth_get(&userinfo).await?;
    Ok(Some(Identity::from_value(&value).username))
}

#[derive(Debug, PartialEq, Eq)]
enum SsoMessage {
    ConnectionToken(String),
    ApiKey(String),
}

fn validate_sso_slug(raw: &str) -> Result<String> {
    let slug = raw.trim();
    if slug.is_empty()
        || slug.len() > 128
        || !slug.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
        })
    {
        bail!("the Nexus application slug is missing or invalid");
    }
    Ok(slug.to_string())
}

fn configured_sso_slug() -> Result<String> {
    let runtime = env::var("FERRUM_NEXUS_SSO_SLUG")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let embedded = option_env!("FERRUM_NEXUS_SSO_SLUG")
        .filter(|value| !value.trim().is_empty());
    let slug = runtime
        .as_deref()
        .or(embedded)
        .context("Nexus has not issued Ferrum its registered SSO application slug yet")?;
    validate_sso_slug(slug)
}

/// Whether the registered Nexus SSO application slug is available at runtime
/// or was embedded into this build by the release pipeline.
pub fn sso_is_configured() -> bool {
    configured_sso_slug().is_ok()
}

fn random_uuid_v4() -> Result<String> {
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("secure random UUID generation failed"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11],
        bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

fn sso_handshake_message(request_id: &str, connection_token: Option<&str>) -> Value {
    serde_json::json!({
        "id": request_id,
        "token": connection_token,
        "protocol": 2
    })
}

fn parse_sso_message(raw: &str) -> Result<SsoMessage> {
    if raw.len() > SSO_MAX_MESSAGE_BYTES {
        bail!("Nexus SSO sent a message larger than the safety limit");
    }

    let value: Value =
        serde_json::from_str(raw).context("Nexus SSO returned malformed JSON")?;
    let success = value
        .get("success")
        .and_then(Value::as_bool)
        .context("Nexus SSO response did not include a success flag")?;
    if !success {
        let detail = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Nexus rejected the SSO request");
        let detail: String = detail
            .chars()
            .filter(|character| !character.is_control())
            .take(240)
            .collect();
        bail!("Nexus SSO failed: {detail}");
    }

    let data = value
        .get("data")
        .and_then(Value::as_object)
        .context("Nexus SSO success response did not contain a data object")?;

    if let Some(token) = data.get("connection_token").and_then(Value::as_str) {
        let token = token.trim();
        if token.is_empty()
            || token.len() > 1024
            || token.chars().any(char::is_control)
        {
            bail!("Nexus SSO returned an invalid connection token");
        }
        return Ok(SsoMessage::ConnectionToken(token.to_string()));
    }

    if let Some(api_key) = data.get("api_key").and_then(Value::as_str) {
        let api_key = api_key.trim();
        if api_key.is_empty()
            || api_key.len() > 4096
            || api_key.chars().any(char::is_control)
        {
            bail!("Nexus SSO returned an invalid API key");
        }
        return Ok(SsoMessage::ApiKey(api_key.to_string()));
    }

    bail!("Nexus SSO returned an unrecognised protocol-2 message");
}

fn sso_retry_delay(reconnects: usize) -> Duration {
    Duration::from_secs((1 + reconnects / 3).min(5) as u64)
}

/// Complete Nexus's registered-application SSO protocol 2 login.
///
/// The request ID and connection token are retained only for this in-memory
/// session. Reconnects reuse both values as required by Nexus. The API key is
/// validated against the Nexus REST API before it is persisted locally.
pub async fn login_sso() -> Result<Identity> {
    let slug = configured_sso_slug()?;
    let request_id = random_uuid_v4()?;
    let mut authorise_url = Url::parse("https://www.nexusmods.com/sso")?;
    authorise_url
        .query_pairs_mut()
        .append_pair("id", &request_id)
        .append_pair("application", &slug);

    let deadline = Instant::now() + SSO_LOGIN_TIMEOUT;
    let mut connection_token: Option<String> = None;
    let mut browser_opened = false;
    let mut reconnects = 0usize;

    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            bail!("Nexus SSO timed out before account authorisation completed");
        }

        let connect_for = remaining.min(Duration::from_secs(25));
        let connection = tokio::time::timeout(
            connect_for,
            connect_async(SSO_ENDPOINT),
        )
        .await;

        let (mut socket, _) = match connection {
            Ok(Ok(connection)) => connection,
            Ok(Err(_)) | Err(_) => {
                reconnects += 1;
                if reconnects > SSO_MAX_RECONNECTS {
                    bail!("Could not maintain a connection to Nexus SSO after repeated attempts");
                }
                tokio::time::sleep(sso_retry_delay(reconnects)).await;
                continue;
            }
        };

        let hello = sso_handshake_message(&request_id, connection_token.as_deref());

        if socket
            .send(Message::Text(hello.to_string().into()))
            .await
            .is_err()
        {
            reconnects += 1;
            if reconnects > SSO_MAX_RECONNECTS {
                bail!("Could not send the Nexus SSO protocol-2 handshake");
            }
            tokio::time::sleep(sso_retry_delay(reconnects)).await;
            continue;
        }

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                bail!("Nexus SSO timed out before account authorisation completed");
            }
            let wait_for = remaining.min(SSO_READ_INTERVAL);

            match tokio::time::timeout(wait_for, socket.next()).await {
                Err(_) => {
                    // Keep the session alive while the user completes browser approval.
                    if socket.send(Message::Ping(Default::default())).await.is_err() {
                        break;
                    }
                }
                Ok(None) | Ok(Some(Err(_))) => {
                    break;
                }
                Ok(Some(Ok(Message::Close(_)))) => {
                                        break;
                }
                Ok(Some(Ok(Message::Ping(payload)))) => {
                    if socket.send(Message::Pong(payload)).await.is_err() {
                                                break;
                    }
                }
                Ok(Some(Ok(Message::Pong(_)))) => {}
                Ok(Some(Ok(Message::Text(text)))) => {
                    match parse_sso_message(text.as_str())? {
                        SsoMessage::ConnectionToken(token) => {
                            connection_token = Some(token);
                            if !browser_opened {
                                open_browser(authorise_url.as_str()).await?;
                                browser_opened = true;
                            }
                        }
                        SsoMessage::ApiKey(api_key) => {
                            let identity = validate_api_key(&api_key)
                                .await
                                .context("Nexus SSO returned a key that could not be validated")?;
                            crate::secrets::set_nexus_api_key(&api_key)?;
                            let _ = socket.send(Message::Close(None)).await;
                            return Ok(identity);
                        }
                    }
                }
                Ok(Some(Ok(Message::Binary(_)))) => {
                    bail!("Nexus SSO returned an unsupported binary protocol message");
                }
                Ok(Some(Ok(Message::Frame(_)))) => {}
            }
        }

        // The only normal exit from the receive loop is a lost/closed socket;
        // successful authorisation returns above and protocol errors propagate.
        reconnects += 1;
        if reconnects > SSO_MAX_RECONNECTS {
            bail!("Nexus SSO disconnected too many times while waiting for approval");
        }
        tokio::time::sleep(sso_retry_delay(reconnects)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nexus_sso_slug_is_validated_before_browser_redirect() {
        assert_eq!(validate_sso_slug("ferrum-launcher").unwrap(), "ferrum-launcher");
        assert_eq!(validate_sso_slug("Ferrum_2.0").unwrap(), "Ferrum_2.0");
        assert!(validate_sso_slug("").is_err());
        assert!(validate_sso_slug("not a slug").is_err());
        assert!(validate_sso_slug("slug/redirect").is_err());
        assert!(validate_sso_slug(&"x".repeat(129)).is_err());
    }

    #[test]
    fn nexus_sso_protocol_two_handshake_uses_null_then_reused_connection_token() {
        let initial = sso_handshake_message("request-id", None);
        assert_eq!(initial["id"], "request-id");
        assert!(initial["token"].is_null());
        assert_eq!(initial["protocol"], 2);

        let reconnect = sso_handshake_message("request-id", Some("connection-token"));
        assert_eq!(reconnect["id"], "request-id");
        assert_eq!(reconnect["token"], "connection-token");
        assert_eq!(reconnect["protocol"], 2);
    }

    #[test]
    fn nexus_sso_protocol_two_connection_token_is_parsed() {
        let message = parse_sso_message(
            r#"{"success":true,"data":{"connection_token":"X5SjO3P4i8tiBgMdYVTCh3z57ZnWVK5z"},"error":null}"#,
        ).unwrap();
        assert_eq!(
            message,
            SsoMessage::ConnectionToken("X5SjO3P4i8tiBgMdYVTCh3z57ZnWVK5z".into())
        );
    }

    #[test]
    fn nexus_sso_protocol_two_application_key_is_parsed_without_logging_it() {
        let message = parse_sso_message(
            r#"{"success":true,"data":{"api_key":"A-valid-test-key"},"error":null}"#,
        ).unwrap();
        assert_eq!(message, SsoMessage::ApiKey("A-valid-test-key".into()));
    }

    #[test]
    fn nexus_sso_errors_and_unknown_messages_are_rejected() {
        assert!(parse_sso_message(
            r#"{"success":false,"data":null,"error":"User denied the request"}"#
        ).is_err());
        assert!(parse_sso_message(
            r#"{"success":true,"data":{"unexpected":"value"},"error":null}"#
        ).is_err());
        assert!(parse_sso_message(
            r#"{"success":true,"data":{"api_key":"bad\nkey"},"error":null}"#
        ).is_err());
        assert!(parse_sso_message(&" ".repeat(SSO_MAX_MESSAGE_BYTES + 1)).is_err());
    }

    #[test]
    fn nexus_sso_request_id_is_a_random_rfc4122_version_four_uuid() {
        let id = random_uuid_v4().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(id.as_bytes()[8], b'-');
        assert_eq!(id.as_bytes()[13], b'-');
        assert_eq!(id.as_bytes()[18], b'-');
        assert_eq!(id.as_bytes()[23], b'-');
        assert_eq!(id.as_bytes()[14], b'4');
        assert!(matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }

    #[test]
    fn api_requests_identify_ferrum_and_current_version() {
        let request = identify_application(
            reqwest::Client::new().get("https://api.nexusmods.com/v1/users/validate"),
        )
        .build()
        .expect("the static Nexus request should build");

        assert_eq!(request.headers().get("Application-Name").unwrap(), APP_NAME);
        assert_eq!(request.headers().get("Application-Version").unwrap(), APP_VERSION);
        assert_eq!(
            request.headers().get(reqwest::header::USER_AGENT).unwrap(),
            &format!("FerrumLauncher/{APP_VERSION}")
        );
        assert_eq!(
            request.headers().get(reqwest::header::ACCEPT).unwrap(),
            "application/json"
        );
    }

    #[test]
    fn pkce_challenge_matches_the_rfc_7636_s256_test_vector() {
        let challenge = pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(!challenge.contains('='));
    }

    #[test]
    fn oauth_endpoints_must_be_official_https_nexus_hosts() {
        assert!(validate_oauth_endpoint(
            "https://users.nexusmods.com/oauth/authorize",
            "authorize",
            "/oauth/authorize",
        ).is_ok());
        assert!(validate_oauth_endpoint(
            "https://users.nexusmods.dev/oauth/token",
            "token",
            "/oauth/token",
        ).is_ok());
        assert!(validate_oauth_endpoint(
            "https://example.com/oauth/token",
            "token",
            "/oauth/token",
        ).is_err());
        assert!(validate_oauth_endpoint(
            "http://users.nexusmods.com/oauth/token",
            "token",
            "/oauth/token",
        ).is_err());
        assert!(validate_oauth_endpoint(
            "https://users.nexusmods.com.evil.example/oauth/token",
            "token",
            "/oauth/token",
        ).is_err());
        assert!(validate_oauth_endpoint(
            "https://users.nexusmods.com/other",
            "token",
            "/oauth/token",
        ).is_err());
    }

    #[test]
    fn redirect_uri_must_be_registered_loopback_http() {
        assert!(validate_redirect_uri("http://127.0.0.1:43821/oauth/callback").is_ok());
        assert!(validate_redirect_uri("http://localhost:43821/oauth/callback").is_err());
        assert!(validate_redirect_uri("http://192.168.1.8:43821/oauth/callback").is_err());
        assert!(validate_redirect_uri("https://127.0.0.1:43821/oauth/callback").is_err());
        assert!(validate_redirect_uri("http://127.0.0.1/oauth/callback").is_err());
        assert!(validate_redirect_uri("http://127.0.0.1:0/oauth/callback").is_err());
    }

    #[test]
    fn nxm_download_auth_requires_a_link_matching_the_selected_lmp_file() {
        let link = "nxm://masseffectlegendaryedition/mods/2009/files/14807?key=download-key&expires=4102444800&user_id=123";
        let parsed = parse_nxm_download_auth(
            Some(link), "masseffectlegendaryedition", 2009, 14807
        ).unwrap();
        assert_eq!(parsed.key.as_deref(), Some("download-key"));
        assert_eq!(parsed.expires, Some(4102444800));
        assert_eq!(
            parse_nxm_download_auth(None, "masseffectlegendaryedition", 2009, 14807).unwrap(),
            NxmDownloadAuth { key: None, expires: None }
        );
    }

    #[test]
    fn nxm_download_auth_rejects_wrong_mod_wrong_file_and_expired_tokens() {
        let link = "nxm://masseffectlegendaryedition/mods/2009/files/14807?key=k&expires=4102444800";
        assert!(parse_nxm_download_auth(
            Some(link), "masseffectlegendaryedition", 1, 14807
        ).is_err());
        assert!(parse_nxm_download_auth(
            Some(link), "masseffectlegendaryedition", 2009, 14988
        ).is_err());
        assert!(parse_nxm_download_auth(
            Some("nxm://skyrim/mods/2009/files/14807?key=k&expires=4102444800"),
            "masseffectlegendaryedition", 2009, 14807
        ).is_err());
        assert!(parse_nxm_download_auth(
            Some("nxm://masseffectlegendaryedition/mods/2009/files/14807?key=k&expires=1"),
            "masseffectlegendaryedition", 2009, 14807
        ).is_err());
    }

    #[test]
    fn nexus_download_mirrors_must_be_safe_https_urls() {
        assert_eq!(
            validate_download_mirror("https://files.example.net/archive.zip?token=short-lived").unwrap(),
            "https://files.example.net/archive.zip?token=short-lived"
        );
        assert!(validate_download_mirror("http://files.example.net/archive.zip").is_err());
        assert!(validate_download_mirror("https://user:pass@files.example.net/archive.zip").is_err());
        assert!(validate_download_mirror("https://files.example.net:8443/archive.zip").is_err());
        assert!(validate_download_mirror("https://files.example.net/archive.zip#fragment").is_err());
        assert!(validate_download_mirror("https://files.example.net/archive.zip\n").is_err());
        assert!(validate_download_mirror(&format!("https://files.example.net/{}", "x".repeat(8200))).is_err());
    }

    #[test]
    fn nexus_download_mirror_lists_reject_any_invalid_entry() {
        let response = serde_json::json!([
            {"URI": "https://files.example.net/one.zip"},
            {"URI": "http://files.example.net/two.zip"}
        ]);
        let candidates = response.as_array().unwrap();
        let result: Result<Vec<String>> = candidates.iter().map(|candidate| {
            validate_download_mirror(candidate.get("URI").and_then(Value::as_str).unwrap_or_default())
        }).collect();
        assert!(result.is_err());
    }

    #[test]
    fn nxm_download_auth_requires_key_and_expiry_together() {
        assert!(parse_nxm_download_auth(
            Some("nxm://masseffectlegendaryedition/mods/2009/files/14807?key=only-key"),
            "masseffectlegendaryedition", 2009, 14807
        ).is_err());
        assert!(parse_nxm_download_auth(
            Some("nxm://masseffectlegendaryedition/mods/2009/files/14807?expires=4102444800"),
            "masseffectlegendaryedition", 2009, 14807
        ).is_err());
        assert!(parse_nxm_download_auth(
            Some("http://example.invalid/mods/2009/files/14807?key=k&expires=4102444800"),
            "masseffectlegendaryedition", 2009, 14807
        ).is_err());
    }

    #[test]
    fn mod_file_catalog_projection_keeps_only_user_facing_metadata() {
        let value = serde_json::json!({
            "files": [{
                "file_id": 14807,
                "name": "LMP 1.0.36",
                "version": "1.0.36",
                "category_name": "MAIN",
                "size_kb": 1024,
                "download_url": "https://cdn.invalid/secret",
                "content_preview_link": "https://cdn.invalid/preview"
            }],
            "file_updates": [{
                "old_file_id": 14807,
                "new_file_id": 14988,
                "old_file_name": "LMP 1.0.36",
                "new_file_name": "LMP 1.1",
                "download_url": "https://cdn.invalid/secret"
            }]
        });
        let projected = project_mod_file_catalog(value).unwrap();
        assert_eq!(projected["files"][0]["file_id"], 14807);
        assert_eq!(projected["files"][0]["version"], "1.0.36");
        assert!(projected["files"][0].get("download_url").is_none());
        assert!(projected["files"][0].get("content_preview_link").is_none());
        assert_eq!(projected["file_updates"][0]["new_file_id"], 14988);
        assert!(projected["file_updates"][0].get("download_url").is_none());
    }

    #[test]
    fn mod_file_catalog_projection_rejects_malformed_and_oversized_lists() {
        assert!(project_mod_file_catalog(serde_json::json!({})).is_err());
        let too_many = serde_json::json!({
            "files": vec![serde_json::json!({"file_id": 1}); 501],
            "file_updates": []
        });
        assert!(project_mod_file_catalog(too_many).is_err());
    }

    #[test]
    fn game_domains_are_normalised_and_confined() {
        assert_eq!(validate_game_domain("MassEffectLegendaryEdition").unwrap(), "masseffectlegendaryedition");
        assert!(validate_game_domain("").is_err());
        assert!(validate_game_domain("mass-effect/../users").is_err());
        assert!(validate_game_domain("example.com").is_err());
        assert!(validate_game_domain("mass_effect").is_err());
    }

    #[test]
    fn api_paths_cannot_change_origin_or_escape_v1() {
        assert!(api_url("games/skyrim/mods/1.json").is_ok());
        assert!(api_url("/users/validate").is_ok());
        assert!(api_url("../users/validate").is_err());
        assert!(api_url("games//mods").is_err());
        assert!(api_url("https://example.com").is_err());
        assert!(api_url("users/validate?x=1").is_err());
        assert!(api_url("users/%2e%2e/validate").is_err());
    }

    #[test]
    fn token_expiry_uses_a_refresh_skew() {
        let mut tokens = Tokens {
            access_token: "access".into(),
            refresh_token: Some("refresh".into()),
            token_type: "Bearer".into(),
            expires_in: Some(300),
            scope: None,
            obtained_at: now_unix(),
            client_id: None,
            token_url: None,
        };
        assert!(!token_is_expiring(&tokens));
        tokens.obtained_at = now_unix().saturating_sub(250);
        assert!(token_is_expiring(&tokens));
    }
}
