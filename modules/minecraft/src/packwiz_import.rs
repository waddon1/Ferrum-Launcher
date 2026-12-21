//! Explicit compatibility importer for converting MRPack archives into legacy Packwiz projects.
//! Native FME import lives in fme_archive.rs and does not depend on this module.

use crate::mrpack::{self, MrpackSummary};
use std::{fs, path::Path};
use zip::ZipArchive;

/// Import an mrpack as an editable Packwiz project without downloading its mods.
/// Remote files become Packwiz metafiles carrying their original HTTPS URL and checksum.
pub fn import_as_packwiz(archive_path: &Path, project_path: &Path) -> Result<MrpackSummary, String> {
    let manifest = mrpack::load_manifest(archive_path)?;
    if !project_path.is_absolute() {
        return Err("Packwiz project destination must be an absolute path".into());
    }
    let replace_empty_destination = match std::fs::symlink_metadata(project_path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() =>
            return Err("Packwiz project destination must be a real directory".into()),
        Ok(_) => {
            let mut entries = std::fs::read_dir(project_path).map_err(|e| e.to_string())?;
            if entries.next().is_some() {
                return Err("Packwiz project destination must be empty".into());
            }
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(format!("could not inspect project destination: {error}")),
    };
    let parent = project_path.parent().ok_or_else(|| "project destination has no parent directory".to_owned())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("could not create project parent directory: {e}"))?;
    let parent_meta = std::fs::symlink_metadata(parent).map_err(|e| e.to_string())?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err("project parent must be a real directory".into());
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?.as_nanos();
    let staging = parent.join(format!(".ferrum-mrpack-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&staging).map_err(|e| format!("could not create import staging directory: {e}"))?;
    let result = (|| -> Result<(), String> {
        let (loader, loader_version) = mrpack::loader_info(&manifest.dependencies)?;
        crate::packwiz::create(
            &staging,
            &manifest.name,
            &manifest.dependencies.minecraft,
            loader_version.as_deref().map(|version| (loader.as_str(), version)),
            None,
        ).map_err(|e| format!("could not create Packwiz project: {e:#}"))?;
        crate::packwiz::update_metadata(
            &staging,
            &manifest.name,
            &manifest.dependencies.minecraft,
            loader_version.as_deref().map(|version| (loader.as_str(), version)),
            None,
            manifest.summary.as_deref(),
            (manifest.version_id.len() <= 64).then_some(manifest.version_id.as_str()),
        ).map_err(|e| format!("could not apply imported pack metadata: {e:#}"))?;

        let file = fs::File::open(archive_path).map_err(|e| format!("could not reopen mrpack: {e}"))?;
        let mut archive = ZipArchive::new(file).map_err(|_| "mrpack is not a valid ZIP archive".to_owned())?;
        let mut created = std::collections::HashSet::new();
        for item in &manifest.files {
            mrpack::validate_archive_path(&item.path)?;
            let original_name = Path::new(&item.path).file_name().and_then(|v| v.to_str())
                .ok_or_else(|| format!("invalid file name in mrpack: {}", item.path))?;
            let parent_rel = Path::new(&item.path).parent().filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            let stem = Path::new(original_name).file_stem().and_then(|v| v.to_str()).unwrap_or("mod");
            if stem.is_empty() || stem.contains('/') || stem.contains('\\') {
                return Err(format!("invalid metafile name for {}", item.path));
            }
            let mut suffix = 0u32;
            let metafile_rel = loop {
                let candidate_name = if suffix == 0 { format!("{stem}.pw.toml") } else { format!("{stem}-ferrum-{suffix}.pw.toml") };
                let candidate = if parent_rel.is_empty() { candidate_name } else { format!("{parent_rel}/{candidate_name}") };
                if !created.contains(&candidate) && !staging.join(&candidate).exists() {
                    break candidate;
                }
                suffix = suffix.checked_add(1).ok_or_else(|| "too many duplicate mrpack filenames".to_owned())?;
            };
            created.insert(metafile_rel.clone());
            let filename = original_name.to_string();
            let url = item.downloads.first().ok_or_else(|| format!("no download URL for {}", item.path))?;
            let (hash_format, hash) = if let Some(value) = item.hashes.sha1.as_deref() {
                ("sha1", value)
            } else if let Some(value) = item.hashes.sha512.as_deref() {
                ("sha512", value)
            } else {
                return Err(format!("no supported checksum for {}", item.path));
            };
            let side = match item.env.as_ref() {
                Some(env) if env.client.as_deref() == Some("unsupported") => "server",
                Some(env) if env.server.as_deref() == Some("unsupported") => "client",
                _ => "both",
            };
            let mut metafile = toml::map::Map::new();
            metafile.insert("name".into(), toml::Value::String(stem.to_string()));
            metafile.insert("filename".into(), toml::Value::String(filename));
            metafile.insert("side".into(), toml::Value::String(side.into()));
            let mut download = toml::map::Map::new();
            download.insert("url".into(), toml::Value::String(url.clone()));
            download.insert("hash-format".into(), toml::Value::String(hash_format.into()));
            download.insert("hash".into(), toml::Value::String(hash.into()));
            metafile.insert("download".into(), toml::Value::Table(download));
            let serialized = toml::to_string_pretty(&toml::Value::Table(metafile))
                .map_err(|e| format!("could not serialize Packwiz metafile: {e}"))?;
            let target = staging.join(&metafile_rel);
            let target_parent = target.parent().ok_or_else(|| "metafile has no parent directory".to_owned())?;
            std::fs::create_dir_all(target_parent).map_err(|e| e.to_string())?;
            use std::io::Write;
            let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)
                .map_err(|e| format!("could not create Packwiz metafile: {e}"))?;
            output.write_all(serialized.as_bytes()).and_then(|_| output.sync_all())
                .map_err(|e| format!("could not write Packwiz metafile: {e}"))?;
        }

        // Modrinth overrides become the Packwiz project root; client-overrides remain
        // in their dedicated directory so Packwiz-aware clients can apply them correctly.
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| format!("invalid ZIP entry name: {e}"))?.into_owned();
            let prefix = if name.starts_with("overrides/") { "overrides/" }
                else if name.starts_with("client-overrides/") { "client-overrides/" }
                else { continue };
            if entry.is_dir() { continue; }
            let relative = &name[prefix.len()..];
            mrpack::validate_archive_path(relative)?;
            if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
                return Err("mrpack override symlinks are not permitted".into());
            }
            let target = staging.join(if prefix == "overrides/" { relative.to_string() } else { format!("client-overrides/{relative}") });
            let target_parent = target.parent().ok_or_else(|| "override has no parent directory".to_owned())?;
            std::fs::create_dir_all(target_parent).map_err(|e| e.to_string())?;
            let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)
                .map_err(|e| format!("could not create override file: {e}"))?;
            std::io::copy(&mut entry, &mut output).map_err(|e| format!("could not extract override: {e}"))?;
            output.sync_all().map_err(|e| e.to_string())?;
        }
        crate::packwiz::refresh(&staging).map_err(|e| format!("could not build Packwiz index: {e:#}"))?;
        crate::packwiz::validate(&staging).map_err(|e| format!("imported Packwiz project failed validation: {e:#}"))?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }
    if replace_empty_destination {
        std::fs::remove_dir(project_path)
            .map_err(|e| { let _ = std::fs::remove_dir_all(&staging); format!("could not replace empty project destination: {e}") })?;
    }
    std::fs::rename(&staging, project_path)
        .map_err(|e| { let _ = std::fs::remove_dir_all(&staging); format!("could not publish imported Packwiz project: {e}") })?;
    mrpack::inspect_file(archive_path)
}



#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn fixture(manifest: &str) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("modrinth.index.json", SimpleFileOptions::default()).unwrap();
        writer.write_all(manifest.as_bytes()).unwrap();
        writer.start_file("overrides/config/example.txt", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"config").unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn imports_mrpack_as_legacy_packwiz_project() {
        let archive_bytes = fixture(r#"{
          "formatVersion":1,"game":"minecraft","versionId":"pack-1","name":"Example Pack",
          "summary":"Imported test pack",
          "files":[{"path":"mods/example.jar","hashes":{"sha1":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","sha512":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},"downloads":["https://cdn.example.org/example.jar"],"fileSize":123}],
          "dependencies":{"minecraft":"1.21.4","fabric-loader":"0.16.9"}
        }"#);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("ferrum-mrpack-import-{nonce}"));
        std::fs::create_dir_all(&root).unwrap();
        let archive = root.join("source.mrpack");
        let destination = root.join("packwiz-project");
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(&archive, archive_bytes).unwrap();

        let summary = import_as_packwiz(&archive, &destination).unwrap();
        assert_eq!(summary.loader, "fabric");
        assert_eq!(summary.loader_version.as_deref(), Some("0.16.9"));
        let metafile = std::fs::read_to_string(destination.join("mods/example.pw.toml")).unwrap();
        assert!(metafile.contains("https://cdn.example.org/example.jar"));
        assert!(metafile.contains("hash-format = \"sha1\""));
        assert!(metafile.contains("side = \"both\""));
        assert_eq!(std::fs::read(destination.join("config/example.txt")).unwrap(), b"config");
        assert_eq!(crate::packwiz::validate(&destination).unwrap(), 2);
        let _ = std::fs::remove_dir_all(root);
    }
}
