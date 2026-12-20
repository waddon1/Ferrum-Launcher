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
 pub source:String, pub detail:String, pub project_id:Option<String>, pub version_id:Option<String>, pub download_url:Option<String>
}
pub fn list_mods(root:&Path)->Result<Vec<ModEntry>> {
 let p=open(root)?;let i=index(root,&p)?;let mut out=Vec::with_capacity(i.files.len());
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
  out.push(ModEntry{file:f.file,hash:f.hash,metafile:is_metafile,alias:f.alias,bytes,exists,source,detail,project_id,version_id,download_url});
 }
 Ok(out)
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
pub fn refresh(root:&Path)->Result<usize>{
 let mut p=open(root)?;let old=index(root,&p).ok();let mut files=Vec::new();
 fn walk(root:&Path,dir:&Path,out:&mut Vec<IndexEntry>)->Result<()>{for e in std::fs::read_dir(dir)?{let e=e?;let path=e.path();let t=e.file_type()?;if t.is_symlink(){bail!("Packwiz project contains a symbolic link")}if t.is_dir(){if matches!(e.file_name().to_str(),Some(".git"|"target"|".github")){continue}walk(root,&path,out)?}else if t.is_file(){let rel=path.strip_prefix(root)?.components().map(|c|c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");if !matches!(rel.as_str(),"pack.toml"|"index.toml"|".packwizignore")&&!rel.ends_with(".part"){out.push(IndexEntry{file:rel,hash:String::new(),metafile:None,preserve:None,alias:None,hash_format:None});if out.len()>50_000{bail!("too many project files")}}}}Ok(())}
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
pub async fn search_modrinth_mods(root: &Path, query: &str, limit: u32) -> Result<Vec<ModrinthSearchResult>> {
    let pack = open(root)?;
    let loader = [
        ("fabric", pack.versions.fabric.as_deref()),
        ("quilt", pack.versions.quilt.as_deref()),
        ("forge", pack.versions.forge.as_deref()),
        ("neoforge", pack.versions.neoforge.as_deref()),
        ("liteloader", pack.versions.liteloader.as_deref()),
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
    let response: ModrinthSearchEnvelope = client.get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", query),
            ("facets", &facets.to_string()),
            ("limit", &limit.to_string()),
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

#[cfg(test)]
mod tests {
    use super::*;
    fn temp_project(label:&str)->PathBuf {
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("ferrum-packwiz-{label}-{}-{nonce}",std::process::id()))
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
}
