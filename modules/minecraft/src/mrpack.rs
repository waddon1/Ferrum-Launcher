//! Validation and inspection for the Modrinth .mrpack container format.
//!
//! This module deliberately validates the archive before any installation code is
//! allowed to download files or extract overrides.

use serde::Deserialize;
use std::{fs, io::{Cursor, Read}, path::Path};
use zip::ZipArchive;

const MAX_ARCHIVE_BYTES: usize = 2 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_EXPANDED_BYTES: u64 = 10 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackManifest {
    pub format_version: u32,
    pub game: String,
    pub version_id: String,
    pub name: String,
    #[serde(default)]
    pub summary: Option<String>,
    pub files: Vec<MrpackFile>,
    pub dependencies: MrpackDependencies,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackFile {
    pub path: String,
    pub hashes: MrpackHashes,
    #[serde(default)]
    pub env: Option<MrpackEnvironment>,
    pub downloads: Vec<String>,
    pub file_size: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MrpackHashes {
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MrpackEnvironment {
    #[serde(default)]
    pub client: Option<String>,
    #[serde(default)]
    pub server: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MrpackDependencies {
    pub minecraft: String,
    #[serde(default, rename = "fabric-loader")]
    pub fabric_loader: Option<String>,
    #[serde(default, rename = "quilt-loader")]
    pub quilt_loader: Option<String>,
    #[serde(default)]
    pub forge: Option<String>,
    #[serde(default)]
    pub neoforge: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct MrpackSummary {
    pub name: String,
    pub version_id: String,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub distributable_files: usize,
    pub override_files: usize,
    pub expanded_bytes: u64,
}

pub fn load_manifest(path: &Path) -> Result<MrpackManifest, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("cannot inspect selected mrpack: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_ARCHIVE_BYTES as u64 {
        return Err("selected mrpack must be a regular, non-empty file smaller than 2 GiB".into());
    }
    let file = fs::File::open(path).map_err(|error| format!("cannot open selected mrpack: {error}"))?;
    let mut archive = ZipArchive::new(file).map_err(|_| "mrpack is not a valid ZIP archive".to_owned())?;
    if archive.len() == 0 || archive.len() > MAX_ENTRIES {
        return Err("mrpack entry count is invalid or exceeds the 50,000 entry limit".into());
    }
    let mut manifest = None;
    let mut names = std::collections::HashSet::new();
    let mut expanded = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|_| "mrpack contains an unreadable ZIP entry".to_owned())?;
        let name = String::from_utf8(entry.name_raw().to_owned()).map_err(|_| "mrpack contains a non-UTF-8 path".to_owned())?;
        if !names.insert(name.clone()) { return Err("mrpack contains duplicate archive paths".into()); }
        if entry.is_dir() { validate_archive_path(name.trim_end_matches('/'))?; continue; }
        validate_archive_path(&name)?;
        if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            return Err("mrpack symbolic links are not permitted".into());
        }
        expanded = expanded.checked_add(entry.size()).ok_or_else(|| "mrpack expanded size overflow".to_owned())?;
        if expanded > MAX_EXPANDED_BYTES { return Err("mrpack expanded content exceeds the 10 GiB limit".into()); }
        if name == "modrinth.index.json" {
            if entry.size() > MAX_MANIFEST_BYTES { return Err("mrpack manifest exceeds the 1 MiB limit".into()); }
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut bytes).map_err(|_| "could not read mrpack manifest".to_owned())?;
            manifest = Some(bytes);
        }
    }
    let bytes = manifest.ok_or_else(|| "mrpack is missing modrinth.index.json".to_owned())?;
    let parsed: MrpackManifest = serde_json::from_slice(&bytes).map_err(|_| "mrpack manifest is invalid".to_owned())?;
    validate_manifest(&parsed)?;
    Ok(parsed)
}

pub fn inspect_file(path: &Path) -> Result<MrpackSummary, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("cannot inspect selected mrpack: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("selected mrpack must be a regular file, not a symbolic link".into());
    }
    if metadata.len() == 0 || metadata.len() > MAX_ARCHIVE_BYTES as u64 {
        return Err("mrpack archive is empty or exceeds the 2 GiB limit".into());
    }
    let bytes = fs::read(path)
        .map_err(|error| format!("cannot read selected mrpack: {error}"))?;
    inspect_bytes(&bytes)
}

pub fn inspect_bytes(bytes: &[u8]) -> Result<MrpackSummary, String> {
    if bytes.is_empty() || bytes.len() > MAX_ARCHIVE_BYTES {
        return Err("mrpack archive is empty or exceeds the 2 GiB limit".into());
    }

    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .map_err(|_| "mrpack is not a valid ZIP archive".to_owned())?;
    if archive.len() == 0 || archive.len() > MAX_ENTRIES {
        return Err("mrpack entry count is invalid or exceeds the 50,000 entry limit".into());
    }

    let mut manifest_bytes = None;
    let mut names = std::collections::HashSet::new();
    let mut expanded_bytes = 0u64;
    let mut override_files = 0usize;

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)
            .map_err(|_| "mrpack contains an unreadable ZIP entry".to_owned())?;
        let name = String::from_utf8(entry.name_raw().to_owned())
            .map_err(|_| "mrpack contains a non-UTF-8 archive path".to_owned())?;
        if !names.insert(name.clone()) {
            return Err("mrpack contains duplicate archive paths".into());
        }
        if entry.is_dir() {
            validate_archive_path(name.trim_end_matches('/'))?;
            continue;
        }
        validate_archive_path(&name)?;
        if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            return Err("mrpack symbolic links are not permitted".into());
        }
        expanded_bytes = expanded_bytes.checked_add(entry.size())
            .ok_or_else(|| "mrpack expanded size overflow".to_owned())?;
        if expanded_bytes > MAX_EXPANDED_BYTES {
            return Err("mrpack expanded content exceeds the 10 GiB limit".into());
        }
        if name == "modrinth.index.json" {
            if entry.size() > MAX_MANIFEST_BYTES {
                return Err("mrpack manifest exceeds the 1 MiB limit".into());
            }
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut data)
                .map_err(|_| "could not read mrpack manifest".to_owned())?;
            manifest_bytes = Some(data);
        } else if name.starts_with("overrides/") {
            override_files += 1;
        }
    }

    let bytes = manifest_bytes.ok_or_else(|| "mrpack is missing modrinth.index.json".to_owned())?;
    let manifest: MrpackManifest = serde_json::from_slice(&bytes)
        .map_err(|_| "mrpack manifest is invalid JSON or has an unsupported structure".to_owned())?;
    validate_manifest(&manifest)?;

    let (loader, loader_version) = loader_info(&manifest.dependencies)?;
    Ok(MrpackSummary {
        name: manifest.name,
        version_id: manifest.version_id,
        minecraft_version: manifest.dependencies.minecraft,
        loader,
        loader_version,
        distributable_files: manifest.files.len(),
        override_files,
        expanded_bytes,
    })
}

fn validate_manifest(manifest: &MrpackManifest) -> Result<(), String> {
    if manifest.format_version != 1 || manifest.game != "minecraft" {
        return Err("unsupported mrpack format or game".into());
    }
    for (field, value) in [("name", manifest.name.as_str()), ("versionId", manifest.version_id.as_str()), ("Minecraft version", manifest.dependencies.minecraft.as_str())] {
        if value.trim().is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
            return Err(format!("mrpack {field} is invalid"));
        }
    }
    if manifest.files.len() > MAX_ENTRIES {
        return Err("mrpack contains too many distributable files".into());
    }
    let mut paths = std::collections::HashSet::new();
    for file in &manifest.files {
        validate_archive_path(&file.path)?;
        if file.path.starts_with("overrides/") || file.path == "modrinth.index.json" {
            return Err("mrpack file paths must be relative to the instance root".into());
        }
        if !paths.insert(file.path.as_str()) {
            return Err("mrpack manifest contains duplicate file paths".into());
        }
        if file.file_size > MAX_EXPANDED_BYTES {
            return Err("mrpack file exceeds the size limit".into());
        }
        if file.hashes.sha1.as_deref().is_none_or(|hash| !valid_hex(hash, 40))
            && file.hashes.sha512.as_deref().is_none_or(|hash| !valid_hex(hash, 128)) {
            return Err("each mrpack file must provide a valid SHA-1 or SHA-512 hash".into());
        }
        if file.downloads.is_empty() || file.downloads.len() > 20 {
            return Err("mrpack file must provide between 1 and 20 download URLs".into());
        }
        if file.downloads.iter().any(|url| !url.starts_with("https://") || url.len() > 4096 || url.chars().any(char::is_control)) {
            return Err("mrpack download URLs must use HTTPS and be valid".into());
        }
    }
    Ok(())
}

pub fn loader_info(dependencies: &MrpackDependencies) -> Result<(String, Option<String>), String> {
    let candidates = [
        ("fabric", dependencies.fabric_loader.as_deref()),
        ("quilt", dependencies.quilt_loader.as_deref()),
        ("forge", dependencies.forge.as_deref()),
        ("neoforge", dependencies.neoforge.as_deref()),
    ];
    let selected: Vec<_> = candidates.into_iter().filter_map(|(name, version)| version.map(|v| (name, v))).collect();
    if selected.len() > 1 {
        return Err("mrpack declares more than one mod loader".into());
    }
    Ok(selected.first().map(|(name, version)| ((*name).to_owned(), Some((*version).to_owned())))
        .unwrap_or_else(|| ("vanilla".to_owned(), None)))
}

fn valid_hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn validate_archive_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.starts_with('/') || path.starts_with('\\') || path.contains('\\') {
        return Err("mrpack contains an unsafe archive path".into());
    }
    let mut components = path.split('/');
    if components.any(|part| part.is_empty() || part == "." || part == ".." || part.contains(':') || part.chars().any(char::is_control)) {
        return Err("mrpack contains an unsafe archive path".into());
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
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
    fn inspects_valid_fabric_modpack() {
        let archive = fixture(r#"{
          "formatVersion":1,"game":"minecraft","versionId":"pack-1","name":"Example Pack",
          "files":[{"path":"mods/example.jar","hashes":{"sha1":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","sha512":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},"downloads":["https://cdn.example.org/example.jar"],"fileSize":123}],
          "dependencies":{"minecraft":"1.21.4","fabric-loader":"0.16.9"}
        }"#);
        let summary = inspect_bytes(&archive).unwrap();
        assert_eq!(summary.name, "Example Pack");
        assert_eq!(summary.loader, "fabric");
        assert_eq!(summary.loader_version.as_deref(), Some("0.16.9"));
        assert_eq!(summary.distributable_files, 1);
        assert_eq!(summary.override_files, 1);
    }

    #[test]
    fn rejects_manifest_path_traversal() {
        let archive = fixture(r#"{
          "formatVersion":1,"game":"minecraft","versionId":"bad","name":"Bad",
          "files":[{"path":"../outside.jar","hashes":{"sha1":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"downloads":["https://cdn.example.org/a.jar"],"fileSize":1}],
          "dependencies":{"minecraft":"1.21.4"}
        }"#);
        assert!(inspect_bytes(&archive).unwrap_err().contains("unsafe archive path"));
    }

    #[test]
    fn rejects_non_https_downloads() {
        let archive = fixture(r#"{
          "formatVersion":1,"game":"minecraft","versionId":"bad","name":"Bad",
          "files":[{"path":"mods/a.jar","hashes":{"sha1":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"downloads":["http://example.org/a.jar"],"fileSize":1}],
          "dependencies":{"minecraft":"1.21.4"}
        }"#);
        assert!(inspect_bytes(&archive).unwrap_err().contains("HTTPS"));
    }

    #[test]
    fn inspect_file_rejects_symlinks() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("ferrum-mrpack-{nonce}"));
        std::fs::create_dir_all(&root).unwrap();
        let target = root.join("target.mrpack");
        let link = root.join("link.mrpack");
        std::fs::write(&target, b"not a pack").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(inspect_file(&link).unwrap_err().contains("symbolic link"));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn inspect_file_rejects_directories() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("ferrum-mrpack-dir-{nonce}"));
        std::fs::create_dir_all(&root).unwrap();
        assert!(inspect_file(&root).unwrap_err().contains("regular file"));
        let _ = std::fs::remove_dir_all(root);
    }
}
