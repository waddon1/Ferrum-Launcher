//! Standalone Packwiz project operations for the first-party Minecraft module.
use anyhow::{Context, Result, bail};
use md5::Md5;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pack {
    pub name: String,
    #[serde(rename="pack-format")] pub pack_format:String,
    pub index:IndexRef, pub versions:Versions,
    pub author:Option<String>, pub description:Option<String>, pub version:Option<String>,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct IndexRef { pub file:String, #[serde(rename="hash-format")] pub hash_format:String, pub hash:String }
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Versions { pub minecraft:String, pub fabric:Option<String>, pub quilt:Option<String>, pub forge:Option<String>, pub neoforge:Option<String>, pub liteloader:Option<String> }
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Index { #[serde(rename="hash-format")] pub hash_format:String, #[serde(default)] pub files:Vec<IndexEntry> }
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct IndexEntry { pub file:String, pub hash:String, #[serde(default)] pub metafile:Option<bool>, #[serde(default)] pub preserve:Option<bool>, #[serde(default)] pub alias:Option<String>, #[serde(rename="hash-format",default)] pub hash_format:Option<String> }

fn safe_filename(name: &str) -> Result<()> {
    if name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains(char::from(92))
        || name.contains(char::from(0))
        || Path::new(name).components().count() != 1
        || Path::new(name).file_name().and_then(|value| value.to_str()) != Some(name)
    {
        bail!("unsafe downloaded filename");
    }
    Ok(())
}

fn hash(format:&str,bytes:&[u8])->Result<String> {
 let digest=match format.to_ascii_lowercase().as_str() {
  "sha256"=>Sha256::digest(bytes).to_vec(),
  "sha512"=>Sha512::digest(bytes).to_vec(),
  "sha1"=>Sha1::digest(bytes).to_vec(),
  "md5"=>Md5::digest(bytes).to_vec(),
  "murmur2"=>{
   let data=bytes.iter().copied().filter(|b|!matches!(*b,9|10|13|32)).collect::<Vec<_>>();
   let m=0x5bd1_e995u32;let mut h=1u32^(data.len() as u32);let mut chunks=data.chunks_exact(4);
   for chunk in &mut chunks {let mut k=u32::from_le_bytes([chunk[0],chunk[1],chunk[2],chunk[3]]);k=k.wrapping_mul(m);k^=k>>24;k=k.wrapping_mul(m);h=h.wrapping_mul(m);h^=k;}
   let tail=chunks.remainder();if tail.len()==3{h^=(tail[2] as u32)<<16;}if tail.len()>=2{h^=(tail[1] as u32)<<8;}if !tail.is_empty(){h^=tail[0] as u32;h=h.wrapping_mul(m);}h^=h>>13;h=h.wrapping_mul(m);h^=h>>15;return Ok(h.to_string());
  },
  other=>bail!("unsupported Packwiz hash format '{other}'"),
 };
 Ok(digest.iter().map(|b|format!("{b:02x}")).collect())
}
fn root_ok(root:&Path)->Result<()> {
 if !root.is_absolute(){bail!("project path must be absolute")}
 let m=std::fs::symlink_metadata(root).context("cannot inspect project directory")?;
 if m.file_type().is_symlink()||!m.is_dir(){bail!("project path must be a real directory")}
 Ok(())
}
fn join(root:&Path,rel:&str)->Result<PathBuf>{
 if rel.is_empty()||rel.contains('\\')||rel.contains('\0'){bail!("unsafe Packwiz path")}
 let mut p=root.to_path_buf();
 for c in Path::new(rel).components(){match c{Component::Normal(v)=>{p.push(v);if std::fs::symlink_metadata(&p).is_ok_and(|m|m.file_type().is_symlink()){bail!("Packwiz path traverses a symbolic link")}},Component::CurDir=>{},_=>bail!("unsafe Packwiz path")}}
 Ok(p)
}
fn read(path:&Path,limit:u64)->Result<Vec<u8>>{let m=std::fs::symlink_metadata(path)?;if m.file_type().is_symlink()||!m.is_file()||m.len()>limit{bail!("metadata file is invalid or too large")}Ok(std::fs::read(path)?)}
pub fn open(root:&Path)->Result<Pack>{
 root_ok(root)?;let bytes=read(&root.join("pack.toml"),1024*1024)?;
 let p:Pack=toml::from_str(std::str::from_utf8(&bytes)?).context("parsing pack.toml")?;
 if !p.pack_format.starts_with("packwiz:1.")||p.name.trim().is_empty()||p.versions.minecraft.trim().is_empty(){bail!("unsupported or incomplete Packwiz project")}
 if !matches!(p.index.hash_format.to_ascii_lowercase().as_str(),"sha256"|"sha512"|"sha1"|"md5"|"murmur2"){bail!("unsupported Packwiz index hash format '{}'",p.index.hash_format)}
 join(root,&p.index.file)?;Ok(p)
}
fn index(root:&Path,p:&Pack)->Result<Index>{
 let bytes=read(&join(root,&p.index.file)?,16*1024*1024)?;
 if !hash(&p.index.hash_format,&bytes)?.eq_ignore_ascii_case(&p.index.hash){bail!("Packwiz index hash mismatch")}
 let i:Index=toml::from_str(std::str::from_utf8(&bytes)?)?;
 if i.files.len()>50_000{bail!("Packwiz index has too many entries")}Ok(i)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModEntry {
 pub file:String, pub hash:String, pub metafile:bool, pub alias:Option<String>, pub bytes:u64, pub exists:bool,
 pub source:String, pub detail:String, pub project_id:Option<String>, pub version_id:Option<String>, pub download_url:Option<String>, pub pinned:bool
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModrinthPinStore {
    schema_version: u32,
    #[serde(default)]
    pins: Vec<ModrinthPin>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModrinthPin {
    metafile_path: String,
    project_id: String,
    version_id: String,
}
fn modrinth_pin_path(root: &Path) -> PathBuf { root.join(".ferrum").join("modrinth-pins.json") }
fn load_modrinth_pins(root: &Path) -> Result<ModrinthPinStore> {
    let directory = root.join(".ferrum");
    match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => bail!("Ferrum project metadata directory must be a real directory"),
        Ok(_) => {},
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(ModrinthPinStore { schema_version: 1, pins: Vec::new() }),
        Err(error) => return Err(error.into()),
    }
    let path = modrinth_pin_path(root);
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(ModrinthPinStore { schema_version: 1, pins: Vec::new() }),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > 1024 * 1024 {
        bail!("Modrinth pin store must be a regular file no larger than 1 MiB");
    }
    let store: ModrinthPinStore = serde_json::from_slice(&std::fs::read(&path)?)?;
    if store.schema_version != 1 { bail!("unsupported Modrinth pin store schema"); }
    let mut seen = std::collections::HashSet::new();
    for pin in &store.pins {
        if !pin.metafile_path.starts_with("mods/") || !pin.metafile_path.ends_with(".pw.toml")
            || !modrinth_id(&pin.project_id) || !modrinth_id(&pin.version_id)
            || !seen.insert(pin.metafile_path.clone()) {
            bail!("invalid or duplicate entry in Modrinth pin store");
        }
    }
    Ok(store)
}
fn save_modrinth_pins(root: &Path, store: &ModrinthPinStore) -> Result<()> {
    let directory = root.join(".ferrum");
    match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => bail!("Ferrum project metadata directory must be a real directory"),
        Ok(_) => {},
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => std::fs::create_dir(&directory)?,
        Err(error) => return Err(error.into()),
    }
    let path = modrinth_pin_path(root);
    let temp = directory.join("modrinth-pins.json.tmp");
    let contents = serde_json::to_vec_pretty(store)?;
    if contents.len() > 1024 * 1024 { bail!("Modrinth pin store exceeds the 1 MiB size limit"); }
    {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)
            .context("creating staged Modrinth pin store")?;
        if let Err(error) = file.write_all(&contents).and_then(|_|file.sync_all()) {
            let _=std::fs::remove_file(&temp); return Err(error.into());
        }
    }
    if let Err(error) = replace_file(&temp, &path) {
        let _=std::fs::remove_file(&temp); return Err(error);
    }
    Ok(())
}
/// Persist a user-selected pin for one Modrinth metafile. Pins are stored outside Packwiz's index.
pub fn set_modrinth_pin(root: &Path, metafile_path: &str, pinned: bool) -> Result<()> {
    if !metafile_path.starts_with("mods/") || !metafile_path.ends_with(".pw.toml") {
        bail!("pin target must be a Packwiz metafile under mods/");
    }
    let entry = list_mods(root)?.into_iter().find(|entry| entry.file == metafile_path && entry.metafile && entry.exists)
        .context("Modrinth pin target is not an existing indexed metafile")?;
    if entry.source != "Modrinth" { bail!("only Modrinth-managed metafiles can be pinned"); }
    let project_id = entry.project_id.context("Modrinth metafile has no project ID")?;
    let version_id = entry.version_id.context("Modrinth metafile has no version ID")?;
    if !modrinth_id(&project_id) || !modrinth_id(&version_id) { bail!("Modrinth metafile contains invalid IDs"); }
    let mut store = load_modrinth_pins(root)?;
    store.schema_version = 1;
    store.pins.retain(|pin| pin.metafile_path != metafile_path);
    if pinned {
        store.pins.push(ModrinthPin { metafile_path: metafile_path.to_string(), project_id, version_id });
    }
    store.pins.sort_by(|a,b| a.metafile_path.cmp(&b.metafile_path));
    save_modrinth_pins(root, &store)?;
    Ok(())
}

pub fn list_mods(root:&Path)->Result<Vec<ModEntry>> {
 let p=open(root)?;let i=index(root,&p)?;let mut out=Vec::with_capacity(i.files.len());
 let modrinth_pins=load_modrinth_pins(root)?;
 let curseforge_pins=load_curseforge_pins(root)?;
 for f in i.files {
  if !f.file.starts_with("mods/") { continue; }
  let path=join(root,&f.file)?;
  let meta=std::fs::symlink_metadata(&path);
  let (bytes,exists)=match meta {
   Ok(m) if m.file_type().is_symlink()=>bail!("Packwiz mod entry '{}' is a symbolic link",f.file),
   Ok(m) if m.is_file()=>(m.len(),true),
   Ok(_)=>bail!("Packwiz mod entry '{}' is not a regular file",f.file),
   Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(0,false),
   Err(e)=>return Err(e.into())
  };
  let is_metafile=f.metafile.unwrap_or_else(||f.file.ends_with(".pw.toml"));
  let mut source="Local".to_string();let mut detail=f.alias.clone().unwrap_or_else(||Path::new(&f.file).file_name().and_then(|v|v.to_str()).unwrap_or(&f.file).to_string());
  let mut project_id=None;let mut version_id=None;let mut download_url=None;
  if is_metafile && exists {
   let meta_bytes=read(&path,1024*1024)?;
   let value:toml::Value=toml::from_str(std::str::from_utf8(&meta_bytes)?).context("parsing Packwiz mod metafile")?;
   if let Some(name)=value.get("name").and_then(toml::Value::as_str){detail=name.to_string();}
   download_url=value.get("download").and_then(|v|v.get("url")).and_then(toml::Value::as_str).map(str::to_string);
   if let Some(mr)=value.get("update").and_then(|v|v.get("modrinth")) {
    source="Modrinth".into();project_id=mr.get("mod-id").and_then(toml::Value::as_str).map(str::to_string);version_id=mr.get("version").and_then(toml::Value::as_str).map(str::to_string);
   } else if let Some(cf)=value.get("update").and_then(|v|v.get("curseforge")) {
    source="CurseForge".into();project_id=cf.get("project-id").and_then(toml::Value::as_integer).map(|v|v.to_string());version_id=cf.get("file-id").and_then(toml::Value::as_integer).map(|v|v.to_string());
   } else if download_url.is_some(){source="Direct URL".into();}
   if let Some(filename)=value.get("filename").and_then(toml::Value::as_str){detail=format!("{detail} ({filename})");}
  }
  let pinned=if source=="Modrinth" { modrinth_pins.pins.iter().any(|pin|pin.metafile_path==f.file) }
   else if source=="CurseForge" { curseforge_pins.pins.iter().any(|pin|pin.metafile_path==f.file) }
   else { false };
  out.push(ModEntry{file:f.file,hash:f.hash,metafile:is_metafile,alias:f.alias,bytes,exists,source,detail,project_id,version_id,download_url,pinned});
 }
 Ok(out)
}

/// A conservative server-side view of the Packwiz mod inventory.
/// Mods without explicit Packwiz side metadata are reported as unknown and
/// are not silently copied into a generated server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerModEntry {
    pub file: String,
    pub name: String,
    pub side: String,
    pub included: bool,
    pub reason: String,
}
pub fn server_mod_inventory(root: &Path) -> Result<Vec<ServerModEntry>> {
    let pack = open(root)?;
    let entries = index(root, &pack)?;
    let mut output = Vec::new();
    for entry in entries.files.into_iter().filter(|entry| entry.file.starts_with("mods/")) {
        let path = join(root, &entry.file)?;
        let is_metafile = entry.metafile.unwrap_or_else(|| entry.file.ends_with(".pw.toml"));
        if !is_metafile {
            output.push(ServerModEntry {
                name: entry.alias.clone().unwrap_or_else(|| Path::new(&entry.file).file_name().and_then(|v| v.to_str()).unwrap_or("Local mod").to_string()),
                file: entry.file, side: "unknown".into(), included: false,
                reason: "Local mod has no Packwiz side metadata; compatibility must be confirmed manually.".into(),
            });
            continue;
        }
        let bytes = read(&path, 1024 * 1024)?;
        let value: toml::Value = toml::from_str(std::str::from_utf8(&bytes)?).context("parsing Packwiz mod metafile")?;
        let side = value.get("side").and_then(toml::Value::as_str).unwrap_or("unknown").to_ascii_lowercase();
        let name = value.get("name").and_then(toml::Value::as_str)
            .or_else(|| Path::new(&entry.file).file_name().and_then(|v| v.to_str()))
            .unwrap_or("Unnamed mod").to_string();
        let (included, reason) = match side.as_str() {
            "both" | "server" => (true, if side == "server" { "Marked server-side." } else { "Marked for both client and server." }),
            "client" => (false, "Marked client-side; excluded from server."),
            _ => (false, "No recognised side metadata; excluded until compatibility is confirmed."),
        };
        output.push(ServerModEntry { file: entry.file, name, side, included, reason: reason.into() });
    }
    output.sort_by(|a,b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(output)
}

/// Remove one indexed mod entry. The file is staged out of the way and restored if
/// the Packwiz index cannot be refreshed, so failed edits do not silently lose data.
pub fn remove_mod(root:&Path, relative_file:&str)->Result<()> {
    if !relative_file.starts_with("mods/") || relative_file.len()>512
        || relative_file.contains('\\') || relative_file.contains(':')
        || Path::new(relative_file).components().any(|c| !matches!(c,std::path::Component::Normal(_))) {
        bail!("mod path must be a safe relative path under mods/");
    }
    let current=index(root,&open(root)?)?;
    if !current.files.iter().any(|entry|entry.file==relative_file) {
        bail!("mod entry is not present in the Packwiz index");
    }
    let path=join(root,relative_file)?;
    let metadata=std::fs::symlink_metadata(&path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() { bail!("mod entry must be a regular file"); }
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let ferrum=root.join(".ferrum");
    match std::fs::symlink_metadata(&ferrum) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => bail!("Ferrum project metadata path is not a regular directory"),
        Ok(_) => {},
        Err(error) if error.kind()==std::io::ErrorKind::NotFound => std::fs::create_dir(&ferrum)?,
        Err(error) => return Err(error.into()),
    }
    let staged=ferrum.join(format!("remove-{}-{nonce}.tmp",std::process::id()));
    std::fs::rename(&path,&staged).context("staging mod removal")?;
    match refresh(root) {
        Ok(_) => { std::fs::remove_file(&staged).context("removing staged mod file")?; }
        Err(error) => {
            let _=std::fs::rename(&staged,&path);
            return Err(error).context("refreshing Packwiz index after mod removal");
        }
    }
    Ok(())
}

pub fn validate(root:&Path)->Result<usize>{
 let p=open(root)?;let i=index(root,&p)?;
 for f in &i.files{let b=read(&join(root,&f.file)?,2*1024*1024*1024)?;if !hash(f.hash_format.as_deref().unwrap_or(&i.hash_format),&b)?.eq_ignore_ascii_case(&f.hash){bail!("hash mismatch for '{}'",f.file)}}
 Ok(i.files.len())
}
pub fn create(root:&Path,name:&str,mc:&str,loader:Option<(&str,&str)>,author:Option<&str>)->Result<()>{
 if !root.is_absolute()||name.trim().is_empty()||mc.trim().is_empty(){bail!("absolute project path, name and Minecraft version are required")}
 if root.join("pack.toml").exists()||root.join("index.toml").exists(){bail!("directory already contains Packwiz metadata")}
 if let Ok(meta)=std::fs::symlink_metadata(root){if meta.file_type().is_symlink()||!meta.is_dir(){bail!("project path must be a real directory")}}
 std::fs::create_dir_all(root)?;root_ok(root)?;
 let mut v=Versions{minecraft:mc.trim().into(),fabric:None,quilt:None,forge:None,neoforge:None,liteloader:None};
 if let Some((kind,ver))=loader{if ver.trim().is_empty(){bail!("loader version is required")}match kind{"fabric"=>v.fabric=Some(ver.into()),"quilt"=>v.quilt=Some(ver.into()),"forge"=>v.forge=Some(ver.into()),"neoforge"=>v.neoforge=Some(ver.into()),_=>bail!("unsupported loader")}}
 let i=Index{hash_format:"sha256".into(),files:vec![]};let it=toml::to_string_pretty(&i)?;
 let p=Pack{name:name.trim().into(),pack_format:"packwiz:1.1.0".into(),index:IndexRef{file:"index.toml".into(),hash_format:"sha256".into(),hash:hash("sha256",it.as_bytes())?},versions:v,author:author.map(str::trim).filter(|s|!s.is_empty()).map(str::to_string),description:None,version:Some("1.0.0".into())};
 let pt=toml::to_string_pretty(&p)?;
 write_staged(root,"index.toml.tmp",&it)?;write_staged(root,"pack.toml.tmp",&pt)?;
 replace_file(&root.join("index.toml.tmp"),&root.join("index.toml"))?;
 replace_file(&root.join("pack.toml.tmp"),&root.join("pack.toml"))?;
 Ok(())
}
/// Edit the Packwiz pack metadata without touching the index or mod files.
pub fn update_metadata(
 root:&Path,name:&str,minecraft_version:&str,loader:Option<(&str,&str)>,
 author:Option<&str>,description:Option<&str>,version:Option<&str>
)->Result<()> {
 root_ok(root)?;
 let mut pack=open(root)?;
 let clean=|value:Option<&str>,label:&str,max:usize|->Result<Option<String>> {
  match value.map(str::trim).filter(|v|!v.is_empty()) {
   Some(value) if value.len()<=max && !value.chars().any(char::is_control)=>Ok(Some(value.to_owned())),
   Some(_)=>bail!("{label} is invalid or too long"),
   None=>Ok(None),
  }
 };
 let name=name.trim();let minecraft_version=minecraft_version.trim();
 if name.is_empty()||name.len()>128||name.chars().any(char::is_control){bail!("project name is invalid")}
 if minecraft_version.is_empty()||minecraft_version.len()>64||minecraft_version.chars().any(char::is_control){bail!("Minecraft version is invalid")}
 let mut versions=Versions{minecraft:minecraft_version.into(),fabric:None,quilt:None,forge:None,neoforge:None,liteloader:None};
 if let Some((kind,loader_version))=loader {
  let loader_version=loader_version.trim();
  if loader_version.is_empty()||loader_version.len()>64||loader_version.chars().any(char::is_control){bail!("loader version is invalid")}
  match kind {
   "fabric"=>versions.fabric=Some(loader_version.into()),
   "quilt"=>versions.quilt=Some(loader_version.into()),
   "forge"=>versions.forge=Some(loader_version.into()),
   "neoforge"=>versions.neoforge=Some(loader_version.into()),
   _=>bail!("unsupported mod loader"),
  }
 }
 pack.name=name.into();
 pack.versions=versions;
 pack.author=clean(author,"author",128)?;
 pack.description=clean(description,"description",4096)?;
 pack.version=clean(version,"pack version",64)?;
 let serialized=toml::to_string_pretty(&pack)?;
 let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
 let staged=format!("pack.toml.edit-{}-{nonce}.tmp",std::process::id());
 write_staged(root,&staged,&serialized)?;
 if let Err(error)=replace_file(&root.join(&staged),&root.join("pack.toml")) {
  let _=std::fs::remove_file(root.join(&staged));
  return Err(error);
 }
 Ok(())
}

pub fn refresh(root:&Path)->Result<usize>{
 let mut p=open(root)?;let old=index(root,&p).ok();let mut files=Vec::new();
 fn walk(root:&Path,dir:&Path,out:&mut Vec<IndexEntry>)->Result<()>{for e in std::fs::read_dir(dir)?{let e=e?;let path=e.path();let t=e.file_type()?;if t.is_symlink(){bail!("Packwiz project contains a symbolic link")}if t.is_dir(){if matches!(e.file_name().to_str(),Some(".git"|"target"|".github"|".ferrum")){continue}walk(root,&path,out)?}else if t.is_file(){let rel=path.strip_prefix(root)?.components().map(|c|c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");if !matches!(rel.as_str(),"pack.toml"|"index.toml"|".packwizignore")&&!rel.ends_with(".part"){out.push(IndexEntry{file:rel,hash:String::new(),metafile:None,preserve:None,alias:None,hash_format:None});if out.len()>50_000{bail!("too many project files")}}}}Ok(())}
 walk(root,root,&mut files)?;
 for f in &mut files{if let Some(prev)=old.as_ref().and_then(|i|i.files.iter().find(|x|x.file==f.file)){f.preserve=prev.preserve;f.alias=prev.alias.clone();f.hash_format=prev.hash_format.clone()}f.hash=hash(f.hash_format.as_deref().unwrap_or(&p.index.hash_format),&read(&join(root,&f.file)?,2*1024*1024*1024)?)?;}
 files.sort_by(|a,b|a.file.cmp(&b.file));let i=Index{hash_format:p.index.hash_format.clone(),files};let it=toml::to_string_pretty(&i)?;p.index.hash=hash(&p.index.hash_format,it.as_bytes())?;let pt=toml::to_string_pretty(&p)?;
 write_staged(root,&"index.toml.tmp",&it)?;write_staged(root,&"pack.toml.tmp",&pt)?;
 replace_file(&root.join("index.toml.tmp"),&root.join("index.toml"))?;
 replace_file(&root.join("pack.toml.tmp"),&root.join("pack.toml"))?;
 Ok(i.files.len())
}
fn write_staged(root:&Path,name:&str,contents:&str)->Result<()> {
 use std::io::Write;
 let path=root.join(name);
 let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&path)
  .with_context(||format!("cannot create staged Packwiz file {}",path.display()))?;
 if let Err(error)=file.write_all(contents.as_bytes()).and_then(|_|file.sync_all()) {
  let _=std::fs::remove_file(&path);return Err(error.into());
 }
 Ok(())
}
fn replace_file(temp:&Path,destination:&Path)->Result<()> {
 #[cfg(windows)]
 if destination.exists() {
  let backup=destination.with_extension(format!("bak.{}",std::process::id()));
  std::fs::rename(destination,&backup).context("staging previous Packwiz file")?;
  if let Err(error)=std::fs::rename(temp,destination) {
   let _=std::fs::rename(&backup,destination);
   return Err(error).context("publishing Packwiz file");
  }
  let _=std::fs::remove_file(backup);
  return Ok(());
 }
 std::fs::rename(temp,destination).context("publishing Packwiz file")
}



#[derive(Clone, Debug, serde::Deserialize)]
struct ModrinthSearchEnvelope {
    #[serde(default)]
    hits: Vec<ModrinthSearchHit>,
}
#[derive(Clone, Debug, serde::Deserialize)]
struct ModrinthSearchHit {
    project_id: String,
    slug: String,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    icon_url: Option<String>,
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct ModrinthSearchResult {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
}

/// Search Modrinth's mod catalogue for the Minecraft and loader versions in a Packwiz project.
/// Search is read-only; installing a result is a separate, explicitly authorized operation.
#[derive(Clone, Debug, serde::Deserialize)]
struct CurseForgeEnvelope<T> { data: T }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CurseForgeSearchProject {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default, rename = "downloadCount")]
    pub downloads: u64,
    #[serde(default)]
    pub logo: Option<CurseForgeLogo>,
    #[serde(default, rename = "classId")]
    class_id: Option<u64>,
}
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CurseForgeLogo { pub url: Option<String> }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CurseForgeFile {
    pub id: u64,
    #[serde(default, rename = "modId")]
    pub mod_id: Option<u64>,
    #[serde(default, rename = "displayName")]
    pub display_name: Option<String>,
    #[serde(rename = "fileName")]
    pub file_name: String,
    #[serde(default, rename = "releaseType")]
    pub release_type: u32,
    #[serde(default, rename = "fileDate")]
    pub date_published: Option<String>,
    #[serde(default, rename = "downloadUrl")]
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CurseForgeHash>,
    #[serde(default)]
    pub dependencies: Vec<CurseForgeDependency>,
}
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CurseForgeDependency {
    #[serde(rename = "modId")]
    pub mod_id: u64,
    #[serde(rename = "relationType")]
    pub relation_type: u32,
}
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CurseForgeHash { pub value: String, pub algo: u32 }

fn curseforge_loader_type(loader: &str) -> Result<u32> {
    match loader {
        "forge" => Ok(1),
        "fabric" => Ok(4),
        "quilt" => Ok(5),
        "neoforge" => Ok(6),
        _ => bail!("unsupported CurseForge loader '{loader}'"),
    }
}
fn validate_curseforge_key(key: &str) -> Result<()> {
    let key = key.trim();
    if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
        bail!("a valid CurseForge API key is required");
    }
    Ok(())
}
async fn curseforge_json<T: serde::de::DeserializeOwned>(client: &reqwest::Client, url: &str, key: &str) -> Result<T> {
    validate_curseforge_key(key)?;
    Ok(client.get(url).header("x-api-key", key.trim()).send().await?
        .error_for_status().context("CurseForge API request failed")?.json().await?)
}
fn curseforge_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(std::time::Duration::from_secs(30))
        .user_agent("FerrumLauncher/1.0 (Minecraft Modpack Studio)").build()?)
}
fn curseforge_context(root: &Path) -> Result<(Pack, String, u32)> {
    let pack = open(root)?;
    let loader = selected_loader(&pack).context("select a supported mod loader before using CurseForge")?.to_string();
    let loader_type = curseforge_loader_type(&loader)?;
    Ok((pack, loader, loader_type))
}

/// Search CurseForge for Minecraft mods compatible with this Packwiz project's loader.
pub async fn search_curseforge_mods(root: &Path, query: &str, limit: u32, api_key: &str) -> Result<Vec<CurseForgeSearchProject>> {
    validate_curseforge_key(api_key)?;
    let (pack, _, loader_type) = curseforge_context(root)?;
    let client = curseforge_client()?;
    let limit = limit.clamp(1, 50).to_string();
    let loader = loader_type.to_string();
    let url = reqwest::Url::parse_with_params("https://api.curseforge.com/v1/mods/search", &[
        ("gameId", "432"), ("classId", "6"), ("searchFilter", query.trim()),
        ("gameVersion", pack.versions.minecraft.as_str()), ("modLoaderType", loader.as_str()),
        ("pageSize", limit.as_str()), ("sortField", "2"), ("sortOrder", "desc"),
    ])?;
    let response: CurseForgeEnvelope<Vec<CurseForgeSearchProject>> = curseforge_json(&client, url.as_str(), api_key).await
        .context("searching CurseForge Minecraft mods")?;
    Ok(response.data.into_iter().filter(|project| project.class_id == Some(6))
        .take(limit.parse::<usize>().unwrap_or(50)).collect())
}

/// List CurseForge files compatible with the project's Minecraft version and loader.
pub async fn list_curseforge_versions(root: &Path, project_id: u64, limit: u32, api_key: &str) -> Result<Vec<CurseForgeFile>> {
    validate_curseforge_key(api_key)?;
    if project_id == 0 { bail!("invalid CurseForge project ID"); }
    let (pack, _, loader_type) = curseforge_context(root)?;
    let client = curseforge_client()?;
    let limit = limit.clamp(1, 50).to_string();
    let loader = loader_type.to_string();
    let url = reqwest::Url::parse_with_params(&format!("https://api.curseforge.com/v1/mods/{project_id}/files"), &[
        ("gameVersion", pack.versions.minecraft.as_str()), ("modLoaderType", loader.as_str()),
        ("pageSize", limit.as_str()), ("sortField", "2"), ("sortOrder", "desc"),
    ])?;
    let response: CurseForgeEnvelope<Vec<CurseForgeFile>> = curseforge_json(&client, url.as_str(), api_key).await
        .context("listing compatible CurseForge files")?;
    Ok(response.data.into_iter().filter(|file| file.mod_id.is_none_or(|id| id == project_id))
        .take(limit.parse::<usize>().unwrap_or(50)).collect())
}

/// Add an explicitly selected compatible CurseForge file as a Packwiz metafile.
pub async fn add_curseforge_file(root: &Path, project_id: u64, file_id: u64, api_key: &str) -> Result<String> {
    validate_curseforge_key(api_key)?;
    if project_id == 0 || file_id == 0 { bail!("invalid CurseForge project or file ID"); }
    let (pack, loader, loader_type) = curseforge_context(root)?;
    let project_id_text = project_id.to_string();
    if list_mods(root)?.iter().any(|entry| entry.source == "CurseForge" && entry.project_id.as_deref() == Some(project_id_text.as_str())) {
        bail!("this CurseForge project is already in the Packwiz project");
    }
    let client = curseforge_client()?;
    let endpoint = format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}");
    let response: CurseForgeEnvelope<CurseForgeFile> = curseforge_json(&client, &endpoint, api_key).await
        .context("resolving selected CurseForge file")?;
    let file = response.data;
    if file.id != file_id || file.mod_id != Some(project_id) {
        bail!("selected CurseForge file does not belong to the requested project");
    }
    let compatible = list_curseforge_versions(root, project_id, 50, api_key).await?;
    if !compatible.iter().any(|candidate| candidate.id == file_id) {
        bail!("selected CurseForge file is not compatible with this Minecraft version and loader");
    }
    let project_url = format!("https://api.curseforge.com/v1/mods/{project_id}");
    let project: CurseForgeEnvelope<CurseForgeSearchProject> = curseforge_json(&client, &project_url, api_key).await
        .context("resolving selected CurseForge project")?;
    if project.data.id != project_id || project.data.class_id != Some(6) {
        bail!("selected CurseForge project is not a Minecraft mod");
    }
    let mut visited = std::collections::HashSet::new();
    let mut created = Vec::new();
    let result = add_curseforge_file_recursive(
        root, &pack, project_id, project.data.name, file, &client, api_key,
        loader_type, &mut visited, 0, &mut created,
    ).await;
    let added = match result {
        Ok(count) => count,
        Err(error) => {
            for path in &created { let _ = std::fs::remove_file(path); }
            let _ = refresh(root);
            return Err(error).context("adding CurseForge mod and required dependencies");
        }
    };
    if let Err(error) = refresh(root).and_then(|_|validate(root)) {
        for path in &created { let _ = std::fs::remove_file(path); }
        let _ = refresh(root);
        return Err(error).context("validating added CurseForge mods and dependencies");
    }
    Ok(format!("Added {added} CurseForge mod file(s), including required dependencies, for Minecraft {} / {}.", pack.versions.minecraft, loader))
}

fn create_curseforge_metafile(root: &Path, project_id: u64, project_name: &str, file: &CurseForgeFile) -> Result<PathBuf> {
    safe_filename(&file.file_name)?;
    let stem = Path::new(&file.file_name).file_stem().and_then(|s|s.to_str()).unwrap_or("curseforge-mod");
    let mut filename = format!("{stem}.pw.toml");
    let mut target = join(root, &format!("mods/{filename}"))?;
    if target.exists() {
        filename = format!("{stem}-{project_id}.pw.toml");
        target = join(root, &format!("mods/{filename}"))?;
    }
    if target.exists() { bail!("a unique Packwiz metafile could not be created for CurseForge project {project_id}"); }
    let name = file.display_name.clone().filter(|s|!s.trim().is_empty()).unwrap_or_else(||project_name.to_string());
    let mut value = toml::map::Map::new();
    value.insert("name".into(), toml::Value::String(name));
    value.insert("filename".into(), toml::Value::String(file.file_name.clone()));
    value.insert("side".into(), toml::Value::String("both".into()));
    if let Some(url) = file.download_url.as_deref().filter(|u| {
        reqwest::Url::parse(u).ok().is_some_and(|url|url.scheme()=="https" && url.host_str().is_some_and(|h|h=="edge.forgecdn.net" || h=="media.forgecdn.net"))
    }) {
        let mut download = toml::map::Map::new();
        download.insert("url".into(),toml::Value::String(url.to_string()));
        if let Some(hash)=file.hashes.iter().find(|h|h.algo==1) {
            download.insert("hash-format".into(),toml::Value::String("sha1".into()));
            download.insert("hash".into(),toml::Value::String(hash.value.clone()));
        }
        value.insert("download".into(),toml::Value::Table(download));
    }
    let mut update=toml::map::Map::new();
    let mut cf=toml::map::Map::new();
    cf.insert("project-id".into(),toml::Value::Integer(project_id as i64));
    cf.insert("file-id".into(),toml::Value::Integer(file.id as i64));
    update.insert("curseforge".into(),toml::Value::Table(cf));
    value.insert("update".into(),toml::Value::Table(update));
    let contents=toml::to_string_pretty(&toml::Value::Table(value))?;
    std::fs::create_dir_all(target.parent().context("metafile has no parent directory")?)?;
    use std::io::Write;
    let mut output=std::fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
    if let Err(error)=output.write_all(contents.as_bytes()).and_then(|_|output.sync_all()) {
        let _=std::fs::remove_file(&target);return Err(error.into());
    }
    Ok(target)
}

#[allow(clippy::too_many_arguments)]
fn add_curseforge_file_recursive<'a>(
    root: &'a Path,
    pack: &'a Pack,
    project_id: u64,
    project_name: String,
    file: CurseForgeFile,
    client: &'a reqwest::Client,
    api_key: &'a str,
    loader_type: u32,
    visited: &'a mut std::collections::HashSet<u64>,
    depth: usize,
    created: &'a mut Vec<PathBuf>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output=Result<usize>> + Send + 'a>> {
    Box::pin(async move {
        if depth > 16 { bail!("CurseForge dependency chain exceeded the 16-level safety limit"); }
        if visited.len() >= 128 { bail!("CurseForge dependency graph exceeded the 128-mod safety limit"); }
        if !visited.insert(project_id) { return Ok(0); }
        let project_id_text=project_id.to_string();
        if list_mods(root)?.iter().any(|entry|entry.source=="CurseForge" && entry.project_id.as_deref()==Some(project_id_text.as_str())) {
            return Ok(0);
        }
        let dependencies=file.dependencies.clone();
        let path=create_curseforge_metafile(root,project_id,&project_name,&file)?;
        created.push(path);
        refresh(root)?;
        let mut added=1usize;
        for dependency in dependencies.into_iter().filter(|dependency|dependency.relation_type==3) {
            if dependency.mod_id==0 { continue; }
            let dep_text=dependency.mod_id.to_string();
            if list_mods(root)?.iter().any(|entry|entry.source=="CurseForge" && entry.project_id.as_deref()==Some(dep_text.as_str())) {
                continue;
            }
            let project_url=format!("https://api.curseforge.com/v1/mods/{}",dependency.mod_id);
            let dep_project:CurseForgeEnvelope<CurseForgeSearchProject>=curseforge_json(client,&project_url,api_key).await
                .with_context(||format!("looking up required CurseForge dependency {}",dependency.mod_id))?;
            if dep_project.data.id!=dependency.mod_id || dep_project.data.class_id!=Some(6) {
                bail!("required CurseForge dependency {} is not a Minecraft mod",dependency.mod_id);
            }
            let limit="50".to_string();
            let loader=loader_type.to_string();
            let url=reqwest::Url::parse_with_params(
                &format!("https://api.curseforge.com/v1/mods/{}/files",dependency.mod_id),
                &[("gameVersion",pack.versions.minecraft.as_str()),("modLoaderType",loader.as_str()),
                  ("pageSize",limit.as_str()),("sortField","2"),("sortOrder","desc")],
            )?;
            let files:CurseForgeEnvelope<Vec<CurseForgeFile>>=curseforge_json(client,url.as_str(),api_key).await
                .with_context(||format!("finding a compatible file for required dependency {}",dependency.mod_id))?;
            let mut candidates=files.data.into_iter();
            let dep_file=candidates.find(|file|file.release_type==1).or_else(||candidates.next())
                .context("required CurseForge dependency has no compatible file")?;
            if dep_file.mod_id != Some(dependency.mod_id) {
                bail!("CurseForge returned a file belonging to the wrong required dependency");
            }
            added+=add_curseforge_file_recursive(
                root,pack,dependency.mod_id,dep_project.data.name,dep_file,client,api_key,
                loader_type,visited,depth+1,created,
            ).await?;
        }
        Ok(added)
    })
}


#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurseForgePinStore {
    schema_version: u32,
    #[serde(default)]
    pins: Vec<CurseForgePin>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurseForgePin {
    metafile_path: String,
    project_id: u64,
    file_id: u64,
}
fn curseforge_pin_path(root: &Path) -> PathBuf { root.join(".ferrum").join("curseforge-pins.json") }
fn load_curseforge_pins(root: &Path) -> Result<CurseForgePinStore> {
    let directory=root.join(".ferrum");
    match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => bail!("Ferrum project metadata directory must be a real directory"),
        Ok(_) => {},
        Err(error) if error.kind()==std::io::ErrorKind::NotFound => return Ok(CurseForgePinStore{schema_version:1,pins:Vec::new()}),
        Err(error) => return Err(error.into()),
    }
    let path=curseforge_pin_path(root);
    let metadata=match std::fs::symlink_metadata(&path) {
        Ok(metadata)=>metadata,
        Err(error) if error.kind()==std::io::ErrorKind::NotFound => return Ok(CurseForgePinStore{schema_version:1,pins:Vec::new()}),
        Err(error)=>return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len()>1024*1024 {
        bail!("CurseForge pin store must be a regular file no larger than 1 MiB");
    }
    let store:CurseForgePinStore=serde_json::from_slice(&std::fs::read(path)?)?;
    if store.schema_version!=1 {bail!("unsupported CurseForge pin store schema");}
    let mut seen=std::collections::HashSet::new();
    for pin in &store.pins {
        if !pin.metafile_path.starts_with("mods/") || !pin.metafile_path.ends_with(".pw.toml")
            || pin.project_id==0 || pin.file_id==0 || !seen.insert(pin.metafile_path.clone()) {
            bail!("invalid or duplicate entry in CurseForge pin store");
        }
    }
    Ok(store)
}
fn save_curseforge_pins(root: &Path, store: &CurseForgePinStore) -> Result<()> {
    let directory=root.join(".ferrum");
    match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => bail!("Ferrum project metadata directory must be a real directory"),
        Ok(_) => {},
        Err(error) if error.kind()==std::io::ErrorKind::NotFound => std::fs::create_dir(&directory)?,
        Err(error)=>return Err(error.into()),
    }
    let contents=serde_json::to_vec_pretty(store)?;
    if contents.len()>1024*1024 {bail!("CurseForge pin store exceeds the 1 MiB size limit");}
    let path=curseforge_pin_path(root);
    let temp=directory.join("curseforge-pins.json.tmp");
    {
        use std::io::Write;
        let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        if let Err(error)=file.write_all(&contents).and_then(|_|file.sync_all()) {
            let _=std::fs::remove_file(&temp);return Err(error.into());
        }
    }
    if let Err(error)=replace_file(&temp,&path) {let _=std::fs::remove_file(&temp);return Err(error);}
    Ok(())
}
/// Persist an explicit pin for a CurseForge-managed metafile without changing Packwiz files.
pub fn set_curseforge_pin(root: &Path, metafile_path: &str, pinned: bool) -> Result<()> {
    if !metafile_path.starts_with("mods/") || !metafile_path.ends_with(".pw.toml") {
        bail!("pin target must be a Packwiz metafile under mods/");
    }
    let entry=list_mods(root)?.into_iter().find(|entry|entry.file==metafile_path && entry.metafile && entry.exists)
        .context("CurseForge pin target is not an existing indexed metafile")?;
    if entry.source!="CurseForge" {bail!("only CurseForge-managed metafiles can be pinned");}
    let project_id=entry.project_id.context("CurseForge metafile has no project ID")?.parse::<u64>()
        .context("CurseForge metafile has an invalid project ID")?;
    let file_id=entry.version_id.context("CurseForge metafile has no file ID")?.parse::<u64>()
        .context("CurseForge metafile has an invalid file ID")?;
    if project_id==0 || file_id==0 {bail!("CurseForge metafile contains invalid IDs");}
    let mut store=load_curseforge_pins(root)?;
    store.schema_version=1;
    store.pins.retain(|pin|pin.metafile_path!=metafile_path);
    if pinned {store.pins.push(CurseForgePin{metafile_path:metafile_path.to_string(),project_id,file_id});}
    store.pins.sort_by(|a,b|a.metafile_path.cmp(&b.metafile_path));
    save_curseforge_pins(root,&store)
}

#[derive(Clone, Debug, Serialize)]
pub struct CurseForgeUpdateProposal {
    pub metafile_path: String,
    pub project_id: u64,
    pub project_name: String,
    pub current_file_id: u64,
    pub current_file_name: String,
    pub available_file_id: u64,
    pub available_display_name: String,
    pub available_file_name: String,
    pub release_type: u32,
    pub date_published: Option<String>,
}

/// Discover compatible updates for every CurseForge-managed metafile. This is read-only.
pub async fn check_curseforge_updates(root: &Path, api_key: &str) -> Result<Vec<CurseForgeUpdateProposal>> {
    validate_curseforge_key(api_key)?;
    let client = curseforge_client()?;
    let entries = list_mods(root)?;
    let pins = load_curseforge_pins(root)?;
    let mut proposals = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries.into_iter().filter(|entry| entry.source == "CurseForge" && entry.metafile && entry.exists) {
        if pins.pins.iter().any(|pin|pin.metafile_path==entry.file) {continue;}
        let (Some(project_text), Some(file_text)) = (entry.project_id, entry.version_id) else { continue; };
        let (Ok(project_id), Ok(current_file_id)) = (project_text.parse::<u64>(), file_text.parse::<u64>()) else { continue; };
        if project_id == 0 || current_file_id == 0 || !seen.insert((entry.file.clone(), project_id)) { continue; }
        let project_url = format!("https://api.curseforge.com/v1/mods/{project_id}");
        let project: CurseForgeEnvelope<CurseForgeSearchProject> = curseforge_json(&client, &project_url, api_key).await
            .with_context(|| format!("looking up CurseForge project {project_id}"))?;
        if project.data.id != project_id || project.data.class_id != Some(6) { continue; }
        let current_url = format!("https://api.curseforge.com/v1/mods/{project_id}/files/{current_file_id}");
        let current: CurseForgeEnvelope<CurseForgeFile> = curseforge_json(&client, &current_url, api_key).await
            .with_context(|| format!("looking up installed CurseForge file {current_file_id}"))?;
        if current.data.id != current_file_id || current.data.mod_id != Some(project_id) { continue; }
        let versions = list_curseforge_versions(root, project_id, 50, api_key).await?;
        let latest = versions.iter().find(|file| file.release_type == 1).or_else(|| versions.first());
        let Some(latest) = latest else { continue; };
        if latest.id == current_file_id { continue; }
        proposals.push(CurseForgeUpdateProposal {
            metafile_path: entry.file,
            project_id,
            project_name: project.data.name,
            current_file_id,
            current_file_name: current.data.file_name,
            available_file_id: latest.id,
            available_display_name: latest.display_name.clone().unwrap_or_else(||latest.file_name.clone()),
            available_file_name: latest.file_name.clone(),
            release_type: latest.release_type,
            date_published: latest.date_published.clone(),
        });
    }
    proposals.sort_by(|a,b|a.project_name.to_lowercase().cmp(&b.project_name.to_lowercase()));
    Ok(proposals)
}

fn update_curseforge_metafile(original: &str, replacement: &CurseForgeFile, project_id: u64) -> Result<(toml::Value, String)> {
    let mut value: toml::Value = toml::from_str(original).context("parsing existing Packwiz metafile")?;
    let existing_project = value.get("update").and_then(|v|v.get("curseforge"))
        .and_then(|v|v.get("project-id")).and_then(toml::Value::as_integer)
        .and_then(|v|u64::try_from(v).ok());
    if existing_project != Some(project_id) {
        bail!("selected metafile no longer matches the CurseForge project");
    }
    let table = value.as_table_mut().context("Packwiz metafile root must be a table")?;
    table.insert("filename".into(), toml::Value::String(replacement.file_name.clone()));
    if let Some(url) = replacement.download_url.as_deref().filter(|u| {
        reqwest::Url::parse(u).ok().is_some_and(|url|url.scheme()=="https" && url.host_str().is_some_and(|h|h=="edge.forgecdn.net" || h=="media.forgecdn.net"))
    }) {
        let mut download = toml::map::Map::new();
        download.insert("url".into(), toml::Value::String(url.to_string()));
        if let Some(hash) = replacement.hashes.iter().find(|h|h.algo==1) {
            download.insert("hash-format".into(),toml::Value::String("sha1".into()));
            download.insert("hash".into(),toml::Value::String(hash.value.clone()));
        }
        table.insert("download".into(),toml::Value::Table(download));
    } else {
        table.remove("download");
    }
    table.get_mut("update").and_then(toml::Value::as_table_mut)
        .and_then(|update|update.get_mut("curseforge")).and_then(toml::Value::as_table_mut)
        .context("existing Packwiz metafile has no CurseForge update table")?
        .insert("file-id".into(),toml::Value::Integer(replacement.id as i64));
    let contents=toml::to_string_pretty(&value)?;
    Ok((value,contents))
}

/// Apply one selected CurseForge update, preserving custom metafile fields and rolling back on validation failure.
pub async fn apply_curseforge_update(root: &Path, metafile_path: &str, project_id: u64, file_id: u64, api_key: &str) -> Result<u64> {
    validate_curseforge_key(api_key)?;
    if project_id==0 || file_id==0 || !metafile_path.starts_with("mods/") || !metafile_path.ends_with(".pw.toml") {
        bail!("invalid CurseForge update target");
    }
    let target=join(root,metafile_path)?;
    let metadata=std::fs::symlink_metadata(&target)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len()>1024*1024 {
        bail!("update target must be a regular Packwiz metafile no larger than 1 MiB");
    }
    let original=std::fs::read_to_string(&target)?;
    let existing:toml::Value=toml::from_str(&original).context("parsing existing Packwiz metafile")?;
    let cf=existing.get("update").and_then(|v|v.get("curseforge")).context("metafile is not CurseForge-managed")?;
    let existing_project=cf.get("project-id").and_then(toml::Value::as_integer).and_then(|v|u64::try_from(v).ok());
    let previous_file_id=cf.get("file-id").and_then(toml::Value::as_integer).and_then(|v|u64::try_from(v).ok())
        .context("metafile has no valid CurseForge file ID")?;
    if existing_project!=Some(project_id) { bail!("selected metafile no longer matches the CurseForge project"); }
    let client=curseforge_client()?;
    let url=format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}");
    let response:CurseForgeEnvelope<CurseForgeFile>=curseforge_json(&client,&url,api_key).await
        .context("resolving selected CurseForge update")?;
    let selected=response.data;
    if selected.id!=file_id || selected.mod_id!=Some(project_id) { bail!("selected CurseForge file does not belong to this project"); }
    let compatible=list_curseforge_versions(root,project_id,50,api_key).await?;
    if !compatible.iter().any(|candidate|candidate.id==file_id) {
        bail!("selected CurseForge file is not compatible with this Minecraft version and loader");
    }
    safe_filename(&selected.file_name)?;
    let (_updated,contents)=update_curseforge_metafile(&original,&selected,project_id)?;
    let temp=target.with_file_name(format!(".{}.ferrum-tmp",target.file_name().and_then(|v|v.to_str()).unwrap_or("mod.pw.toml")));
    {
        use std::io::Write;
        let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)
            .context("creating staged CurseForge update metafile")?;
        if let Err(error)=file.write_all(contents.as_bytes()).and_then(|_|file.sync_all()) {
            let _=std::fs::remove_file(&temp);return Err(error.into());
        }
    }
    if let Err(error)=replace_file(&temp,&target) {let _=std::fs::remove_file(&temp);return Err(error);}
    if let Err(error)=refresh(root).and_then(|_|validate(root)) {
        std::fs::write(&target,&original).context("restoring metafile after failed CurseForge update validation")?;
        let _=refresh(root);
        return Err(error).context("validating updated CurseForge project");
    }
    Ok(previous_file_id)
}

pub async fn search_modrinth_mods(root: &Path, query: &str, limit: u32) -> Result<Vec<ModrinthSearchResult>> {
    let pack = open(root)?;
    let loader = [
        ("fabric", pack.versions.fabric.as_deref()),
        ("quilt", pack.versions.quilt.as_deref()),
        ("forge", pack.versions.forge.as_deref()),
        ("neoforge", pack.versions.neoforge.as_deref()),
    ].into_iter().find_map(|(name, version)| version.map(|_| name))
        .context("select a mod loader in this Packwiz project before searching")?;
    let query = query.trim();
    let limit = limit.clamp(1, 50);
    let facets = serde_json::json!([
        ["project_type:mod"],
        [format!("versions:{}", pack.versions.minecraft)],
        [format!("categories:{loader}")]
    ]);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("FerrumLauncher/1.0 (Minecraft Modpack Studio)")
        .build()?;
    let facets_json = facets.to_string();
    let limit_string = limit.to_string();
    let response: ModrinthSearchEnvelope = client.get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", query),
            ("facets", facets_json.as_str()),
            ("limit", limit_string.as_str()),
            ("index", if query.is_empty() { "downloads" } else { "relevance" }),
        ])
        .send().await.context("connecting to Modrinth")?
        .error_for_status().context("Modrinth search request failed")?
        .json().await.context("reading Modrinth search results")?;
    Ok(response.hits.into_iter().map(|hit| ModrinthSearchResult {
        project_id: hit.project_id,
        slug: hit.slug,
        title: hit.title,
        description: hit.description,
        downloads: hit.downloads,
        icon_url: hit.icon_url,
    }).collect())
}


/// A user-facing compatible release candidate for a Modrinth project.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ModrinthVersionSummary {
    pub id: String,
    pub version_number: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub date_published: Option<String>,
}

pub async fn list_modrinth_versions(root: &Path, project_id: &str, limit: u32) -> Result<Vec<ModrinthVersionSummary>> {
    if !modrinth_id(project_id) { bail!("invalid Modrinth project ID"); }
    let pack = open(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before browsing versions")?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("FerrumLauncher/1.0 (Minecraft Modpack Studio)")
        .build()?;
    let loaders = serde_json::to_string(&[loader])?;
    let games = serde_json::to_string(&[pack.versions.minecraft.as_str()])?;
    let url = reqwest::Url::parse_with_params(
        &format!("https://api.modrinth.com/v2/project/{project_id}/version"),
        &[("loaders", loaders.as_str()), ("game_versions", games.as_str())],
    )?;
    let versions: Vec<ModrinthVersion> = modrinth_json(&client, url.as_str()).await
        .context("fetching compatible Modrinth versions")?;
    let mut result = Vec::new();
    for version in versions {
        if version.project_id.as_deref() != Some(project_id)
            || !modrinth_id(&version.id)
            || !version.game_versions.iter().any(|v| v == &pack.versions.minecraft)
            || !version.loaders.iter().any(|v| v == loader) {
            continue;
        }
        result.push(ModrinthVersionSummary {
            id: version.id,
            version_number: version.version_number,
            version_type: version.version_type,
            game_versions: version.game_versions,
            loaders: version.loaders,
            date_published: version.date_published,
        });
        if result.len() >= limit.clamp(1, 50) as usize { break; }
    }
    Ok(result)
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ModrinthUpdateProposal {
    pub metafile_path: String,
    pub project_id: String,
    pub project_title: String,
    pub current_version_id: String,
    pub current_version_number: Option<String>,
    pub available_version_id: String,
    pub available_version_number: String,
    pub version_type: String,
    pub date_published: Option<String>,
    pub filename: String,
}

/// Apply an explicit replacement URL to one direct-source Packwiz metafile.
pub fn apply_direct_url_update(
    root: &Path,
    metafile_path: &str,
    expected_current_url: &str,
    replacement_url: &str,
) -> Result<(String, String)> {
    if !metafile_path.starts_with("mods/") || !metafile_path.ends_with(".pw.toml") {
        bail!("update target must be a Packwiz metafile under mods/");
    }
    let validate_url = |value: &str| -> Result<()> {
        let url = reqwest::Url::parse(value).context("parsing direct-source URL")?;
        if url.scheme() != "https" || url.host_str().is_none()
            || !url.username().is_empty() || url.password().is_some()
            || url.fragment().is_some() {
            bail!("direct-source update URLs must use HTTPS, have a host, and contain no credentials or fragment");
        }
        Ok(())
    };
    validate_url(expected_current_url)?;
    validate_url(replacement_url)?;
    if expected_current_url == replacement_url { bail!("replacement URL is already installed"); }
    let entry = list_mods(root)?.into_iter()
        .find(|entry| entry.file == metafile_path && entry.metafile && entry.exists)
        .context("direct-source update target is not an existing indexed Packwiz metafile")?;
    if entry.source != "Direct URL" || entry.download_url.as_deref() != Some(expected_current_url) {
        bail!("selected metafile is no longer the expected direct-source entry");
    }
    let target = join(root, metafile_path)?;
    let metadata = std::fs::symlink_metadata(&target)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > 1024 * 1024 {
        bail!("update target must be a regular Packwiz metafile no larger than 1 MiB");
    }
    let original = std::fs::read_to_string(&target)?;
    let mut value: toml::Value = toml::from_str(&original).context("parsing direct-source Packwiz metafile")?;
    if value.get("update").is_some() {
        bail!("only direct-source metafiles without provider update metadata can use URL replacement");
    }
    let download = value.get_mut("download").and_then(toml::Value::as_table_mut)
        .context("direct-source metafile has no download table")?;
    if download.get("url").and_then(toml::Value::as_str) != Some(expected_current_url) {
        bail!("direct-source URL changed since the update was reviewed");
    }
    download.insert("url".into(), toml::Value::String(replacement_url.to_string()));
    // The old checksum describes the old download and must never be retained for a new URL.
    download.remove("hash");
    download.remove("hash-format");
    let contents = toml::to_string_pretty(&value)?;
    let temp = target.with_file_name(format!(".{}.ferrum-direct-update", target.file_name().and_then(|v|v.to_str()).unwrap_or("mod.pw.toml")));
    {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)
            .context("creating staged direct-source update metafile")?;
        if let Err(error) = file.write_all(contents.as_bytes()).and_then(|_|file.sync_all()) {
            let _=std::fs::remove_file(&temp);
            return Err(error.into());
        }
    }
    if let Err(error) = replace_file(&temp, &target) {
        let _=std::fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = refresh(root).and_then(|_|validate(root)) {
        std::fs::write(&target, &original).context("restoring metafile after failed direct-source update validation")?;
        let _=refresh(root);
        return Err(error).context("validating direct-source update");
    }
    Ok((expected_current_url.to_string(), replacement_url.to_string()))
}

pub async fn check_modrinth_updates(root: &Path) -> Result<Vec<ModrinthUpdateProposal>> {
    let pack = open(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before checking updates")?.to_string();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("FerrumLauncher/1.0 (Minecraft Modpack Studio)")
        .build()?;
    let entries = list_mods(root)?;
    let pins = load_modrinth_pins(root)?;
    let mut proposals = Vec::new();
    for entry in entries.into_iter().filter(|entry| entry.source == "Modrinth" && entry.metafile && entry.exists) {
        if pins.pins.iter().any(|pin| pin.metafile_path == entry.file) { continue; }
        let (Some(project_id), Some(current_version_id)) = (entry.project_id, entry.version_id) else { continue; };
        if !modrinth_id(&project_id) || !modrinth_id(&current_version_id) {
            continue;
        }
        let project: ModrinthProject = modrinth_json(&client, &format!("https://api.modrinth.com/v2/project/{project_id}"))
            .await.with_context(|| format!("looking up Modrinth project {project_id}"))?;
        if project.id != project_id || project.project_type != "mod" { continue; }
        let current: ModrinthVersion = modrinth_json(&client, &format!("https://api.modrinth.com/v2/version/{current_version_id}"))
            .await.with_context(|| format!("looking up installed Modrinth version {current_version_id}"))?;
        if current.project_id.as_deref() != Some(project_id.as_str()) { continue; }
        let loaders = serde_json::to_string(&[loader.as_str()])?;
        let games = serde_json::to_string(&[pack.versions.minecraft.as_str()])?;
        let url = reqwest::Url::parse_with_params(
            &format!("https://api.modrinth.com/v2/project/{project_id}/version"),
            &[("loaders", loaders.as_str()), ("game_versions", games.as_str())],
        )?;
        let versions: Vec<ModrinthVersion> = modrinth_json(&client, url.as_str()).await
            .with_context(|| format!("checking compatible versions for {}", project.title))?;
        let latest = versions.iter()
            .find(|v| v.version_type == "release")
            .or(versions.first());
        let Some(latest) = latest else { continue; };
        if latest.id == current_version_id || latest.project_id.as_deref() != Some(project_id.as_str())
            || !latest.game_versions.iter().any(|v| v == &pack.versions.minecraft)
            || !latest.loaders.iter().any(|v| v == &loader) {
            continue;
        }
        let Some(file) = latest.files.iter().find(|f| f.primary).or(latest.files.first()) else { continue; };
        proposals.push(ModrinthUpdateProposal {
            metafile_path: entry.file,
            project_id,
            project_title: project.title,
            current_version_id,
            current_version_number: Some(current.version_number),
            available_version_id: latest.id.clone(),
            available_version_number: latest.version_number.clone(),
            version_type: latest.version_type.clone(),
            date_published: latest.date_published.clone(),
            filename: file.filename.clone(),
        });
    }
    proposals.sort_by(|a,b| a.project_title.to_lowercase().cmp(&b.project_title.to_lowercase()));
    Ok(proposals)
}

fn update_modrinth_metafile(original: &str, replacement: &str, project_id: &str, version_id: &str) -> Result<(toml::Value, String)> {
    let mut value: toml::Value = toml::from_str(original).context("parsing existing Packwiz metafile")?;
    let generated: toml::Value = toml::from_str(replacement).context("parsing replacement Packwiz metafile")?;
    let table = value.as_table_mut().context("Packwiz metafile root must be a table")?;
    let generated_table = generated.as_table().context("generated metafile is invalid")?;
    for key in ["filename", "download"] {
        if let Some(field) = generated_table.get(key) { table.insert(key.into(), field.clone()); }
    }
    let update = table.get_mut("update").and_then(toml::Value::as_table_mut)
        .context("existing Packwiz metafile has no update table")?;
    let modrinth = update.get_mut("modrinth").and_then(toml::Value::as_table_mut)
        .context("existing Packwiz metafile has no Modrinth update table")?;
    if modrinth.get("mod-id").and_then(toml::Value::as_str) != Some(project_id) {
        bail!("selected metafile no longer matches the Modrinth project");
    }
    modrinth.insert("version".into(), toml::Value::String(version_id.to_string()));
    let contents = toml::to_string_pretty(&value)?;
    Ok((value, contents))
}

/// Apply one explicitly selected Modrinth update. Other mods and metafiles remain untouched.
pub async fn apply_modrinth_update(
    root: &Path,
    metafile_path: &str,
    project_id: &str,
    version_id: &str,
) -> Result<(String, String)> {
    if !modrinth_id(project_id) || !modrinth_id(version_id) { bail!("invalid Modrinth project or version ID"); }
    if !metafile_path.starts_with("mods/") || !metafile_path.ends_with(".pw.toml") {
        bail!("update target must be a Packwiz metafile under mods/");
    }
    let pack = open(root)?;
    let loader = selected_loader(&pack).context("select a mod loader before applying updates")?.to_string();
    let target = join(root, metafile_path)?;
    let metadata = std::fs::symlink_metadata(&target)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > 1024 * 1024 {
        bail!("update target must be a regular Packwiz metafile no larger than 1 MiB");
    }
    let original = std::fs::read_to_string(&target)?;
    let existing_value: toml::Value = toml::from_str(&original).context("parsing existing Packwiz metafile")?;
    let existing_project = existing_value.get("update").and_then(|v|v.get("modrinth"))
        .and_then(|v|v.get("mod-id")).and_then(toml::Value::as_str);
    if existing_project != Some(project_id) { bail!("selected metafile no longer matches the Modrinth project"); }
    let previous_version = existing_value.get("update").and_then(|v|v.get("modrinth"))
        .and_then(|v|v.get("version")).and_then(toml::Value::as_str)
        .context("existing metafile has no pinned Modrinth version")?.to_string();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("FerrumLauncher/1.0 (Minecraft Modpack Studio)")
        .build()?;
    let project: ModrinthProject = modrinth_json(&client, &format!("https://api.modrinth.com/v2/project/{project_id}"))
        .await.context("looking up Modrinth project")?;
    let version: ModrinthVersion = modrinth_json(&client, &format!("https://api.modrinth.com/v2/version/{version_id}"))
        .await.context("looking up selected Modrinth version")?;
    if project.id != project_id || project.project_type != "mod"
        || version.project_id.as_deref() != Some(project_id)
        || !version.game_versions.iter().any(|v|v == &pack.versions.minecraft)
        || !version.loaders.iter().any(|v|v == &loader) {
        bail!("selected Modrinth version is not compatible with this project");
    }
    if previous_version == version.id { bail!("selected version is already installed"); }
    let (_generated_path, generated) = modrinth_metafile(root, &project, &version)?;
    let (_updated_value, contents) = update_modrinth_metafile(&original, &generated, project_id, &version.id)?;
    let temp = target.with_file_name(format!(".{}.ferrum-tmp", target.file_name().and_then(|v|v.to_str()).unwrap_or("mod.pw.toml")));
    {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)
            .context("creating staged Modrinth update metafile")?;
        if let Err(error) = file.write_all(contents.as_bytes()).and_then(|_|file.sync_all()) {
            let _=std::fs::remove_file(&temp); return Err(error.into());
        }
    }
    if let Err(error) = replace_file(&temp, &target) {
        let _=std::fs::remove_file(&temp); return Err(error);
    }
    if let Err(error) = refresh(root).and_then(|_|validate(root)) {
        std::fs::write(&target, &original).context("restoring metafile after failed update validation")?;
        let _=refresh(root);
        return Err(error).context("validating updated Packwiz project");
    }
    Ok((previous_version, version.id))
}

#[derive(Clone, Debug, serde::Deserialize)]
struct ModrinthProject {
    id: String,
    title: String,
    project_type: String,
}
#[derive(Clone, Debug, serde::Deserialize)]
struct ModrinthVersion {
    id: String,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    version_number: String,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    date_published: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    files: Vec<ModrinthFile>,
    #[serde(default)]
    dependencies: Vec<ModrinthDependency>,
}
#[derive(Clone, Debug, serde::Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    hashes: ModrinthHashes,
}
#[derive(Clone, Debug, Default, serde::Deserialize)]
struct ModrinthHashes {
    sha1: Option<String>,
    sha512: Option<String>,
}
#[derive(Clone, Debug, serde::Deserialize)]
struct ModrinthDependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

fn modrinth_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.bytes().all(|b| b.is_ascii_alphanumeric())
}
async fn modrinth_json<T: serde::de::DeserializeOwned>(client: &reqwest::Client, url: &str) -> Result<T> {
    Ok(client.get(url).send().await?.error_for_status()?.json().await?)
}
fn selected_loader(pack: &Pack) -> Option<&str> {
    if pack.versions.quilt.is_some() { Some("quilt") }
    else if pack.versions.fabric.is_some() { Some("fabric") }
    else if pack.versions.neoforge.is_some() { Some("neoforge") }
    else if pack.versions.forge.is_some() { Some("forge") }
    else { None }
}
fn modrinth_project_exists(root: &Path, project_id: &str) -> Result<bool> {
    let pack = open(root)?;
    for entry in index(root, &pack)?.files.into_iter().filter(|entry| entry.file.starts_with("mods/") && entry.file.ends_with(".pw.toml")) {
        let path = join(root, &entry.file)?;
        if !path.is_file() { continue; }
        let raw = read(&path, 1024 * 1024)?;
        let Ok(value) = toml::from_str::<toml::Value>(std::str::from_utf8(&raw)?) else { continue; };
        let id = value.get("update").and_then(|v|v.get("modrinth"))
            .and_then(|v|v.get("mod-id")).and_then(toml::Value::as_str);
        if id == Some(project_id) { return Ok(true); }
    }
    Ok(false)
}
fn modrinth_metafile(root: &Path, project: &ModrinthProject, version: &ModrinthVersion) -> Result<(PathBuf, String)> {
    let file = version.files.iter().find(|f|f.primary).or(version.files.first())
        .context("Modrinth version has no downloadable files")?;
    if file.filename.is_empty() || file.filename=="." || file.filename==".." ||
       file.filename.contains('/') || file.filename.contains('\\') || file.filename.contains('\0') {
        bail!("Modrinth returned an unsafe filename");
    }
    let url = reqwest::Url::parse(&file.url).context("invalid Modrinth download URL")?;
    if url.scheme()!="https" || url.host_str()!=Some("cdn.modrinth.com") {
        bail!("refusing Modrinth download URL outside cdn.modrinth.com");
    }
    let (hash_format, digest) = file.hashes.sha1.as_deref().map(|v|("sha1",v))
        .or_else(||file.hashes.sha512.as_deref().map(|v|("sha512",v)))
        .context("Modrinth file has no SHA-1 or SHA-512 hash")?;
    if digest.len() != if hash_format=="sha1" {40} else {128} || !digest.bytes().all(|b|b.is_ascii_hexdigit()) {
        bail!("Modrinth returned an invalid file hash");
    }
    let stem = Path::new(&file.filename).file_stem().and_then(|v|v.to_str()).filter(|v|!v.is_empty())
        .context("Modrinth filename has no valid stem")?;
    let meta_path = join(root, &format!("mods/{stem}.pw.toml"))?;
    let mut value=toml::map::Map::new();
    value.insert("name".into(),toml::Value::String(project.title.clone()));
    value.insert("filename".into(),toml::Value::String(file.filename.clone()));
    value.insert("side".into(),toml::Value::String("both".into()));
    let mut download=toml::map::Map::new();
    download.insert("url".into(),toml::Value::String(file.url.clone()));
    download.insert("hash-format".into(),toml::Value::String(hash_format.into()));
    download.insert("hash".into(),toml::Value::String(digest.into()));
    value.insert("download".into(),toml::Value::Table(download));
    let mut update=toml::map::Map::new();
    let mut mr=toml::map::Map::new();
    mr.insert("mod-id".into(),toml::Value::String(project.id.clone()));
    mr.insert("version".into(),toml::Value::String(version.id.clone()));
    update.insert("modrinth".into(),toml::Value::Table(mr));
    value.insert("update".into(),toml::Value::Table(update));
    Ok((meta_path,toml::to_string_pretty(&toml::Value::Table(value))?))
}

/// Add one Modrinth project and its required project/version dependencies to a Packwiz project.
/// All API responses and target paths are validated before any new metafile is written.
pub async fn add_modrinth_project(root: &Path, project_id: &str, requested_version_id: Option<&str>) -> Result<String> {
    let project_id=project_id.trim();
    if !modrinth_id(project_id) { bail!("invalid Modrinth project ID"); }
    let pack=open(root)?;
    let loader=selected_loader(&pack).context("select a mod loader before adding mods")?.to_string();
    let client=reqwest::Client::builder().timeout(std::time::Duration::from_secs(30))
        .user_agent("FerrumLauncher/1.0 (Minecraft Modpack Studio)").build()?;
    let mut queue=std::collections::VecDeque::from([(project_id.to_string(),requested_version_id.map(str::to_string))]);
    let mut visited=std::collections::HashSet::new();
    let mut pending:Vec<(PathBuf,String)>=Vec::new();
    while let Some((id,pinned_version))=queue.pop_front() {
        if visited.len()>=128 { bail!("Modrinth dependency graph exceeded the 128-mod safety limit"); }
        if !modrinth_id(&id) { bail!("Modrinth returned an invalid dependency ID"); }
        if !visited.insert(id.clone()) || modrinth_project_exists(root,&id)? { continue; }
        let project:ModrinthProject=modrinth_json(&client,&format!("https://api.modrinth.com/v2/project/{id}"))
            .await.with_context(||format!("looking up Modrinth project {id}"))?;
        if project.project_type!="mod" || project.id!=id { bail!("'{}' is not a valid Modrinth mod project",project.title); }
        let version:ModrinthVersion=if let Some(version_id)=pinned_version.as_deref() {
            if !modrinth_id(version_id) { bail!("invalid pinned Modrinth version ID"); }
            modrinth_json(&client,&format!("https://api.modrinth.com/v2/version/{version_id}"))
                .await.with_context(||format!("looking up pinned Modrinth version {version_id}"))?
        } else {
            let loaders=serde_json::to_string(&[loader.as_str()])?;
            let games=serde_json::to_string(&[pack.versions.minecraft.as_str()])?;
            let url=reqwest::Url::parse_with_params(
                &format!("https://api.modrinth.com/v2/project/{id}/version"),
                &[("loaders",loaders.as_str()),("game_versions",games.as_str())])?;
            let versions:Vec<ModrinthVersion>=modrinth_json(&client,url.as_str()).await?;
            versions.iter().find(|v|v.version_type=="release").or(versions.first())
                .cloned().context("no compatible Modrinth version was found")?
        };
        if version.project_id.as_deref()!=Some(id.as_str())
            || !version.game_versions.iter().any(|v|v==&pack.versions.minecraft)
            || !version.loaders.iter().any(|v|v==&loader) {
            bail!("Modrinth version {} is incompatible with Minecraft {} / {}",version.id,pack.versions.minecraft,loader);
        }
        let (path,contents)=modrinth_metafile(root,&project,&version)?;
        if pending.iter().any(|(existing,_)|existing==&path) || path.exists() {
            bail!("a Packwiz metafile already exists for '{}'",project.title);
        }
        pending.push((path,contents));
        for dependency in version.dependencies.iter().filter(|d|d.dependency_type=="required") {
            if let Some(dep_id)=dependency.project_id.clone() {
                queue.push_back((dep_id,dependency.version_id.clone()));
            } else if let Some(version_id)=dependency.version_id.as_deref() {
                if !modrinth_id(version_id) { bail!("Modrinth returned an invalid dependency version ID"); }
                let pinned:ModrinthVersion=modrinth_json(&client,&format!("https://api.modrinth.com/v2/version/{version_id}")).await?;
                let dep_id=pinned.project_id.context("pinned Modrinth dependency has no project ID")?;
                queue.push_back((dep_id,Some(version_id.to_string())));
            }
        }
    }
    std::fs::create_dir_all(root.join("mods"))?;
    let mut created=Vec::new();
    for (path,contents) in &pending {
        let result=(||->Result<()>{
            use std::io::Write;
            let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(error)=result {
            for created_path in &created { let _=std::fs::remove_file(created_path); }
            return Err(error).context("writing Modrinth Packwiz metafiles");
        }
        created.push(path.clone());
    }
    if let Err(error)=refresh(root).and_then(|_|validate(root)) {
        for created_path in &created { let _=std::fs::remove_file(created_path); }
        let _=refresh(root);
        return Err(error).context("validating the updated Packwiz project");
    }
    Ok(format!("Added {} Modrinth mod(s), including required dependencies, for Minecraft {} / {}.",pending.len(),pack.versions.minecraft,loader))
}


/// Export a self-contained Packwiz project archive. Ferrum's private state is
/// excluded because it is not part of the Packwiz index.
pub fn export_packwiz_archive(root: &Path, destination: &Path) -> Result<(PathBuf, usize)> {
    let destination = if destination.is_absolute() { destination.to_path_buf() } else { std::env::current_dir()?.join(destination) };
    let canonical_root = root.canonicalize().context("resolving Packwiz project root")?;
    if destination.starts_with(&canonical_root) { bail!("export destination must be outside the Packwiz project folder"); }
    refresh(root)?;
    let pack = open(root)?;
    let idx = index(root, &pack)?;
    if idx.files.len() > 50_000 { bail!("Packwiz project has too many files to export"); }
    if let Some(parent) = destination.parent() { std::fs::create_dir_all(parent)?; }
    let temp = destination.with_extension(format!("{}.{}.{}.tmp",
        destination.extension().and_then(|v| v.to_str()).unwrap_or("zip"),
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    let result = (|| -> Result<()> {
        let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let mut archive = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for name in std::iter::once("pack.toml".to_string()).chain(std::iter::once(pack.index.file.clone())).chain(idx.files.iter().map(|entry| entry.file.clone())) {
            let source = if name == "pack.toml" { root.join("pack.toml") } else { join(root, &name)? };
            let metadata = std::fs::symlink_metadata(&source)?;
            if metadata.file_type().is_symlink() || !metadata.is_file() { bail!("refusing to export unsafe Packwiz entry '{}'", name); }
            if name.starts_with('/') || name.contains('\\') || name.split('/').any(|part| part == ".." || part.is_empty()) { bail!("unsafe Packwiz archive path '{}'", name); }
            archive.start_file(&name, options)?;
            use std::io::Write;
            archive.write_all(&read(&source, 2 * 1024 * 1024 * 1024)?)?;
        }
        archive.finish()?;
        Ok(())
    })();
    if let Err(error) = result { let _ = std::fs::remove_file(&temp); return Err(error); }
    if destination.exists() {
        let metadata = std::fs::symlink_metadata(&destination)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() { let _ = std::fs::remove_file(&temp); bail!("export destination must be a regular file"); }
        std::fs::remove_file(&destination)?;
    }
    std::fs::rename(&temp, &destination).context("publishing Packwiz archive")?;
    Ok((destination, idx.files.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp_project(label:&str)->PathBuf {
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("ferrum-packwiz-{label}-{}-{nonce}",std::process::id()))
    }
    #[test]
    fn modrinth_pins_persist_outside_packwiz_index_and_control_update_discovery() {
        let root = temp_project("modrinth-pins");
        create(&root, "Example", "1.21.4", Some(("fabric", "0.16.9")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        let metafile = r#"
name = "Example Mod"
filename = "example.jar"
side = "both"
[download]
url = "https://cdn.modrinth.com/example.jar"
hash-format = "sha1"
hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
[update.modrinth]
mod-id = "A1b2C3d4"
version = "V1a2B3c4"
"#;
        std::fs::write(root.join("mods/example.pw.toml"), metafile).unwrap();
        refresh(&root).unwrap();
        assert_eq!(validate(&root).unwrap(), 1);
        let before = std::fs::read(root.join("index.toml")).unwrap();
        set_modrinth_pin(&root, "mods/example.pw.toml", true).unwrap();
        let store = load_modrinth_pins(&root).unwrap();
        assert_eq!(store.pins.len(), 1);
        assert_eq!(store.pins[0].version_id, "V1a2B3c4");
        assert_eq!(std::fs::read(root.join("index.toml")).unwrap(), before);
        set_modrinth_pin(&root, "mods/example.pw.toml", false).unwrap();
        assert!(load_modrinth_pins(&root).unwrap().pins.is_empty());
        assert_eq!(validate(&root).unwrap(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn curseforge_loader_mapping_and_credential_validation_are_strict() {
        assert_eq!(curseforge_loader_type("forge").unwrap(), 1);
        assert_eq!(curseforge_loader_type("fabric").unwrap(), 4);
        assert_eq!(curseforge_loader_type("quilt").unwrap(), 5);
        assert_eq!(curseforge_loader_type("neoforge").unwrap(), 6);
        assert!(curseforge_loader_type("vanilla").is_err());
        assert!(validate_curseforge_key("valid-api-key").is_ok());
        assert!(validate_curseforge_key("").is_err());
        assert!(validate_curseforge_key("bad\nkey").is_err());
        assert!(validate_curseforge_key(&"x".repeat(513)).is_err());
    }

    #[test]
    fn curseforge_pins_persist_outside_packwiz_index_and_control_update_discovery() {
        let root = temp_project("curseforge-pins");
        create(&root, "Example", "1.21.4", Some(("fabric", "0.16.9")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        let metafile = r#"
name = "Example Mod"
filename = "example.jar"
side = "both"
[update.curseforge]
project-id = 12345
file-id = 67890
"#;
        std::fs::write(root.join("mods/example.pw.toml"), metafile).unwrap();
        refresh(&root).unwrap();
        let before=std::fs::read(root.join("index.toml")).unwrap();
        set_curseforge_pin(&root,"mods/example.pw.toml",true).unwrap();
        let store=load_curseforge_pins(&root).unwrap();
        assert_eq!(store.pins.len(),1);
        assert_eq!(store.pins[0].project_id,12345);
        assert_eq!(store.pins[0].file_id,67890);
        assert_eq!(std::fs::read(root.join("index.toml")).unwrap(),before);
        set_curseforge_pin(&root,"mods/example.pw.toml",false).unwrap();
        assert!(load_curseforge_pins(&root).unwrap().pins.is_empty());
        assert_eq!(validate(&root).unwrap(),1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn direct_url_update_changes_only_selected_metafile_and_removes_stale_hash() {
        let root = temp_project("direct-url-update");
        create(&root, "Example", "1.21.4", Some(("fabric", "0.16.9")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        let original = r#"
name = "Direct Mod"
filename = "direct.jar"
side = "both"
[download]
url = "https://downloads.example.com/old.jar"
hash-format = "sha256"
hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
[custom]
keep = "yes"
"#;
        std::fs::write(root.join("mods/direct.pw.toml"), original).unwrap();
        refresh(&root).unwrap();
        let (old, new) = apply_direct_url_update(
            &root, "mods/direct.pw.toml",
            "https://downloads.example.com/old.jar",
            "https://downloads.example.com/new.jar",
        ).unwrap();
        assert_eq!(old, "https://downloads.example.com/old.jar");
        assert_eq!(new, "https://downloads.example.com/new.jar");
        let updated: toml::Value = toml::from_str(&std::fs::read_to_string(root.join("mods/direct.pw.toml")).unwrap()).unwrap();
        assert_eq!(updated["download"]["url"].as_str(), Some("https://downloads.example.com/new.jar"));
        assert!(updated["download"].get("hash").is_none());
        assert_eq!(updated["custom"]["keep"].as_str(), Some("yes"));
        assert_eq!(list_mods(&root).unwrap()[0].download_url.as_deref(), Some("https://downloads.example.com/new.jar"));
        assert_eq!(validate(&root).unwrap(), 1);
        assert!(apply_direct_url_update(&root, "mods/direct.pw.toml",
            "https://downloads.example.com/old.jar", "https://downloads.example.com/other.jar").is_err());
        assert!(apply_direct_url_update(&root, "mods/direct.pw.toml",
            "https://downloads.example.com/new.jar", "http://downloads.example.com/insecure.jar").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn curseforge_metafile_creation_records_exact_project_and_file_ids() {
        let root = temp_project("curseforge-add");
        create(&root, "Example", "1.21.4", Some(("fabric", "0.16.9")), None).unwrap();
        let file = CurseForgeFile {
            id: 67890, mod_id: Some(12345), display_name: Some("Example Mod".into()),
            file_name: "example-1.0.jar".into(), release_type: 1,
            date_published: None, download_url: Some("https://edge.forgecdn.net/example.jar".into()),
            hashes: vec![CurseForgeHash { value: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(), algo: 1 }],
            dependencies: Vec::new(),
        };
        let path = create_curseforge_metafile(&root, 12345, "Example Mod", &file).unwrap();
        let value: toml::Value = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["update"]["curseforge"]["project-id"].as_integer(), Some(12345));
        assert_eq!(value["update"]["curseforge"]["file-id"].as_integer(), Some(67890));
        assert_eq!(value["download"]["url"].as_str(), Some("https://edge.forgecdn.net/example.jar"));
        refresh(&root).unwrap();
        assert_eq!(list_mods(&root).unwrap().iter().filter(|entry|entry.source=="CurseForge").count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn curseforge_update_patch_preserves_custom_fields_and_changes_selected_file() {
        let original = r#"
name = "Example"
filename = "old.jar"
side = "both"
[download]
url = "https://edge.forgecdn.net/old.jar"
hash-format = "sha1"
hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
[update.curseforge]
project-id = 12345
file-id = 67890
[custom]
keep = "yes"
"#;
        let replacement = CurseForgeFile {
            id: 67891, mod_id: Some(12345), display_name: Some("Example 1.1".into()),
            file_name: "new.jar".into(), release_type: 1,
            date_published: None,
            download_url: Some("https://edge.forgecdn.net/new.jar".into()),
            hashes: vec![CurseForgeHash { value: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(), algo: 1 }],
            dependencies: Vec::new(),
        };
        let (updated, rendered) = update_curseforge_metafile(original, &replacement, 12345).unwrap();
        assert_eq!(updated["update"]["curseforge"]["file-id"].as_integer(), Some(67891));
        assert_eq!(updated["filename"].as_str(), Some("new.jar"));
        assert_eq!(updated["custom"]["keep"].as_str(), Some("yes"));
        assert!(rendered.contains("keep = \"yes\""));
        assert!(update_curseforge_metafile(original, &replacement, 99999).is_err());
    }

    #[test]
    fn modrinth_update_patch_preserves_custom_metadata_and_changes_only_selected_version() {
        let original = r#"
name = "Example Mod"
filename = "example-old.jar"
side = "both"
[download]
url = "https://cdn.modrinth.com/old.jar"
hash-format = "sha1"
hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
[update.modrinth]
mod-id = "A1b2C3d4"
version = "OldVersion1"
[custom]
keep = "user value"
"#;
        let replacement = r#"
name = "Example Mod"
filename = "example-new.jar"
side = "both"
[download]
url = "https://cdn.modrinth.com/new.jar"
hash-format = "sha512"
hash = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
[update.modrinth]
mod-id = "A1b2C3d4"
version = "NewVersion2"
"#;
        let (updated, rendered) = update_modrinth_metafile(original, replacement, "A1b2C3d4", "NewVersion2").unwrap();
        assert_eq!(updated["update"]["modrinth"]["version"].as_str(), Some("NewVersion2"));
        assert_eq!(updated["custom"]["keep"].as_str(), Some("user value"));
        assert_eq!(updated["filename"].as_str(), Some("example-new.jar"));
        assert!(rendered.contains("user value"));
        assert!(update_modrinth_metafile(original, replacement, "Different1", "NewVersion2").is_err());
    }

    #[test]
    fn modrinth_ids_and_download_metadata_are_validated() {
        assert!(modrinth_id("A1b2C3d4"));
        assert!(!modrinth_id("../evil"));
        assert!(!modrinth_id(""));
        let project = ModrinthProject {
            id: "A1b2C3d4".into(),
            title: "Example".into(),
            project_type: "mod".into(),
        };
        let version = ModrinthVersion {
            id: "V1a2B3c4".into(),
            project_id: Some(project.id.clone()),
            version_number: "1.0".into(),
            version_type: "release".into(),
            date_published: None,
            game_versions: vec!["1.21.4".into()],
            loaders: vec!["fabric".into()],
            files: vec![ModrinthFile {
                url: "https://cdn.modrinth.com/data/A1b2C3d4/versions/V1a2B3c4/example.jar".into(),
                filename: "example.jar".into(),
                primary: true,
                hashes: ModrinthHashes { sha1: Some("a".repeat(40)), sha512: None },
            }],
            dependencies: vec![],
        };
        let root = temp_project("modrinth-meta");
        create(&root, "Example", "1.21.4", Some(("fabric", "0.16.9")), None).unwrap();
        let (path, contents) = modrinth_metafile(&root, &project, &version).unwrap();
        assert!(path.ends_with("mods/example.pw.toml"));
        assert!(contents.contains("mod-id = \"A1b2C3d4\""));
        assert!(contents.contains("version = \"V1a2B3c4\""));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn supported_hash_formats_match_known_vectors() {
        assert_eq!(hash("sha256",b"abc").unwrap(),"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hash("sha1",b"abc").unwrap(),"a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hash("md5",b"abc").unwrap(),"900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash("sha512",b"abc").unwrap(),"ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
        assert!(hash("murmur2",b"abc").unwrap().parse::<u32>().is_ok());
        assert!(hash("unknown",b"abc").is_err());
    }

    #[test]
    fn packwiz_archive_export_contains_metadata_and_indexed_files() {
        let root = temp_project("archive-export");
        create(&root, "Archive Pack", "1.21.4", None, None).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config/example.txt"), "config-data").unwrap();
        let destination = root.with_extension("packwiz.zip");
        let (path, count) = export_packwiz_archive(&root, &destination).unwrap();
        assert_eq!(path, destination);
        assert_eq!(count, 1);
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&destination).unwrap()).unwrap();
        assert!(archive.by_name("pack.toml").is_ok());
        assert!(archive.by_name("index.toml").is_ok());
        let mut file = archive.by_name("config/example.txt").unwrap();
        let mut contents = String::new();
        use std::io::Read;
        file.read_to_string(&mut contents).unwrap();
        assert_eq!(contents, "config-data");
        std::fs::remove_file(destination).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_open_refresh_validate_round_trip() {
        let root=temp_project("roundtrip");
        create(&root,"Example Pack","1.21.4",Some(("fabric","0.16.9")),Some("Ferrum")).unwrap();
        let pack=open(&root).unwrap();
        assert_eq!(pack.name,"Example Pack");
        assert_eq!(pack.versions.fabric.as_deref(),Some("0.16.9"));
        std::fs::write(root.join("config.txt"),"hello").unwrap();
        assert_eq!(refresh(&root).unwrap(),1);
        assert_eq!(refresh(&root).unwrap(),1);
        assert_eq!(validate(&root).unwrap(),1);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn metadata_edit_preserves_index_and_updates_pack_configuration() {
        let root=temp_project("metadata-edit");
        create(&root,"Before","1.21.4",Some(("fabric","0.16.9")),Some("Old Author")).unwrap();
        let before=std::fs::read(root.join("index.toml")).unwrap();
        update_metadata(&root,"After","1.21.5",Some(("neoforge","21.5.1")),Some("New Author"),Some("A test pack"),Some("2.0.0")).unwrap();
        let pack=open(&root).unwrap();
        assert_eq!(pack.name,"After");
        assert_eq!(pack.versions.minecraft,"1.21.5");
        assert_eq!(pack.versions.fabric,None);
        assert_eq!(pack.versions.neoforge.as_deref(),Some("21.5.1"));
        assert_eq!(pack.author.as_deref(),Some("New Author"));
        assert_eq!(pack.description.as_deref(),Some("A test pack"));
        assert_eq!(pack.version.as_deref(),Some("2.0.0"));
        assert_eq!(std::fs::read(root.join("index.toml")).unwrap(),before);
        assert!(update_metadata(&root,"Invalid","1.21.5",Some(("unknown","1")),None,None,None).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refresh_uses_the_existing_index_hash_format_for_new_files() {
        let root=temp_project("sha1-index");
        create(&root,"SHA1 Pack","1.21.4",None,None).unwrap();
        let mut pack=open(&root).unwrap();
        pack.index.hash_format="sha1".into();
        let index=Index{hash_format:"sha1".into(),files:vec![]};
        let index_text=toml::to_string_pretty(&index).unwrap();
        pack.index.hash=hash("sha1",index_text.as_bytes()).unwrap();
        std::fs::write(root.join("index.toml"),index_text).unwrap();
        std::fs::write(root.join("pack.toml"),toml::to_string_pretty(&pack).unwrap()).unwrap();
        std::fs::write(root.join("config.txt"),"hello").unwrap();
        refresh(&root).unwrap();
        assert_eq!(validate(&root).unwrap(),1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inventory_extracts_modrinth_and_curseforge_metafile_metadata() {
        let root=temp_project("source-inventory");
        create(&root,"Source Inventory","1.21.4",Some(("fabric","0.16.9")),None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/modrinth.pw.toml"),
            "name = \"Example Modrinth Mod\"\nfilename = \"example.jar\"\n[download]\nurl = \"https://cdn.modrinth.com/example.jar\"\n[update.modrinth]\nmod-id = \"project123\"\nversion = \"version456\"\n").unwrap();
        std::fs::write(root.join("mods/curseforge.pw.toml"),
            "name = \"Example CurseForge Mod\"\nfilename = \"cf.jar\"\n[update.curseforge]\nproject-id = 1234\nfile-id = 5678\n").unwrap();
        refresh(&root).unwrap();
        let mods=list_mods(&root).unwrap();
        let mr=mods.iter().find(|m|m.file.ends_with("modrinth.pw.toml")).unwrap();
        assert_eq!(mr.source,"Modrinth");
        assert_eq!(mr.project_id.as_deref(),Some("project123"));
        assert_eq!(mr.version_id.as_deref(),Some("version456"));
        assert_eq!(mr.download_url.as_deref(),Some("https://cdn.modrinth.com/example.jar"));
        let cf=mods.iter().find(|m|m.file.ends_with("curseforge.pw.toml")).unwrap();
        assert_eq!(cf.source,"CurseForge");
        assert_eq!(cf.project_id.as_deref(),Some("1234"));
        assert_eq!(cf.version_id.as_deref(),Some("5678"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_symlink_project_root() {
        let root=temp_project("symlink-target");
        let link=temp_project("symlink");
        std::fs::create_dir_all(&root).unwrap();
        #[cfg(unix)] {
            std::os::unix::fs::symlink(&root,&link).unwrap();
            assert!(open(&link).is_err());
            assert!(create(&link,"Nope","1.21.4",None,None).is_err());
            std::fs::remove_file(&link).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn server_inventory_only_includes_explicit_server_compatible_mods() {
        let root = temp_project("server-inventory");
        create(&root, "Server Inventory", "1.21.4", Some(("neoforge", "21.4.0")), None).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/server.pw.toml"),
            "name = \"Server Mod\"\nside = \"server\"\n").unwrap();
        std::fs::write(root.join("mods/both.pw.toml"),
            "name = \"Both Mod\"\nside = \"both\"\n").unwrap();
        std::fs::write(root.join("mods/client.pw.toml"),
            "name = \"Client Mod\"\nside = \"client\"\n").unwrap();
        std::fs::write(root.join("mods/unknown.pw.toml"),
            "name = \"Unknown Mod\"\n").unwrap();
        std::fs::write(root.join("mods/local.jar"), b"local").unwrap();
        refresh(&root).unwrap();
        let inventory = server_mod_inventory(&root).unwrap();
        assert_eq!(inventory.len(), 5);
        assert_eq!(inventory.iter().filter(|entry| entry.included).count(), 2);
        assert!(inventory.iter().any(|entry| entry.name == "Server Mod" && entry.included));
        assert!(inventory.iter().any(|entry| entry.name == "Both Mod" && entry.included));
        assert!(inventory.iter().any(|entry| entry.name == "Client Mod" && !entry.included));
        assert!(inventory.iter().any(|entry| entry.name == "Unknown Mod" && entry.side == "unknown"));
        assert!(inventory.iter().any(|entry| entry.file == "mods/local.jar" && entry.side == "unknown"));
        std::fs::remove_dir_all(root).unwrap();
    }


}
