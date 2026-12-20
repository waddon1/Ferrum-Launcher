//! Standalone Packwiz project operations for the first-party Minecraft module.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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

fn hash(bytes:&[u8])->String { Sha256::digest(bytes).iter().map(|b|format!("{b:02x}")).collect() }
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
 if p.index.hash_format!="sha256"{bail!("module currently supports SHA-256 Packwiz indexes only")}
 join(root,&p.index.file)?;Ok(p)
}
fn index(root:&Path,p:&Pack)->Result<Index>{
 let bytes=read(&join(root,&p.index.file)?,16*1024*1024)?;
 if !hash(&bytes).eq_ignore_ascii_case(&p.index.hash){bail!("Packwiz index hash mismatch")}
 let i:Index=toml::from_str(std::str::from_utf8(&bytes)?)?;
 if i.files.len()>50_000{bail!("Packwiz index has too many entries")}Ok(i)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModEntry {
 pub file:String, pub hash:String, pub metafile:bool, pub alias:Option<String>, pub bytes:u64, pub exists:bool
}
pub fn list_mods(root:&Path)->Result<Vec<ModEntry>> {
 let p=open(root)?;let i=index(root,&p)?;let mut out=Vec::with_capacity(i.files.len());
 for f in i.files {
  let path=join(root,&f.file)?;
  let meta=std::fs::symlink_metadata(&path);
  let (bytes,exists)=match meta {
   Ok(m) if m.file_type().is_symlink()=>bail!("Packwiz mod entry '{}' is a symbolic link",f.file),
   Ok(m) if m.is_file()=>(m.len(),true),
   Ok(_)=>bail!("Packwiz mod entry '{}' is not a regular file",f.file),
   Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(0,false),
   Err(e)=>return Err(e.into())
  };
  out.push(ModEntry{file:f.file,hash:f.hash,metafile:f.metafile.unwrap_or(false),alias:f.alias,bytes,exists});
 }
 Ok(out)
}
pub fn validate(root:&Path)->Result<usize>{
 let p=open(root)?;let i=index(root,&p)?;
 for f in &i.files{let b=read(&join(root,&f.file)?,2*1024*1024*1024)?;if f.hash_format.as_deref().unwrap_or(&i.hash_format)!="sha256"||!hash(&b).eq_ignore_ascii_case(&f.hash){bail!("hash mismatch for '{}'",f.file)}}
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
 let p=Pack{name:name.trim().into(),pack_format:"packwiz:1.1.0".into(),index:IndexRef{file:"index.toml".into(),hash_format:"sha256".into(),hash:hash(it.as_bytes())},versions:v,author:author.map(str::trim).filter(|s|!s.is_empty()).map(str::to_string),description:None,version:Some("1.0.0".into())};
 std::fs::write(root.join("index.toml.tmp"),it)?;std::fs::write(root.join("pack.toml.tmp"),toml::to_string_pretty(&p)?)?;
 std::fs::rename(root.join("index.toml.tmp"),root.join("index.toml"))?;std::fs::rename(root.join("pack.toml.tmp"),root.join("pack.toml"))?;Ok(())
}
pub fn refresh(root:&Path)->Result<usize>{
 let mut p=open(root)?;let old=index(root,&p).ok();let mut files=Vec::new();
 fn walk(root:&Path,dir:&Path,out:&mut Vec<IndexEntry>)->Result<()>{for e in std::fs::read_dir(dir)?{let e=e?;let path=e.path();let t=e.file_type()?;if t.is_symlink(){bail!("Packwiz project contains a symbolic link")}if t.is_dir(){if matches!(e.file_name().to_str(),Some(".git"|"target"|".github")){continue}walk(root,&path,out)?}else if t.is_file(){let rel=path.strip_prefix(root)?.components().map(|c|c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");if !matches!(rel.as_str(),"pack.toml"|"index.toml"|".packwizignore")&&!rel.ends_with(".part"){out.push(IndexEntry{file:rel,hash:String::new(),metafile:None,preserve:None,alias:None,hash_format:None});if out.len()>50_000{bail!("too many project files")}}}}Ok(())}
 walk(root,root,&mut files)?;
 for f in &mut files{if let Some(prev)=old.as_ref().and_then(|i|i.files.iter().find(|x|x.file==f.file)){f.preserve=prev.preserve;f.alias=prev.alias.clone();f.hash_format=prev.hash_format.clone()}f.hash=hash(&read(&join(root,&f.file)?,2*1024*1024*1024)?);}
 files.sort_by(|a,b|a.file.cmp(&b.file));let i=Index{hash_format:"sha256".into(),files};let it=toml::to_string_pretty(&i)?;p.index.hash=hash(it.as_bytes());let pt=toml::to_string_pretty(&p)?;
 std::fs::write(root.join("index.toml.tmp"),it)?;std::fs::write(root.join("pack.toml.tmp"),pt)?;std::fs::rename(root.join("index.toml.tmp"),root.join("index.toml"))?;std::fs::rename(root.join("pack.toml.tmp"),root.join("pack.toml"))?;Ok(i.files.len())
}


#[cfg(test)]
mod tests {
    use super::*;
    fn temp_project(label:&str)->PathBuf {
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("ferrum-packwiz-{label}-{}-{nonce}",std::process::id()))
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
        assert_eq!(validate(&root).unwrap(),1);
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
