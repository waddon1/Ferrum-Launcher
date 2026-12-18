//! Lightweight Minecraft Java profile skin upload and reset support.
use anyhow::{bail, Context, Result};
use std::path::Path;

pub async fn upload(path: &str, slim: bool) -> Result<String> {
    let account = crate::auth::session().await.context("sign in with Microsoft before changing your skin")?;
    let bytes = std::fs::read(path).with_context(|| format!("could not read skin file: {path}"))?;
    if image::guess_format(&bytes).context("could not identify the skin image format")? != image::ImageFormat::Png { bail!("Minecraft skins must be PNG files"); }
    let decoded = image::load_from_memory(&bytes).context("the selected file is not a valid PNG image")?;
    if decoded.width() != 64 || decoded.height() != 64 { bail!("Minecraft skins must be PNG images measuring exactly 64 × 64 pixels"); }
    if !Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("png")) { bail!("choose a PNG skin file"); }
    let boundary = "----Waddon1LauncherSkinUploadBoundary";
    let mut body = Vec::with_capacity(bytes.len() + 512);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n", if slim { "SLIM" } else { "CLASSIC" }).as_bytes());
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = crate::util::http().put("https://api.minecraftservices.com/minecraft/profile/skins").bearer_auth(account.mc_token).header("Content-Type", format!("multipart/form-data; boundary={boundary}")).body(body).send().await.context("could not upload the skin to Minecraft Services")?;
    let status = response.status();
    if !status.is_success() { let detail = response.text().await.unwrap_or_default(); bail!("Minecraft rejected the skin upload (HTTP {}): {}", status.as_u16(), detail.chars().take(240).collect::<String>()); }
    Ok("Minecraft skin uploaded successfully. It may take a few minutes to appear in-game.".into())
}

pub async fn reset() -> Result<String> {
    let account = crate::auth::session().await.context("sign in with Microsoft before changing your skin")?;
    let response = crate::util::http().delete("https://api.minecraftservices.com/minecraft/profile/skins/active").bearer_auth(account.mc_token).send().await.context("could not reset the Minecraft skin")?;
    let status = response.status();
    if !status.is_success() { let detail = response.text().await.unwrap_or_default(); bail!("Minecraft rejected the skin reset (HTTP {}): {}", status.as_u16(), detail.chars().take(240).collect::<String>()); }
    Ok("Minecraft skin reset.".into())
}

/// An official cape owned by the signed-in Minecraft Java profile.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Cape {
    pub id: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub url: String,
}

#[derive(serde::Deserialize)]
struct Profile {
    #[serde(default)]
    capes: Vec<Cape>,
}

/// Retrieve capes owned by the currently authenticated Minecraft profile.
pub async fn owned_capes() -> Result<Vec<Cape>> {
    let account = crate::auth::session().await.context("sign in with Microsoft before managing capes")?;
    let response = crate::util::http()
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(account.mc_token)
        .send().await.context("could not retrieve your Minecraft profile")?;
    let status = response.status();
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        bail!("Minecraft profile request failed (HTTP {}): {}", status.as_u16(), detail.chars().take(240).collect::<String>());
    }
    let profile: Profile = response.json().await.context("Minecraft returned an invalid profile response")?;
    Ok(profile.capes)
}

/// Activate one of the cape IDs returned by the authenticated profile endpoint.
pub async fn activate_cape(cape_id: &str) -> Result<String> {
    let account = crate::auth::session().await.context("sign in with Microsoft before changing your cape")?;
    let response = crate::util::http()
        .put("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(account.mc_token)
        .json(&serde_json::json!({"capeId": cape_id}))
        .send().await.context("could not change the active Minecraft cape")?;
    let status = response.status();
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        bail!("Minecraft rejected the cape change (HTTP {}): {}", status.as_u16(), detail.chars().take(240).collect::<String>());
    }
    Ok("Minecraft cape changed successfully.".into())
}

/// Hide the currently active official cape without removing ownership.
pub async fn hide_cape() -> Result<String> {
    let account = crate::auth::session().await.context("sign in with Microsoft before changing your cape")?;
    let response = crate::util::http()
        .delete("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(account.mc_token)
        .send().await.context("could not hide the active Minecraft cape")?;
    let status = response.status();
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        bail!("Minecraft rejected the cape reset (HTTP {}): {}", status.as_u16(), detail.chars().take(240).collect::<String>());
    }
    Ok("Minecraft cape hidden.".into())
}
