//! Microsoft -> Xbox Live -> XSTS -> Minecraft Services login (OAuth device-code flow).

use crate::{events, util};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEVICE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub client_id: String,
    pub username: String,
    /// Undashed Minecraft profile UUID.
    pub uuid: String,
    pub refresh_token: String,
    pub mc_token: String,
    /// Unix seconds.
    pub mc_expires_at: u64,
}

#[derive(Deserialize)]
struct DeviceCode {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default)]
    interval: u64,
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn account_path() -> PathBuf {
    util::root().join("account.json")
}

pub fn load() -> Result<Option<Account>> {
    let data = match std::fs::read(account_path()) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("reading account.json"),
    };

    let encrypted = crate::secrets::is_encrypted_account(&data);
    let plaintext = if encrypted {
        crate::secrets::decrypt_account(&data)?
    } else {
        data
    };
    let account: Account = serde_json::from_slice(&plaintext)
        .context("account.json is corrupt; run `waddon1-launcher login`")?;

    // Migrate existing plaintext token files immediately after successfully reading them.
    if !encrypted {
        save(&account).context("encrypting the existing account.json; the original file is replaced only after encryption succeeds")?;
    }
    Ok(Some(account))
}

fn save(a: &Account) -> Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let root = util::root();
    std::fs::create_dir_all(&root)?;
    #[cfg(unix)]
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
    // Write to a private temp file first, then rename, so a crash never leaves a half-written token file.
    let tmp = root.join("account.json.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600); // tokens: owner-only
    let mut f = options.open(&tmp)?;
    let encrypted = crate::secrets::encrypt_account(&serde_json::to_vec(a)?)?;
    f.write_all(&encrypted)?;
    f.sync_all()?;
    std::fs::rename(&tmp, account_path())?;
    Ok(())
}

pub fn logout() -> Result<bool> {
    match std::fs::remove_file(account_path()) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// The Azure application (client) ID built into the launcher. It is a public identifier, not a secret.
const CLIENT_ID: &str = "4c29a12f-71de-4491-897a-9bccb85094d0";

/// The server's own explanation from an error body, whatever service sent it (Microsoft, Xbox or Minecraft).
fn brief(v: &Value) -> String {
    for key in [
        "errorMessage",
        "error_description",
        "Message",
        "message",
        "error",
        "errorType",
    ] {
        if let Some(s) = v[key].as_str().filter(|s| !s.trim().is_empty()) {
            return s.lines().next().unwrap_or(s).trim().to_string();
        }
    }
    let raw = v.to_string();
    if raw == "null" {
        "no details were given".to_string()
    } else {
        raw.chars().take(200).collect()
    }
}

/// A plain-language fix for the Azure app setup mistakes that Microsoft reports most often.
fn azure_hint(text: &str) -> &'static str {
    if text.contains("AADSTS7000218") || text.contains("invalid_client") {
        " In the Azure app's Authentication page, turn on \"Allow public client flows\"."
    } else if text.contains("AADSTS700016")
        || text.contains("AADSTS9002346")
        || text.contains("unauthorized_client")
    {
        " The Azure app must be set to accept personal Microsoft accounts (its \"Supported account types\")."
    } else {
        ""
    }
}

async fn post_json(url: &str, body: Value) -> Result<(u16, Value)> {
    let mut req = util::http().post(url).header("Accept", "application/json");
    if url.contains("xboxlive.com") {
        req = req.header("x-xbl-contract-version", "1");
    }
    let resp = req
        .json(&body)
        .send()
        .await
        .with_context(|| format!("POST {url}"))?;
    let status = resp.status().as_u16();
    let v = resp.json::<Value>().await.unwrap_or(Value::Null);
    Ok((status, v))
}

fn xsts_error(code: u64) -> &'static str {
    match code {
        2148916233 => {
            "this Microsoft account has no Xbox profile; sign in once at xbox.com to create one"
        }
        2148916235 => "Xbox Live is not available in your country/region",
        2148916236 | 2148916237 => "this account needs adult verification on the Xbox site",
        2148916238 => "this is a child account; it must be added to a Microsoft Family by an adult",
        _ => "Xbox Live rejected the sign-in",
    }
}

/// Microsoft access token -> (minecraft access token, expires_in secs, uuid, username)
async fn minecraft_login(ms_access: &str) -> Result<(String, u64, String, String)> {
    let (st, xbl) = post_json(
        "https://user.auth.xboxlive.com/user/authenticate",
        json!({
            "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")},
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }),
    )
    .await?;
    if st != 200 {
        events::say(format!(
            "[sign-in] Xbox Live step answered HTTP {st}: {xbl}"
        ));
        bail!("Xbox Live sign-in failed (HTTP {st}): {}", brief(&xbl));
    }
    let xbl_token = xbl["Token"]
        .as_str()
        .context("no Xbox Live token")?
        .to_string();

    let (st, xsts) = post_json(
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl_token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }),
    )
    .await?;
    if st != 200 {
        match xsts["XErr"].as_u64() {
            Some(code) => bail!("{} (XErr {code})", xsts_error(code)),
            None => {
                events::say(format!(
                    "[sign-in] Xbox security-token step answered HTTP {st}: {xsts}"
                ));
                bail!(
                    "Xbox security-token step failed (HTTP {st}): {}",
                    brief(&xsts)
                )
            }
        }
    }
    let xsts_token = xsts["Token"].as_str().context("no XSTS token")?;
    let uhs = xsts["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .context("no user hash")?;

    let (st, mc) = post_json(
        "https://api.minecraftservices.com/authentication/login_with_xbox",
        json!({"identityToken": format!("XBL3.0 x={uhs};{xsts_token}")}),
    )
    .await?;
    if st == 403 {
        bail!(
            "Mojang hasn't approved this Azure app yet (HTTP 403). Request approval at https://aka.ms/mce-reviewappid \
             with the app's client ID, tenant ID and your contact email, then try again. Offline mode works meanwhile."
        );
    }
    if st != 200 {
        events::say(format!(
            "[sign-in] Minecraft login step answered HTTP {st}: {mc}"
        ));
        bail!("Minecraft login failed (HTTP {st}): {}", brief(&mc));
    }
    let token = mc["access_token"]
        .as_str()
        .context("no Minecraft token")?
        .to_string();
    let expires_in = mc["expires_in"].as_u64().unwrap_or(86400);

    let resp = util::http()
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&token)
        .send()
        .await?;
    let status = resp.status().as_u16();
    if status == 404 {
        bail!("this Microsoft account does not own Minecraft: Java Edition");
    }
    let profile: Value = resp.json().await.unwrap_or(Value::Null);
    if status != 200 {
        events::say(format!(
            "[sign-in] Minecraft profile step answered HTTP {status}: {profile}"
        ));
        bail!(
            "Minecraft profile lookup failed (HTTP {status}): {}",
            brief(&profile)
        );
    }
    let uuid = profile["id"]
        .as_str()
        .context("profile has no id")?
        .to_string();
    let name = profile["name"]
        .as_str()
        .context("profile has no name")?
        .to_string();
    Ok((token, expires_in, uuid, name))
}

async fn account_from_ms(client_id: &str, access: &str, refresh: String) -> Result<Account> {
    let (mc_token, expires_in, uuid, username) = minecraft_login(access).await?;
    Ok(Account {
        client_id: client_id.to_string(),
        username,
        uuid,
        refresh_token: refresh,
        mc_token,
        mc_expires_at: now() + expires_in,
    })
}

pub async fn login() -> Result<Account> {
    login_with_device_code(|uri, code| events::device_code(&uri, &code)).await
}

/// Run Microsoft device-code sign-in and report the user-facing code as soon as it is available.
pub async fn login_with_device_code<F>(mut on_device_code: F) -> Result<Account>
where
    F: FnMut(String, String) + Send,
{
    let dc: DeviceCode = {
        let resp = util::http()
            .post(DEVICE_URL)
            .form(&[("client_id", CLIENT_ID), ("scope", SCOPE)])
            .send()
            .await
            .context("could not reach Microsoft to start the sign-in")?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            events::say(format!(
                "[sign-in] Microsoft device-code step answered HTTP {status}: {body}"
            ));
            bail!(
                "Microsoft refused to start the sign-in (HTTP {status}): {}.{}",
                brief(&parsed),
                azure_hint(&body)
            );
        }
        resp.json().await?
    };

    on_device_code(dc.verification_uri.clone(), dc.user_code.clone());
    events::say("Waiting for you to finish in the browser...");

    let deadline = now() + dc.expires_in;
    let mut interval = dc.interval.max(5);
    let tokens = loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if now() > deadline {
            bail!("the sign-in code expired; run `waddon1-launcher login` again");
        }
        let r: TokenResp = util::http()
            .post(TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", CLIENT_ID),
                ("device_code", dc.device_code.as_str()),
            ])
            .send()
            .await?
            .json()
            .await?;
        match r.error.as_deref() {
            None => break r,
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            Some(e) => {
                let desc = r.error_description.unwrap_or_default();
                events::say(format!(
                    "[sign-in] Microsoft token step answered {e}: {desc}"
                ));
                bail!(
                    "Microsoft sign-in failed ({e}): {}.{}",
                    desc.lines().next().unwrap_or_default().trim(),
                    azure_hint(&format!("{e} {desc}"))
                )
            }
        }
    };

    let access = tokens.access_token.context("no access token returned")?;
    let refresh = tokens.refresh_token.context("no refresh token returned")?;
    let acct = account_from_ms(CLIENT_ID, &access, refresh).await?;
    save(&acct)?;
    Ok(acct)
}

/// Returns a logged-in account with a valid Minecraft token, refreshing it if needed.
pub async fn session() -> Result<Account> {
    let acct =
        load()?.context("not logged in. Run `waddon1-launcher login`, or launch with --offline")?;
    if acct.mc_expires_at > now() + 300 {
        return Ok(acct);
    }
    events::say("Refreshing Microsoft session...");
    let r: TokenResp = util::http()
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", acct.client_id.as_str()),
            ("refresh_token", acct.refresh_token.as_str()),
            ("scope", SCOPE),
        ])
        .send()
        .await?
        .json()
        .await?;
    if let Some(e) = r.error {
        bail!("session expired ({e}). Run `waddon1-launcher login` again");
    }
    let access = r.access_token.context("no access token returned")?;
    let refresh = r.refresh_token.unwrap_or(acct.refresh_token);
    let fresh = account_from_ms(&acct.client_id, &access, refresh).await?;
    save(&fresh)?;
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_client_id_is_a_guid() {
        // Guards against a typo when the ID is edited: 8-4-4-4-12 hex digits.
        let parts: Vec<&str> = CLIENT_ID.split('-').collect();
        assert_eq!(parts.len(), 5);
        for (part, len) in parts.iter().zip([8, 4, 4, 4, 12]) {
            assert_eq!(part.len(), len);
            assert!(part.chars().all(|c| c.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn errors_name_the_servers_own_explanation() {
        assert_eq!(
            brief(&json!({"errorMessage": "Invalid app registration"})),
            "Invalid app registration"
        );
        assert_eq!(
            brief(
                &json!({"error": "invalid_request", "error_description": "AADSTS900144: missing client_id\r\nTrace ID: x"})
            ),
            "AADSTS900144: missing client_id"
        );
        assert_eq!(
            brief(&json!({"Message": "", "XErr": 5})),
            "{\"Message\":\"\",\"XErr\":5}"
        );
        assert_eq!(brief(&Value::Null), "no details were given");
    }

    #[test]
    fn common_azure_mistakes_get_a_plain_hint() {
        assert!(
            azure_hint("AADSTS7000218: The request body must contain client_assertion")
                .contains("public client flows")
        );
        assert!(azure_hint("unauthorized_client").contains("personal Microsoft accounts"));
        assert!(azure_hint("AADSTS70043: something else").is_empty());
    }
}
