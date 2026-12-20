//! First-party Minecraft module: read-only discovery of existing Ferrum instances.
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::{env,fs,io::{self,BufRead,Write},path::{Path,PathBuf}};

const ID:&str="io.github.waddon1.minecraft";
const VERSION:&str="0.1.0";
const PROTOCOL:ProtocolVersion=ProtocolVersion{major:1,minor:0};
const MAX_LINE:usize=1024*1024;

#[derive(Deserialize)] struct InitializeRequest{module_id:String,module_version:String,supported_protocols:Vec<ProtocolRange>}
#[derive(Clone,Copy,Deserialize)] struct ProtocolRange{major:u16,min_minor:u16,max_minor:u16}
#[derive(Serialize)] struct InitializeResponse{module_id:String,module_version:String,protocol:ProtocolVersion,capabilities:Vec<String>}
#[derive(Clone,Copy,Serialize,Deserialize)] struct ProtocolVersion{major:u16,minor:u16}
#[derive(Deserialize)] struct Request{protocol:ProtocolVersion,id:u64,method:String,#[serde(default)]params:Value}
#[derive(Serialize)] struct Response{protocol:ProtocolVersion,id:u64,outcome:Outcome}
#[derive(Serialize)] #[serde(tag="status",content="data",rename_all="snake_case")] enum Outcome{Success(Value),Error(ProtocolError)}
#[derive(Serialize)] struct ProtocolError{code:String,message:String}
#[derive(Deserialize)] struct InstanceMetadata{name:String,#[serde(default)]pack_name:String,#[serde(default)]pack_version:String,#[serde(default)]mc_version:String,#[serde(default)]loader:String,#[serde(default)]loader_version:Option<String>}

fn default_root()->Result<PathBuf,String>{
 if let Some(p)=env::var_os("WADDON1_LAUNCHER_DIR").filter(|v|!v.is_empty()).or_else(||env::var_os("RUSTLAUNCH_DIR").filter(|v|!v.is_empty())){return Ok(p.into());}
 #[cfg(target_os="windows")] {let base=env::var_os("LOCALAPPDATA").or_else(||env::var_os("APPDATA")).map(PathBuf::from).unwrap_or_else(||PathBuf::from("."));Ok(base.join("Waddon1Launcher"))}
 #[cfg(not(target_os="windows"))] {let base=env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p|p.is_absolute()).or_else(||env::var_os("HOME").map(|h|PathBuf::from(h).join(".local/share"))).unwrap_or_else(||PathBuf::from("."));let current=base.join("waddon1-launcher");let legacy=base.join("rustlaunch");if !current.exists()&&legacy.exists(){let _=fs::rename(legacy,&current);}Ok(current)}
}
fn root()->Result<PathBuf,String>{let mut a=env::args_os().skip(1);match(a.next(),a.next(),a.next()){(None,None,None)=>default_root(),(Some(flag),Some(path),None)if flag=="--data-root"=>Ok(path.into()),_=>Err("usage: ferrum-minecraft-module [--data-root PATH]".into())}}
fn safe_name(s:&str)->bool{!s.is_empty()&&s.len()<=100&&s==s.trim()&&s==s.trim_end_matches(['.',' '])&&s!="."&&s!=".."&&!s.chars().any(|c|c.is_control()||matches!(c,'/'|'\\'))}
fn list_instances(root:&Path)->Result<Value,String>{
 let dir=root.join("instances");let entries=match fs::read_dir(dir){Ok(v)=>v,Err(e)if e.kind()==io::ErrorKind::NotFound=>return Ok(json!({"instances":[]})),Err(e)=>return Err(format!("could not read instances directory: {e}"))};
 let mut rows=Vec::new();
 for entry in entries{let e=entry.map_err(|e|e.to_string())?;let ty=e.file_type().map_err(|e|e.to_string())?;if !ty.is_dir()||ty.is_symlink(){continue;}
 let p=e.path().join("instance.json");let ty=match fs::symlink_metadata(&p){Ok(m)=>m.file_type(),Err(e)if e.kind()==io::ErrorKind::NotFound=>continue,Err(e)=>return Err(e.to_string())};if !ty.is_file()||ty.is_symlink(){continue;}
 let data=match fs::read(&p){Ok(v)=>v,Err(_)=>continue};let m:InstanceMetadata=match serde_json::from_slice(&data){Ok(v)=>v,Err(_)=>continue};let folder=e.file_name().to_string_lossy().into_owned();if !safe_name(&m.name)||m.name!=folder{continue;}
 rows.push(json!({"id":m.name,"name":m.name,"minecraft_version":m.mc_version,"loader":m.loader,"loader_version":m.loader_version,"pack_name":m.pack_name,"pack_version":m.pack_version}));
 }
 rows.sort_by(|a,b|a["name"].as_str().cmp(&b["name"].as_str()));Ok(json!({"instances":rows}))
}
fn read_line(r:&mut impl BufRead)->io::Result<Option<String>>{let mut b=Vec::new();loop{let s=r.fill_buf()?;if s.is_empty(){if b.is_empty(){return Ok(None)}break}let n=s.iter().position(|x|*x==b'\n').map_or(s.len(),|i|i+1);if b.len().saturating_add(n)>MAX_LINE{return Err(io::Error::new(io::ErrorKind::InvalidData,"protocol line exceeds 1 MiB"))}let end=s[n-1]==b'\n';b.extend_from_slice(&s[..n]);r.consume(n);if end{break}}if b.last()==Some(&b'\n'){b.pop();}if b.last()==Some(&b'\r'){b.pop();}String::from_utf8(b).map(Some).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e))}
fn write<T:Serialize>(w:&mut impl Write,v:&T)->io::Result<()>{serde_json::to_writer(&mut *w,v)?;w.write_all(b"\n")?;w.flush()}
fn run()->Result<(),Box<dyn std::error::Error>>{
 let root=root().map_err(io::Error::other)?;let stdin=io::stdin();let mut input=stdin.lock();let first=read_line(&mut input)?.ok_or("host closed stdin before handshake")?;let init:InitializeRequest=serde_json::from_str(&first)?;
 if init.module_id!=ID||init.module_version!=VERSION{return Err("host requested a different module identity or version".into())}
 if !init.supported_protocols.iter().any(|r|r.major==1&&r.min_minor<=0&&r.max_minor>=0){return Err("host does not support protocol 1.0".into())}
 let stdout=io::stdout();let mut output=stdout.lock();write(&mut output,&InitializeResponse{module_id:ID.into(),module_version:VERSION.into(),protocol:PROTOCOL,capabilities:vec!["module.describe".into(),"minecraft.instances.list".into()]})?;
 while let Some(line)=read_line(&mut input)?{if line.trim().is_empty(){continue}let req:Request=serde_json::from_str(&line)?;if req.protocol.major!=PROTOCOL.major||req.protocol.minor!=PROTOCOL.minor{return Err("request protocol changed after handshake".into())}
 let outcome=match req.method.as_str(){"module.describe"=>Outcome::Success(json!({"id":ID,"name":"Ferrum Minecraft","version":VERSION,"game_ids":["minecraft"],"capabilities":["minecraft.instances.list"]})),"minecraft.instances.list" if req.params.is_object()||req.params.is_null()=>match list_instances(&root){Ok(v)=>Outcome::Success(v),Err(message)=>Outcome::Error(ProtocolError{code:"instance_discovery_failed".into(),message})},"minecraft.instances.list"=>Outcome::Error(ProtocolError{code:"invalid_argument".into(),message:"instance-list parameters must be an object".into()}),_=>Outcome::Error(ProtocolError{code:"unsupported_method".into(),message:"The Minecraft module does not implement this method yet".into()})};
 write(&mut output,&Response{protocol:PROTOCOL,id:req.id,outcome})?;
 }Ok(())
}
fn main(){if let Err(e)=run(){eprintln!("Ferrum Minecraft module: {e}");std::process::exit(1)}}
