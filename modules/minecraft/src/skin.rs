//! Minecraft Java profile skin management.
use serde_json::{json,Value};
use std::path::Path;

pub async fn profile()->Result<Value,String> {
    let token=crate::auth::session_token().await?;
    let response=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?
        .get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(token).send().await.map_err(|e|format!("Minecraft profile request failed: {e}"))?;
    let status=response.status();let body:Value=response.json().await.unwrap_or(Value::Null);
    if !status.is_success(){return Err(format!("Minecraft profile request failed (HTTP {}): {}",status.as_u16(),body));}
    Ok(body)
}

pub async fn upload(path:&str,slim:bool)->Result<Value,String> {
    let token=crate::auth::session_token().await?;
    let path=Path::new(path);
    if path.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case("png")){return Err("Choose a PNG skin file.".into());}
    let bytes=std::fs::read(path).map_err(|e|format!("Could not read skin file: {e}"))?;
    if image::guess_format(&bytes).map_err(|e|format!("Could not identify skin image: {e}"))?!=image::ImageFormat::Png{return Err("Minecraft skins must be PNG images.".into());}
    let image=image::load_from_memory(&bytes).map_err(|e|format!("Invalid PNG skin: {e}"))?;
    if image.width()!=64||image.height()!=64{return Err("Minecraft skins must measure exactly 64 × 64 pixels.".into());}
    let boundary="----FerrumMinecraftSkinUpload";
    let mut body=Vec::with_capacity(bytes.len()+256);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n",if slim{"slim"}else{"classic"}).as_bytes());
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?
        .post("https://api.minecraftservices.com/minecraft/profile/skins").bearer_auth(token)
        .header("Content-Type",format!("multipart/form-data; boundary={boundary}")).body(body).send().await
        .map_err(|e|format!("Skin upload request failed: {e}"))?;
    let status=response.status();let detail=response.text().await.unwrap_or_default();
    if !status.is_success(){return Err(format!("Minecraft rejected the skin upload (HTTP {}): {}",status.as_u16(),detail.chars().take(240).collect::<String>()));}
    Ok(json!({"uploaded":true,"message":"Skin uploaded. It may take a few minutes to appear in-game."}))
}

pub async fn reset()->Result<Value,String> {
    let token=crate::auth::session_token().await?;
    let response=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?
        .delete("https://api.minecraftservices.com/minecraft/profile/skins/active").bearer_auth(token).send().await
        .map_err(|e|format!("Skin reset request failed: {e}"))?;
    let status=response.status();let detail=response.text().await.unwrap_or_default();
    if !status.is_success(){return Err(format!("Minecraft rejected the skin reset (HTTP {}): {}",status.as_u16(),detail.chars().take(240).collect::<String>()));}
    Ok(json!({"reset":true}))
}

pub async fn set_cape(cape_id:&str)->Result<Value,String> {
    if cape_id.trim().is_empty() || cape_id.len()>128 || !cape_id.bytes().all(|b|b.is_ascii_hexdigit()||b=='-') {
        return Err("Choose a valid cape ID from your Minecraft profile.".into());
    }
    let token=crate::auth::session_token().await?;
    let response=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?
        .put("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(token).json(&json!({"capeId":cape_id})).send().await
        .map_err(|e|format!("Cape change request failed: {e}"))?;
    let status=response.status();let detail=response.text().await.unwrap_or_default();
    if !status.is_success(){return Err(format!("Minecraft rejected the cape change (HTTP {}): {}",status.as_u16(),detail.chars().take(240).collect::<String>()));}
    Ok(json!({"changed":true,"cape_id":cape_id,"message":"Cape changed. It may take a few minutes to appear in-game."}))
}

pub async fn remove_cape()->Result<Value,String> {
    let token=crate::auth::session_token().await?;
    let response=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?
        .delete("https://api.minecraftservices.com/minecraft/profile/capes/active").bearer_auth(token).send().await
        .map_err(|e|format!("Cape removal request failed: {e}"))?;
    let status=response.status();let detail=response.text().await.unwrap_or_default();
    if !status.is_success(){return Err(format!("Minecraft rejected the cape removal (HTTP {}): {}",status.as_u16(),detail.chars().take(240).collect::<String>()));}
    Ok(json!({"removed":true}))
}


fn secure_texture_url(raw:&str)->Result<String,String> {
    let mut url=reqwest::Url::parse(raw).map_err(|_|"Minecraft returned an invalid texture URL".to_owned())?;
    if url.host_str()!=Some("textures.minecraft.net") {
        return Err("Minecraft returned a texture URL outside textures.minecraft.net".into());
    }
    url.set_scheme("https").map_err(|_|"Could not secure the Minecraft texture URL".to_owned())?;
    Ok(url.to_string())
}

pub async fn preview_assets()->Result<Value,String> {
    use base64::{engine::general_purpose::STANDARD,Engine as _};
    let profile=profile().await?;
    let skin=profile["skins"].as_array().and_then(|items|items.iter().find(|item|item["state"]=="ACTIVE"))
        .ok_or("No active skin was returned by Minecraft Services")?;
    let skin_url=secure_texture_url(skin["url"].as_str().ok_or("Active skin has no texture URL")?)?;
    let client=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?;
    let skin_response=client.get(&skin_url).send().await.map_err(|e|format!("Could not download skin texture: {e}"))?
        .error_for_status().map_err(|e|format!("Skin texture download failed: {e}"))?;
    let skin_bytes=skin_response.bytes().await.map_err(|e|format!("Could not read skin texture: {e}"))?;
    if skin_bytes.len()>1024*1024{return Err("Skin texture exceeded the preview size limit.".into());}
    let decoded=image::load_from_memory(&skin_bytes).map_err(|e|format!("Minecraft returned an invalid skin texture: {e}"))?;
    if decoded.width()!=64||decoded.height()!=64{return Err("Minecraft returned a skin texture with unexpected dimensions.".into());}
    let cape=profile["capes"].as_array().and_then(|items|items.iter().find(|item|item["state"]=="ACTIVE"));
    let cape_texture=if let Some(cape)=cape {
        if let Some(raw_url)=cape["url"].as_str() {
            let url=secure_texture_url(raw_url)?;
            let response=client.get(&url).send().await.map_err(|e|format!("Could not download cape texture: {e}"))?
                .error_for_status().map_err(|e|format!("Cape texture download failed: {e}"))?;
            let bytes=response.bytes().await.map_err(|e|format!("Could not read cape texture: {e}"))?;
            if bytes.len()>1024*1024{return Err("Cape texture exceeded the preview size limit.".into());}
            let cape_image=image::load_from_memory(&bytes).map_err(|e|format!("Minecraft returned an invalid cape texture: {e}"))?;
            if cape_image.width()>128||cape_image.height()>128||cape_image.width()<32||cape_image.height()<16{return Err("Minecraft returned a cape texture with unexpected dimensions.".into());}
            Some(STANDARD.encode(bytes))
        } else { None }
    } else { None };
    Ok(json!({
        "skin_png_base64":STANDARD.encode(&skin_bytes),
        "skin_model":skin["variant"].as_str().unwrap_or("CLASSIC"),
        "cape_png_base64":cape_texture,
        "username":profile["name"],
        "uuid":profile["id"]
    }))
}
