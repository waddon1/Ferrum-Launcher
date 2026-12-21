#[path = "../src/module_system/protocol.rs"] mod protocol_impl;
#[path = "../src/module_system/manifest.rs"] mod manifest_impl;
#[path = "../src/module_system/permissions.rs"] mod permissions_impl;
#[path = "../src/module_system/minecraft.rs"] mod minecraft_impl;
#[path = "../src/module_system/host.rs"] mod host_impl;
#[path = "../src/module_system/registry.rs"] mod registry_impl;
#[path = "../src/secrets.rs"] mod secrets_impl;
mod secrets { pub(crate) use crate::secrets_impl::get_curseforge_api_key; }
#[path = "../src/module_system/minecraft_client.rs"] mod minecraft_client_impl;
#[path = "../src/module_system/module_client.rs"] mod module_client_impl;
#[path = "../src/module_system/lifecycle.rs"] mod lifecycle_impl;
#[path = "../src/module_system/ui_registry.rs"] mod ui_registry_impl;
mod module_system { pub(crate) use crate::lifecycle_impl as lifecycle; pub(crate) use crate::ui_registry_impl as ui_registry; pub(crate) use crate::host_impl as host; pub(crate) use crate::manifest_impl as manifest; pub(crate) use crate::minecraft_impl as minecraft; pub(crate) use crate::minecraft_client_impl as minecraft_client; pub(crate) use crate::module_client_impl as module_client; pub(crate) use crate::permissions_impl as permissions; pub(crate) use crate::protocol_impl as protocol; pub(crate) use crate::registry_impl as registry; }
use module_system::{host::ModuleProcess,manifest::{Architecture,CoreCompatibility,ModuleManifest,ModulePermission,OperatingSystem,PermissionGrant,PlatformTarget,RpcPermissionGrant},permissions::{ModuleVersionGrant,PermissionStore},minecraft::ListInstancesResponse,protocol::{ProtocolRange,ResponseOutcome}};
use serde_json::Value;
use std::{fs,path::{Path,PathBuf},time::{SystemTime,UNIX_EPOCH}};
fn module_executable()->PathBuf{
 let path=std::env::var_os("CARGO_BIN_EXE_ferrum-minecraft-module").map(PathBuf::from).unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/ferrum-minecraft-module"));
 assert!(path.is_file(),"Minecraft module test executable was not found at {}",path.display());
 path
}
fn manifest()->ModuleManifest{
 #[cfg(target_os="windows")]let os=OperatingSystem::Windows;#[cfg(not(target_os="windows"))]let os=OperatingSystem::Linux;
 #[cfg(target_arch="aarch64")]let architecture=Architecture::Aarch64;#[cfg(not(target_arch="aarch64"))]let architecture=Architecture::X86_64;
 ModuleManifest{schema_version:1,id:"io.github.waddon1.minecraft".into(),name:"Ferrum Minecraft".into(),version:"0.1.8".into(),description:"First-party Minecraft module".into(),protocol:ProtocolRange{major:1,min_minor:0,max_minor:0},core_compatibility:CoreCompatibility{minimum_version:"1.0.0".into(),maximum_version:None},targets:vec![PlatformTarget{os,architecture}],entrypoint:if cfg!(windows){"ferrum-minecraft-module.exe"}else{"ferrum-minecraft-module"}.into(),permissions:vec![PermissionGrant{permission:ModulePermission::ReadModuleData,reason:"Read instance metadata".into()},PermissionGrant{permission:ModulePermission::LaunchGameProcess,reason:"Launch Minecraft".into()},PermissionGrant{permission:ModulePermission::WriteModuleData,reason:"Remove an instance after explicit confirmation".into()}],game_ids:vec!["minecraft".into()],rpc_permissions:vec![
 RpcPermissionGrant{method:"minecraft.instances.list".into(),permissions:vec![ModulePermission::ReadModuleData]},
 // Register the probe so authorization passes and the module can return unsupported_method.
 RpcPermissionGrant{method:"minecraft.instances.launch".into(),permissions:vec![]},
 RpcPermissionGrant{method:"minecraft.instances.remove".into(),permissions:vec![ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.rename".into(),permissions:vec![ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.create".into(),permissions:vec![ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.settings.get".into(),permissions:vec![ModulePermission::ReadModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.settings.update".into(),permissions:vec![ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.duplicate".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.export".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.instances.import".into(),permissions:vec![ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.studio.project.create".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.studio.project.refresh".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.studio.project.update_metadata".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData]},
 RpcPermissionGrant{method:"minecraft.studio.direct_url.apply_update".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData]}
]}
}
#[test]fn host_lists_existing_instance_metadata_through_first_party_module(){
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();rt.block_on(async{
 let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();let root=std::env::temp_dir().join(format!("ferrum-mc-module-{}-{n}",std::process::id()));let dir=root.join("instances/Survival");fs::create_dir_all(&dir).unwrap();
 fs::write(dir.join("instance.json"),serde_json::json!({"name":"Survival","pack_name":"Vanilla Plus","pack_version":"2.4","mc_version":"1.21.4","loader":"fabric","loader_version":"0.16.9","version_id":"fabric-loader","project":"vanilla-plus","source_version":"v2.4.0","icon_url":"https://cdn.example/icon.png"}).to_string()).unwrap();
 let malformed=root.join("instances/Broken");fs::create_dir_all(&malformed).unwrap();fs::write(malformed.join("instance.json"),b"{not json").unwrap();
 let oversized=root.join("instances/Oversized");fs::create_dir_all(&oversized).unwrap();fs::write(oversized.join("instance.json"),vec![b' ';1024*1024+1]).unwrap();
 let manifest=manifest();let permissions=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{module_id:"io.github.waddon1.minecraft".into(),version:"0.1.5".into(),permissions:vec![ModulePermission::ReadModuleData,ModulePermission::LaunchGameProcess,ModulePermission::WriteModuleData]}]};
 let exe=module_executable();let mut module=ModuleProcess::start(exe,&["--data-root".into(),root.display().to_string()],&manifest,"1.0.17").await.unwrap();
 let d=module.request_authorized(&manifest,&permissions,"module.describe",Value::Null).await.unwrap();let ResponseOutcome::Success(d)=d else{panic!("describe failed")};assert_eq!(d["id"],"io.github.waddon1.minecraft");assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.remove"));assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.rename"));assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.create"));assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.settings.get"));assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.settings.update"));
 assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.export"));
 assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.import"));assert!(d["capabilities"].as_array().unwrap().iter().any(|capability| capability=="minecraft.instances.create"));
 let denied=PermissionStore{schema_version:1,grants:vec![]};assert!(module.request_authorized_typed::<ListInstancesResponse>(&manifest,&denied,"minecraft.instances.list",serde_json::json!({})).await.is_err());let v:ListInstancesResponse=module.request_authorized_typed(&manifest,&permissions,"minecraft.instances.list",serde_json::json!({})).await.unwrap();assert_eq!(v.instances.len(),1);assert_eq!(v.instances[0].id,"Survival");assert_eq!(v.instances[0].minecraft_version,"1.21.4");assert_eq!(v.instances[0].version_id,"fabric-loader");assert_eq!(v.instances[0].loader,"fabric");assert_eq!(v.instances[0].pack_name.as_deref(),Some("Vanilla Plus"));assert_eq!(v.instances[0].project.as_deref(),Some("vanilla-plus"));assert_eq!(v.instances[0].source_version.as_deref(),Some("v2.4.0"));
 let denied_create=module.request_authorized(&manifest,&denied,"minecraft.instances.create",serde_json::json!({"name":"Fresh","minecraft_version":"1.21.4","version_id":"vanilla-1.21.4","loader":"vanilla"})).await;assert!(denied_create.is_err(),"creation must require explicit write permission");
 let created=module.request_authorized(&manifest,&permissions,"minecraft.instances.create",serde_json::json!({"name":"Fresh","minecraft_version":"1.21.4","version_id":"vanilla-1.21.4","loader":"vanilla"})).await.unwrap();let created=match created{ResponseOutcome::Success(value)=>value,ResponseOutcome::Error(error)=>panic!("instance creation failed: {} ({})",error.message,error.code)};assert_eq!(created["instance"]["name"],"Fresh");assert_eq!(created["instance"]["minecraft_version"],"1.21.4");assert_eq!(created["instance"]["loader"],"vanilla");assert!(root.join("instances/Fresh/instance.json").is_file());
 let duplicate=module.request_authorized(&manifest,&permissions,"minecraft.instances.create",serde_json::json!({"name":"Fresh","minecraft_version":"1.21.4","version_id":"vanilla-1.21.4","loader":"vanilla"})).await.unwrap();let ResponseOutcome::Error(duplicate)=duplicate else{panic!("duplicate instance creation succeeded")};assert_eq!(duplicate.code,"already_exists");
 let invalid_loader=module.request_authorized(&manifest,&permissions,"minecraft.instances.create",serde_json::json!({"name":"Unsafe","minecraft_version":"1.21.4","version_id":"bad","loader":"unknown"})).await.unwrap();let ResponseOutcome::Error(invalid_loader)=invalid_loader else{panic!("unsupported loader was accepted")};assert_eq!(invalid_loader.code,"invalid_argument");
 let denied_remove=module.request_authorized(&manifest,&denied,"minecraft.instances.remove",serde_json::json!({"instance_id":"Survival"})).await;assert!(denied_remove.is_err(),"removal must require explicit write permission");
 let denied_rename=module.request_authorized(&manifest,&denied,"minecraft.instances.rename",serde_json::json!({"instance_id":"Survival","new_name":"Renamed"})).await;assert!(denied_rename.is_err(),"rename must require explicit write permission");
 let renamed=module.request_authorized(&manifest,&permissions,"minecraft.instances.rename",serde_json::json!({"instance_id":"Survival","new_name":"Renamed"})).await.unwrap();let ResponseOutcome::Success(renamed)=renamed else{panic!("instance rename failed")};assert_eq!(renamed["old_name"],"Survival");assert_eq!(renamed["new_name"],"Renamed");assert!(!root.join("instances/Survival").exists());let renamed_metadata:Value=serde_json::from_slice(&fs::read(root.join("instances/Renamed/instance.json")).unwrap()).unwrap();assert_eq!(renamed_metadata["name"],"Renamed");
 let conflict=module.request_authorized(&manifest,&permissions,"minecraft.instances.rename",serde_json::json!({"instance_id":"Renamed","new_name":"Renamed"})).await.unwrap();let ResponseOutcome::Error(conflict)=conflict else{panic!("no-op rename was accepted")};assert_eq!(conflict.code,"invalid_argument");
 let removed=module.request_authorized(&manifest,&permissions,"minecraft.instances.remove",serde_json::json!({"instance_id":"Renamed"})).await.unwrap();let ResponseOutcome::Success(removed)=removed else{panic!("instance removal failed")};assert_eq!(removed["removed"],"Renamed");assert!(!root.join("instances/Renamed").exists());
 let traversal=module.request_authorized(&manifest,&permissions,"minecraft.instances.remove",serde_json::json!({"instance_id":"../outside"})).await.unwrap();let ResponseOutcome::Error(error)=traversal else{panic!("unsafe instance ID was accepted")};assert_eq!(error.code,"invalid_argument");
 let bad=module.request_authorized(&manifest,&permissions,"minecraft.instances.launch",serde_json::json!({})).await.unwrap();let ResponseOutcome::Error(e)=bad else{panic!("unsupported method succeeded")};assert_eq!(e.code,"unsupported_method");module.terminate().await.unwrap();fs::remove_dir_all(root).unwrap();
 });}

#[test]
fn minecraft_client_falls_back_without_consent_and_uses_module_after_approval() {
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
 rt.block_on(async {
  let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
  let root=std::env::temp_dir().join(format!("ferrum-mc-client-{}-{n}",std::process::id()));
  let version_dir=root.join("modules/io.github.waddon1.minecraft/0.1.5");
  let instances=root.join("instances/ClientTest");
  fs::create_dir_all(version_dir.join("bin")).unwrap();
  fs::create_dir_all(&instances).unwrap();
  fs::write(instances.join("instance.json"),serde_json::json!({"name":"ClientTest","mc_version":"1.21.4","version_id":"vanilla-1.21.4","loader":"vanilla"}).to_string()).unwrap();
  let executable=Path::new(option_env!("CARGO_BIN_EXE_ferrum-minecraft-module").unwrap_or("target/debug/ferrum-minecraft-module"));
  let target=version_dir.join(if cfg!(windows) {"ferrum-minecraft-module.exe"} else {"ferrum-minecraft-module"});
  fs::copy(executable,&target).unwrap();
  #[cfg(unix)] {
   use std::os::unix::fs::PermissionsExt;
   fs::set_permissions(&target,fs::Permissions::from_mode(0o755)).unwrap();
  }
  let manifest=manifest();
  fs::write(version_dir.join("module.json"),serde_json::to_vec(&manifest).unwrap()).unwrap();

  assert!(module_system::minecraft_client::list_instances(&root).await.unwrap().is_none(),
   "module access must fall back until read permission is explicitly approved");

  let permissions=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{
   module_id:manifest.id.clone(),version:manifest.version.clone(),
   permissions:vec![ModulePermission::ReadModuleData],
  }]};
  fs::write(root.join("module-permissions.json"),serde_json::to_vec(&permissions).unwrap()).unwrap();
  let response=module_system::minecraft_client::list_instances(&root).await.unwrap().unwrap();
  assert_eq!(response.instances.len(),1);
  assert_eq!(response.instances[0].id,"ClientTest");
  fs::remove_dir_all(root).unwrap();
 });
}


#[test]
fn minecraft_client_creates_instances_only_after_write_approval() {
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
 rt.block_on(async {
  let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
  let root=std::env::temp_dir().join(format!("ferrum-mc-create-client-{}-{n}",std::process::id()));
  let version_dir=root.join("modules/io.github.waddon1.minecraft/0.1.5");
  fs::create_dir_all(version_dir.join("bin")).unwrap();
  let executable=Path::new(option_env!("CARGO_BIN_EXE_ferrum-minecraft-module").unwrap_or("target/debug/ferrum-minecraft-module"));
  let target=version_dir.join(if cfg!(windows) {"ferrum-minecraft-module.exe"} else {"ferrum-minecraft-module"});
  fs::copy(executable,&target).unwrap();
  #[cfg(unix)] {
   use std::os::unix::fs::PermissionsExt;
   fs::set_permissions(&target,fs::Permissions::from_mode(0o755)).unwrap();
  }
  let manifest=manifest();
  fs::write(version_dir.join("module.json"),serde_json::to_vec(&manifest).unwrap()).unwrap();

  let request=minecraft_impl::CreateInstanceRequest {
   name:"CreatedByCore".into(),
   minecraft_version:"1.21.4".into(),
   version_id:"vanilla-1.21.4".into(),
   loader:"vanilla".into(),
   loader_version:None,
  };
  assert!(module_system::minecraft_client::create_instance(&root,request.clone()).await.unwrap().is_none(),
   "creation must fall back until write permission is explicitly approved");
  assert!(module_system::minecraft_client::get_instance_settings(
   &root,
   minecraft_impl::GetInstanceSettingsRequest { instance_id:"CreatedByCore".into() },
  ).await.unwrap().is_none(),"settings reads must fall back until read permission is approved");

  let permissions=PermissionStore {
   schema_version:1,
   grants:vec![ModuleVersionGrant {
    module_id:manifest.id.clone(),
    version:manifest.version.clone(),
    permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData],
   }],
  };
  fs::write(root.join("module-permissions.json"),serde_json::to_vec(&permissions).unwrap()).unwrap();

  let created=module_system::minecraft_client::create_instance(&root,request.clone()).await.unwrap().unwrap();
  assert_eq!(created.instance.name,"CreatedByCore");
  assert_eq!(created.instance.minecraft_version,"1.21.4");
  assert_eq!(created.instance.loader,"vanilla");
  assert!(root.join("instances/CreatedByCore/instance.json").is_file());

  let initial_settings=module_system::minecraft_client::get_instance_settings(
   &root,
   minecraft_impl::GetInstanceSettingsRequest { instance_id:"CreatedByCore".into() },
  ).await.unwrap().unwrap();
  assert_eq!(initial_settings.settings.memory_mb,None);
  let configured=module_system::minecraft_client::update_instance_settings(
   &root,
   minecraft_impl::UpdateInstanceSettingsRequest {
    instance_id:"CreatedByCore".into(),
    settings:minecraft_impl::InstanceLaunchSettings {
     java_path:"/usr/bin/java".into(),
     memory_mb:Some(8192),
     min_memory_mb:Some(2048),
     jvm_args:"-XX:+UseG1GC".into(),
     game_args:"--demo".into(),
    },
   },
  ).await.unwrap().unwrap();
  assert_eq!(configured.settings.memory_mb,Some(8192));
  assert_eq!(configured.settings.java_path,"/usr/bin/java");
  let reread=module_system::minecraft_client::get_instance_settings(
   &root,
   minecraft_impl::GetInstanceSettingsRequest { instance_id:"CreatedByCore".into() },
  ).await.unwrap().unwrap();
  assert_eq!(reread.settings.jvm_args,"-XX:+UseG1GC");
  let invalid_settings=module_system::minecraft_client::update_instance_settings(
   &root,
   minecraft_impl::UpdateInstanceSettingsRequest {
    instance_id:"CreatedByCore".into(),
    settings:minecraft_impl::InstanceLaunchSettings {
     java_path:String::new(),
     memory_mb:Some(1024),
     min_memory_mb:Some(2048),
     jvm_args:String::new(),
     game_args:String::new(),
    },
   },
  ).await;
  assert!(invalid_settings.is_err(),"minimum heap must not exceed maximum heap");

  let duplicate=module_system::minecraft_client::create_instance(&root,request).await;
  assert!(duplicate.is_err(),"duplicate instance names must be rejected by the module");

  let renamed=module_system::minecraft_client::rename_instance(
   &root,
   minecraft_impl::RenameInstanceRequest {
    instance_id:"CreatedByCore".into(),
    new_name:"RenamedByCore".into(),
   },
  ).await.unwrap().unwrap();
  assert_eq!(renamed.old_name,"CreatedByCore");
  assert_eq!(renamed.new_name,"RenamedByCore");
  assert!(root.join("instances/RenamedByCore/instance.json").is_file());

  let removed=module_system::minecraft_client::remove_instance(
   &root,
   minecraft_impl::InstanceIdRequest {
    instance_id:"RenamedByCore".into(),
   },
  ).await.unwrap().unwrap();
  assert_eq!(removed.removed,"RenamedByCore");
  assert!(!root.join("instances/RenamedByCore").exists());
  fs::remove_dir_all(root).unwrap();
 });
}


#[test]
fn minecraft_module_duplicates_instance_tree_only_with_write_approval() {
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
 rt.block_on(async {
  let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
  let root=std::env::temp_dir().join(format!("ferrum-mc-duplicate-{}-{n}",std::process::id()));
  let source=root.join("instances/Original");
  fs::create_dir_all(source.join("mods/nested")).unwrap();
  fs::write(source.join("instance.json"),serde_json::json!({
   "name":"Original","mc_version":"1.21.4","version_id":"fabric-1.21.4","loader":"fabric",
   "launch":{"memory_mb":8192},"pack_files":[{"path":"mods/example.jar"}]
  }).to_string()).unwrap();
  fs::write(source.join("mods/nested/example.jar"),b"mod payload").unwrap();
  let manifest=manifest();
  let denied=PermissionStore{schema_version:1,grants:vec![]};
  let permissions=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{
   module_id:manifest.id.clone(),version:manifest.version.clone(),
   permissions:vec![ModulePermission::ReadModuleData,ModulePermission::LaunchGameProcess,ModulePermission::WriteModuleData],
  }]};
  let exe=Path::new(option_env!("CARGO_BIN_EXE_ferrum-minecraft-module").unwrap_or("target/debug/ferrum-minecraft-module"));
  let mut module=ModuleProcess::start(exe,&["--data-root".into(),root.display().to_string()],&manifest,"1.0.17").await.unwrap();
  let denied_result=module.request_authorized(&manifest,&denied,"minecraft.instances.duplicate",
   serde_json::json!({"instance_id":"Original","new_name":"Copy"})).await;
  assert!(denied_result.is_err(),"duplication must require explicit write approval");
  let result=module.request_authorized(&manifest,&permissions,"minecraft.instances.duplicate",
   serde_json::json!({"instance_id":"Original","new_name":"Copy"})).await.unwrap();
  let ResponseOutcome::Success(result)=result else{panic!("duplication failed: {result:?}")};
  assert_eq!(result["source_instance_id"],"Original");
  assert_eq!(result["instance_id"],"Copy");
  assert_eq!(fs::read(root.join("instances/Copy/mods/nested/example.jar")).unwrap(),b"mod payload");
  let metadata:Value=serde_json::from_slice(&fs::read(root.join("instances/Copy/instance.json")).unwrap()).unwrap();
  assert_eq!(metadata["name"],"Copy");
  assert_eq!(metadata["launch"]["memory_mb"],8192);
  assert_eq!(metadata["pack_files"][0]["path"],"mods/example.jar");
  let collision=module.request_authorized(&manifest,&permissions,"minecraft.instances.duplicate",
   serde_json::json!({"instance_id":"Original","new_name":"Copy"})).await.unwrap();
  let ResponseOutcome::Error(error)=collision else{panic!("destination collision was accepted")};
  assert_eq!(error.code,"already_exists");
  let invalid=module.request_authorized(&manifest,&permissions,"minecraft.instances.duplicate",
   serde_json::json!({"instance_id":"../Original","new_name":"Unsafe"})).await.unwrap();
  let ResponseOutcome::Error(error)=invalid else{panic!("traversal source was accepted")};
  assert_eq!(error.code,"invalid_argument");
  module.terminate().await.unwrap();
  fs::remove_dir_all(root).unwrap();
 });
}


#[test]
fn minecraft_module_exports_and_imports_safe_instance_archives() {
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
 rt.block_on(async {
  let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
  let root=std::env::temp_dir().join(format!("ferrum-mc-archive-{}-{n}",std::process::id()));
  let source=root.join("instances/ArchiveSource");
  fs::create_dir_all(source.join("mods")).unwrap();
  fs::write(source.join("instance.json"),serde_json::json!({
   "name":"ArchiveSource","mc_version":"1.21.4","version_id":"vanilla-1.21.4","loader":"vanilla",
   "launch":{"memory_mb":6144}
  }).to_string()).unwrap();
  fs::write(source.join("mods/sample.jar"),b"archive payload").unwrap();
  let manifest=manifest();
  let permissions=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{
   module_id:manifest.id.clone(),version:manifest.version.clone(),
   permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData],
  }]};
  let read_only=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{
   module_id:manifest.id.clone(),version:manifest.version.clone(),
   permissions:vec![ModulePermission::ReadModuleData],
  }]};
  let exe=Path::new(option_env!("CARGO_BIN_EXE_ferrum-minecraft-module").unwrap_or("target/debug/ferrum-minecraft-module"));
  let mut module=ModuleProcess::start(exe,&["--data-root".into(),root.display().to_string()],&manifest,"1.0.17").await.unwrap();
  let archive=root.join("instance-backup.tar.gz");
  let denied=module.request_authorized(&manifest,&read_only,"minecraft.instances.export",
   serde_json::json!({"instance_id":"ArchiveSource","archive_path":archive.to_string_lossy()})).await;
  assert!(denied.is_err(),"export must require explicit write approval as well as read approval");
  let exported=module.request_authorized(&manifest,&permissions,"minecraft.instances.export",
   serde_json::json!({"instance_id":"ArchiveSource","archive_path":archive.to_string_lossy()})).await.unwrap();
  let ResponseOutcome::Success(exported)=exported else{panic!("export failed: {exported:?}")};
  assert!(exported["archive_bytes"].as_u64().unwrap()>0);
  assert!(archive.is_file());
  let imported=module.request_authorized(&manifest,&permissions,"minecraft.instances.import",
   serde_json::json!({"archive_path":archive.to_string_lossy(),"new_name":"ArchiveRestored"})).await.unwrap();
  let ResponseOutcome::Success(imported)=imported else{panic!("import failed: {imported:?}")};
  assert_eq!(imported["instance_id"],"ArchiveRestored");
  assert_eq!(fs::read(root.join("instances/ArchiveRestored/mods/sample.jar")).unwrap(),b"archive payload");
  let metadata:Value=serde_json::from_slice(&fs::read(root.join("instances/ArchiveRestored/instance.json")).unwrap()).unwrap();
  assert_eq!(metadata["name"],"ArchiveRestored");
  assert_eq!(metadata["launch"]["memory_mb"],6144);
  let collision=module.request_authorized(&manifest,&permissions,"minecraft.instances.import",
   serde_json::json!({"archive_path":archive.to_string_lossy(),"new_name":"ArchiveRestored"})).await.unwrap();
  let ResponseOutcome::Error(error)=collision else{panic!("import collision was accepted")};
  assert_eq!(error.code,"already_exists");
  let malicious=root.join("malicious.tar.gz");
  use std::io::Write as _;
  let file=fs::File::create(&malicious).unwrap();
  let mut encoder=flate2::write::GzEncoder::new(file,flate2::Compression::default());
  let payload=b"outside";
  let mut header=tar::Header::new_gnu();
  header.set_size(payload.len() as u64);
  header.set_mode(0o600);
  header.as_mut_bytes()[..13].copy_from_slice(b"../escape.txt");
  header.set_cksum();
  encoder.write_all(header.as_bytes()).unwrap();
  encoder.write_all(payload).unwrap();
  let padding=(512-(payload.len()%512))%512;
  encoder.write_all(&vec![0u8;padding]).unwrap();
  encoder.write_all(&[0u8;1024]).unwrap();
  encoder.finish().unwrap();
  let traversal=module.request_authorized(&manifest,&permissions,"minecraft.instances.import",
   serde_json::json!({"archive_path":malicious.to_string_lossy(),"new_name":"UnsafeImport"})).await.unwrap();
  let ResponseOutcome::Error(error)=traversal else{panic!("archive traversal path was accepted")};
  assert_eq!(error.code,"invalid_argument");
  assert!(!root.join("escape.txt").exists());
  assert!(!root.join("instances/UnsafeImport").exists());
  module.terminate().await.unwrap();
  fs::remove_dir_all(root).unwrap();
 });
}

#[test]
fn host_updates_packwiz_project_metadata_through_authorized_module_rpc() {
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
 rt.block_on(async {
  let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
  let root=std::env::temp_dir().join(format!("ferrum-studio-metadata-{}-{n}",std::process::id()));
  fs::create_dir_all(&root).unwrap();
  let project=root.join("StudioProject");
  let manifest=manifest();
  let permissions=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{
   module_id:manifest.id.clone(),version:manifest.version.clone(),
   permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData],
  }]};
  let exe=Path::new(option_env!("CARGO_BIN_EXE_ferrum-minecraft-module").unwrap_or("target/debug/ferrum-minecraft-module"));
  let mut module=ModuleProcess::start(exe,&["--data-root".into(),root.display().to_string()],&manifest,"1.0.17").await.unwrap();
  let created=module.request_authorized(&manifest,&permissions,"minecraft.studio.project.create",serde_json::json!({
   "project_path":project.to_string_lossy(),"name":"Before","minecraft_version":"1.21.4",
   "loader":"fabric","loader_version":"0.16.9","author":"Old Author"
  })).await.unwrap();
  assert!(matches!(created,ResponseOutcome::Success(_)),"project creation failed: {created:?}");
  let index_before=fs::read(project.join("index.toml")).unwrap();
  let updated=module.request_authorized(&manifest,&permissions,"minecraft.studio.project.update_metadata",serde_json::json!({
   "project_path":project.to_string_lossy(),"name":"After","minecraft_version":"1.21.5",
   "loader":"neoforge","loader_version":"21.5.1","author":"New Author",
   "description":"A test pack","version":"2.0.0"
  })).await.unwrap();
  let ResponseOutcome::Success(updated)=updated else { panic!("metadata update failed: {updated:?}") };
  assert_eq!(updated["name"],"After");
  assert_eq!(updated["minecraft_version"],"1.21.5");
  assert_eq!(updated["loader"],"neoforge");
  assert_eq!(updated["loader_version"],"21.5.1");
  assert_eq!(updated["author"],"New Author");
  assert_eq!(updated["description"],"A test pack");
  assert_eq!(updated["version"],"2.0.0");
  assert_eq!(fs::read(project.join("index.toml")).unwrap(),index_before);
  module.terminate().await.unwrap();
  fs::remove_dir_all(root).unwrap();
 });
}

#[test]
fn host_applies_explicit_direct_url_update_through_authorized_module_rpc() {
 let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
 rt.block_on(async {
  let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
  let root=std::env::temp_dir().join(format!("ferrum-studio-direct-url-{}-{n}",std::process::id()));
  fs::create_dir_all(&root).unwrap();
  let project=root.join("DirectProject");
  let manifest=manifest();
  let permissions=PermissionStore{schema_version:1,grants:vec![ModuleVersionGrant{
   module_id:manifest.id.clone(),version:manifest.version.clone(),
   permissions:vec![ModulePermission::ReadModuleData,ModulePermission::WriteModuleData],
  }]};
  let denied=PermissionStore{schema_version:1,grants:vec![]};
  let exe=Path::new(option_env!("CARGO_BIN_EXE_ferrum-minecraft-module").unwrap_or("target/debug/ferrum-minecraft-module"));
  let mut module=ModuleProcess::start(exe,&["--data-root".into(),root.display().to_string()],&manifest,"1.0.17").await.unwrap();
  let description=module.request_authorized(&manifest,&permissions,"module.describe",Value::Null).await.unwrap();
  let ResponseOutcome::Success(description)=description else {panic!("module.describe failed")};
  assert!(description["capabilities"].as_array().unwrap().iter().any(|cap|cap=="minecraft.studio.direct_url.apply_update"));
  let created=module.request_authorized(&manifest,&permissions,"minecraft.studio.project.create",serde_json::json!({
   "project_path":project.to_string_lossy(),"name":"Direct Pack","minecraft_version":"1.21.4",
   "loader":"fabric","loader_version":"0.16.9"
  })).await.unwrap();
  assert!(matches!(created,ResponseOutcome::Success(_)),"project creation failed: {created:?}");
  fs::create_dir_all(project.join("mods")).unwrap();
  fs::write(project.join("mods/direct.pw.toml"),r#"
name = "Direct Mod"
filename = "direct.jar"
side = "both"
[download]
url = "https://downloads.example.com/old.jar"
hash-format = "sha256"
hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
"#).unwrap();
  let refreshed=module.request_authorized(&manifest,&permissions,"minecraft.studio.project.refresh",serde_json::json!({
   "project_path":project.to_string_lossy()
  })).await.unwrap();
  assert!(matches!(refreshed,ResponseOutcome::Success(_)),"project refresh failed: {refreshed:?}");
  let request=serde_json::json!({
   "project_path":project.to_string_lossy(),
   "metafile_path":"mods/direct.pw.toml",
   "expected_current_url":"https://downloads.example.com/old.jar",
   "replacement_url":"https://downloads.example.com/new.jar"
  });
  assert!(module.request_authorized(&manifest,&denied,"minecraft.studio.direct_url.apply_update",request.clone()).await.is_err());
  let updated=module.request_authorized(&manifest,&permissions,"minecraft.studio.direct_url.apply_update",request).await.unwrap();
  let ResponseOutcome::Success(updated)=updated else {panic!("direct URL update failed: {updated:?}")};
  assert_eq!(updated["previous_url"],"https://downloads.example.com/old.jar");
  assert_eq!(updated["replacement_url"],"https://downloads.example.com/new.jar");
  let metadata:toml::Value=toml::from_str(&fs::read_to_string(project.join("mods/direct.pw.toml")).unwrap()).unwrap();
  assert_eq!(metadata["download"]["url"].as_str(),Some("https://downloads.example.com/new.jar"));
  assert!(metadata["download"].get("hash").is_none());
  assert_eq!(metadata["name"].as_str(),Some("Direct Mod"));
  module.terminate().await.unwrap();
  fs::remove_dir_all(root).unwrap();
 });
}
