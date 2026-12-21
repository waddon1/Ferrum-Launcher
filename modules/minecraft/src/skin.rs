//! Minecraft Java profile skin management.
use serde_json::{json,Value};
use std::path::Path;

pub async fn profile()->Result<Value,String> {
    use base64::{engine::general_purpose::STANDARD,Engine as _};
    let token=crate::auth::session_token().await?;
    let client=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?;
    let response=client.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(token).send().await
        .map_err(|e|format!("Minecraft profile request failed: {e}"))?;
    let status=response.status();
    let mut body:Value=response.json().await.unwrap_or(Value::Null);
    if !status.is_success(){return Err(format!("Minecraft profile request failed (HTTP {}): {}",status.as_u16(),body));}
    if let Some(capes)=body.get_mut("capes").and_then(Value::as_array_mut) {
        for cape in capes.iter_mut().take(12) {
            let Some(raw_url)=cape.get("url").and_then(Value::as_str) else { continue; };
            let url=secure_texture_url(raw_url)?;
            let response=client.get(url).send().await.map_err(|e|format!("Could not download cape preview: {e}"))?
                .error_for_status().map_err(|e|format!("Cape preview request failed: {e}"))?;
            if response.content_length().is_some_and(|size|size>1024*1024) { continue; }
            let bytes=response.bytes().await.map_err(|e|format!("Could not read cape preview: {e}"))?;
            if bytes.len()>1024*1024 { continue; }
            let Ok(preview)=image::load_from_memory(&bytes) else { continue; };
            if preview.width()>128||preview.height()>128||preview.width()<32||preview.height()<16 { continue; }
            if let Some(object)=cape.as_object_mut() {
                object.insert("preview_png_base64".into(),Value::String(STANDARD.encode(bytes)));
            }
        }
    }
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
    if cape_id.trim().is_empty() || cape_id.len()>128 || !cape_id.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-') {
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


fn skin_uv(x0:f32,y0:f32,x1:f32,y1:f32)->Value {
    json!([x0/64.0,y0/64.0,x1/64.0,y1/64.0])
}
fn preview_part(center:[f32;3],size:[f32;3],uvs:[Value;6])->Value {
    json!({"center":center,"size":size,"uvs":uvs})
}
fn preview_parts(slim:bool)->Value {
    let head=[
        skin_uv(8.0,8.0,16.0,16.0),skin_uv(24.0,8.0,32.0,16.0),
        skin_uv(0.0,8.0,8.0,16.0),skin_uv(16.0,8.0,24.0,16.0),
        skin_uv(8.0,0.0,16.0,8.0),skin_uv(16.0,0.0,24.0,8.0)];
    let torso=[
        skin_uv(20.0,20.0,28.0,32.0),skin_uv(32.0,20.0,40.0,32.0),
        skin_uv(16.0,20.0,20.0,32.0),skin_uv(28.0,20.0,32.0,32.0),
        skin_uv(20.0,16.0,28.0,20.0),skin_uv(28.0,16.0,36.0,20.0)];
    let right_arm=[
        skin_uv(44.0,20.0,48.0,32.0),skin_uv(52.0,20.0,56.0,32.0),
        skin_uv(40.0,20.0,44.0,32.0),skin_uv(48.0,20.0,52.0,32.0),
        skin_uv(44.0,16.0,48.0,20.0),skin_uv(48.0,16.0,52.0,20.0)];
    let left_arm=[
        skin_uv(36.0,52.0,40.0,64.0),skin_uv(44.0,52.0,48.0,64.0),
        skin_uv(32.0,52.0,36.0,64.0),skin_uv(40.0,52.0,44.0,64.0),
        skin_uv(36.0,48.0,40.0,52.0),skin_uv(40.0,48.0,44.0,52.0)];
    let right_leg=[
        skin_uv(4.0,20.0,8.0,32.0),skin_uv(12.0,20.0,16.0,32.0),
        skin_uv(0.0,20.0,4.0,32.0),skin_uv(8.0,20.0,12.0,32.0),
        skin_uv(4.0,16.0,8.0,20.0),skin_uv(8.0,16.0,12.0,20.0)];
    let left_leg=[
        skin_uv(20.0,52.0,24.0,64.0),skin_uv(28.0,52.0,32.0,64.0),
        skin_uv(16.0,52.0,20.0,64.0),skin_uv(24.0,52.0,28.0,64.0),
        skin_uv(20.0,48.0,24.0,52.0),skin_uv(24.0,48.0,28.0,52.0)];
    let arm_width=if slim {3.0}else{4.0};
    json!([
        preview_part([0.0,16.0,0.0],[8.0,8.0,8.0],head),
        preview_part([0.0,6.0,0.0],[8.0,12.0,4.0],torso),
        preview_part([-6.0,6.0,0.0],[arm_width,12.0,4.0],right_arm),
        preview_part([6.0,6.0,0.0],[arm_width,12.0,4.0],left_arm),
        preview_part([-2.0,-6.0,0.0],[4.0,12.0,4.0],right_leg),
        preview_part([2.0,-6.0,0.0],[4.0,12.0,4.0],left_leg)
    ])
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
    let model=skin["variant"].as_str().unwrap_or("CLASSIC");
    Ok(json!({
        "skin_png_base64":STANDARD.encode(&skin_bytes),
        "skin_model":model,
        "parts":preview_parts(model.eq_ignore_ascii_case("SLIM")),
        "cape_png_base64":cape_texture,
        "username":profile["name"],
        "uuid":profile["id"]
    }))
}


fn library_dir() -> std::path::PathBuf { crate::module_root().join("skins") }

fn safe_skin_name(name:&str)->Result<String,String> {
    let name=name.trim();
    if name.is_empty() || name.len()>64 || name=="." || name==".." ||
        !name.chars().all(|c|c.is_ascii_alphanumeric()||matches!(c,' '|'_'|'-'|'.')) {
        return Err("Use a skin name containing only letters, numbers, spaces, dots, underscores or hyphens.".into());
    }
    Ok(name.to_owned())
}

fn validate_skin_png(bytes:&[u8])->Result<(),String> {
    if bytes.len()>2*1024*1024 { return Err("Skin image exceeds the 2 MiB limit.".into()); }
    if image::guess_format(bytes).map_err(|e|format!("Could not identify skin image: {e}"))? != image::ImageFormat::Png {
        return Err("Minecraft skins must be PNG images.".into());
    }
    let image=image::load_from_memory(bytes).map_err(|e|format!("Invalid PNG skin: {e}"))?;
    if image.width()!=64||image.height()!=64 { return Err("Minecraft skins must measure exactly 64 × 64 pixels.".into()); }
    Ok(())
}

fn save_library_skin(name:&str,bytes:&[u8])->Result<Value,String> {
    let name=safe_skin_name(name)?;
    validate_skin_png(bytes)?;
    std::fs::create_dir_all(library_dir()).map_err(|e|format!("Could not create skin library: {e}"))?;
    let path=library_dir().join(format!("{name}.png"));
    let temp=path.with_extension(format!("png.tmp-{}",std::process::id()));
    std::fs::write(&temp,bytes).map_err(|e|format!("Could not save skin: {e}"))?;
    std::fs::rename(&temp,&path).map_err(|e|format!("Could not finish saving skin: {e}"))?;
    Ok(json!({"saved":true,"name":name,"path":path.to_string_lossy()}))
}

pub async fn import_url(url:&str,name:&str)->Result<Value,String> {
    let parsed=reqwest::Url::parse(url).map_err(|_|"Enter a valid HTTPS skin image URL".to_owned())?;
    if parsed.scheme()!="https" || parsed.host_str().is_none() { return Err("Skin image URLs must use HTTPS.".into()); }
    let response=reqwest::Client::builder().https_only(true).redirect(reqwest::redirect::Policy::limited(5)).build()
        .map_err(|e|e.to_string())?.get(parsed).send().await.map_err(|e|format!("Skin download failed: {e}"))?
        .error_for_status().map_err(|e|format!("Skin download failed: {e}"))?;
    if response.content_length().is_some_and(|n|n>2*1024*1024) { return Err("Skin image exceeds the 2 MiB limit.".into()); }
    let bytes=response.bytes().await.map_err(|e|format!("Could not read skin download: {e}"))?;
    save_library_skin(name,&bytes)
}

pub async fn import_username(username:&str)->Result<Value,String> {
    let username=username.trim();
    if username.is_empty()||username.len()>16||!username.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_') {
        return Err("Enter a valid Minecraft username.".into());
    }
    let client=reqwest::Client::builder().https_only(true).build().map_err(|e|e.to_string())?;
    let profile:Value=client.get(format!("https://api.mojang.com/users/profiles/minecraft/{username}"))
        .send().await.map_err(|e|format!("Could not look up Minecraft username: {e}"))?
        .error_for_status().map_err(|e|format!("Minecraft username lookup failed: {e}"))?
        .json().await.map_err(|e|format!("Invalid Minecraft profile response: {e}"))?;
    let uuid=profile["id"].as_str().ok_or("Minecraft profile lookup returned no UUID")?;
    let session:Value=client.get(format!("https://sessionserver.mojang.com/session/minecraft/profile/{uuid}"))
        .send().await.map_err(|e|format!("Could not retrieve Minecraft skin profile: {e}"))?
        .error_for_status().map_err(|e|format!("Minecraft skin profile request failed: {e}"))?
        .json().await.map_err(|e|format!("Invalid Minecraft skin profile: {e}"))?;
    let encoded=session["properties"].as_array().and_then(|items|items.iter().find(|item|item["name"]=="textures"))
        .and_then(|item|item["value"].as_str()).ok_or("Minecraft profile does not contain a skin texture")?;
    use base64::{engine::general_purpose::STANDARD,Engine as _};
    let decoded=STANDARD.decode(encoded).map_err(|e|format!("Invalid Minecraft texture data: {e}"))?;
    let texture:Value=serde_json::from_slice(&decoded).map_err(|e|format!("Invalid Minecraft texture metadata: {e}"))?;
    let url=texture["textures"]["SKIN"]["url"].as_str().ok_or("Minecraft profile has no skin URL")?;
    let url=secure_texture_url(url)?;
    let bytes=client.get(url).send().await.map_err(|e|format!("Could not download Minecraft skin: {e}"))?
        .error_for_status().map_err(|e|format!("Minecraft skin download failed: {e}"))?
        .bytes().await.map_err(|e|format!("Could not read Minecraft skin: {e}"))?;
    save_library_skin(username,&bytes)
}

pub fn list_library()->Result<Value,String> {
    let dir=library_dir();
    if !dir.exists(){return Ok(json!({"skins":[]}));}
    let mut skins=Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e|format!("Could not read skin library: {e}"))? {
        let entry=entry.map_err(|e|e.to_string())?;
        let path=entry.path();
        if path.extension().and_then(|e|e.to_str()).is_some_and(|e|e.eq_ignore_ascii_case("png")) && path.is_file() {
            if let Some(name)=path.file_stem().and_then(|n|n.to_str()) {
                let preview=std::fs::read(&path).ok().map(|bytes| {
                    use base64::{engine::general_purpose::STANDARD,Engine as _};
                    STANDARD.encode(bytes)
                });
                skins.push(json!({"name":name,"path":path.to_string_lossy(),"preview_png_base64":preview}));
            }
        }
    }
    skins.sort_by(|a,b|a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(json!({"skins":skins}))
}

pub async fn upload_saved(path:&str,slim:bool)->Result<Value,String> {
    upload(path,slim).await
}
