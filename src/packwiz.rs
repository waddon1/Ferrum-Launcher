//! Native Rust support for the Packwiz 1.1.0 project format.
//! This first implementation manages local files and index integrity. Remote
//! Modrinth/CurseForge metafiles and export targets are layered on top later.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pack {
    pub name: String,
    #[serde(rename = "pack-format")]
    pub pack_format: String,
    pub index: IndexRef,
    pub versions: Versions,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexRef {
    pub file: String,
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    pub hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Versions {
    pub minecraft: String,
    pub fabric: Option<String>,
    pub quilt: Option<String>,
    pub forge: Option<String>,
    pub neoforge: Option<String>,
    pub liteloader: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Index {
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    #[serde(default)]
    pub files: Vec<IndexEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexEntry {
    pub file: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metafile: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserve: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(rename = "hash-format", default, skip_serializing_if = "Option::is_none")]
    pub hash_format: Option<String>,
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn read_pack(root: &Path) -> Result<Pack> {
    let path = root.join("pack.toml");
    let data = std::fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    let pack: Pack = toml::from_str(&data).context("parsing pack.toml")?;
    if !pack.pack_format.starts_with("packwiz:") {
        bail!("unsupported pack format '{}'", pack.pack_format);
    }
    let format_version = pack.pack_format.trim_start_matches("packwiz:");
    let major = format_version.split('.').next().and_then(|v| v.parse::<u64>().ok());
    if major.is_none_or(|v| v > 1) {
        bail!("unsupported Packwiz format version '{}'", pack.pack_format);
    }
    if pack.index.hash_format != "sha256" {
        bail!("this Rust implementation currently supports sha256 index hashes");
    }
    crate::util::safe_join(root, &pack.index.file)?;
    Ok(pack)
}

fn read_index(root: &Path, pack: &Pack) -> Result<Index> {
    let path = crate::util::safe_join(root, &pack.index.file)?;
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    crate::util::verify_sha256(&bytes, &pack.index.hash, "Packwiz index")?;
    let index: Index = toml::from_str(std::str::from_utf8(&bytes)?)?;
    if index.hash_format != "sha256" {
        bail!("this Rust implementation currently supports sha256 file hashes");
    }
    Ok(index)
}

pub fn init(root: &Path, name: &str, minecraft: &str, loader: Option<(&str, &str)>, author: Option<&str>) -> Result<()> {
    if root.join("pack.toml").exists() {
        bail!("{} already contains pack.toml", root.display());
    }
    if name.trim().is_empty() || minecraft.trim().is_empty() {
        bail!("pack name and Minecraft version are required");
    }
    std::fs::create_dir_all(root)?;
    let mut versions = Versions {
        minecraft: minecraft.to_string(),
        fabric: None, quilt: None, forge: None, neoforge: None, liteloader: None,
    };
    if let Some((kind, version)) = loader {
        match kind.to_ascii_lowercase().as_str() {
            "fabric" => versions.fabric = Some(version.to_string()),
            "quilt" => versions.quilt = Some(version.to_string()),
            "forge" => versions.forge = Some(version.to_string()),
            "neoforge" => versions.neoforge = Some(version.to_string()),
            "liteloader" => versions.liteloader = Some(version.to_string()),
            _ => bail!("unsupported Packwiz loader '{kind}'"),
        }
    }
    let index = Index { hash_format: "sha256".into(), files: Vec::new() };
    let index_text = toml::to_string_pretty(&index)?;
    std::fs::write(root.join("index.toml"), &index_text)?;
    let pack = Pack {
        name: name.trim().to_string(),
        pack_format: "packwiz:1.1.0".into(),
        index: IndexRef { file: "index.toml".into(), hash_format: "sha256".into(), hash: sha256(index_text.as_bytes()) },
        versions,
        author: author.map(str::to_string),
        description: None,
        version: Some("1.0.0".into()),
    };
    std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack)?)?;
    Ok(())
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<IndexEntry>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            bail!("Packwiz project cannot index symbolic links: {}", path.display());
        }
        if ty.is_dir() {
            let name = entry.file_name();
            if name == ".git" || name == ".github" || name == "target" {
                continue;
            }
            collect_files(root, &path, out)?;
        } else if ty.is_file() {
            let rel = path.strip_prefix(root)?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            if rel == "pack.toml" || rel == "index.toml" || rel == ".packwizignore"
                || rel.ends_with(".part")
            {
                continue;
            }
            let bytes = std::fs::read(&path).with_context(|| format!("hashing {}", path.display()))?;
            let metafile = rel.ends_with(".pw.toml");\n            out.push(IndexEntry { file: rel, hash: sha256(&bytes), metafile: metafile.then_some(true), preserve: None, alias: None, hash_format: None });
        }
    }
    Ok(())
}

pub fn refresh(root: &Path) -> Result<usize> {
    let mut pack = read_pack(root)?;
    if pack.index.file != "index.toml" {
        bail!("refresh currently requires the index file to be named index.toml");
    }
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort_by(|a, b| a.file.cmp(&b.file));
    let index = Index { hash_format: "sha256".into(), files };
    let index_text = toml::to_string_pretty(&index)?;
    std::fs::write(root.join("index.toml"), &index_text)?;
    pack.index.hash = sha256(index_text.as_bytes());
    std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack)?)?;
    Ok(index.files.len())
}

pub fn validate(root: &Path) -> Result<usize> {
    let pack = read_pack(root)?;
    let index = read_index(root, &pack)?;
    for entry in &index.files {
        let path = crate::util::safe_join(root, &entry.file)?;
        let bytes = std::fs::read(&path).with_context(|| format!("missing Packwiz file '{}'", entry.file))?;
        if sha256(&bytes) != entry.hash.to_ascii_lowercase() {
            bail!("hash mismatch for '{}'; run refresh after editing files", entry.file);
        }
    }
    Ok(index.files.len())
}

pub fn default_project_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_refreshes_and_validates_a_project() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Test Pack", "1.21.1", Some(("fabric", "0.16.0")), Some("Test Author")).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/example.jar"), b"example mod").unwrap();
        assert_eq!(refresh(&root).unwrap(), 1);
        assert_eq!(validate(&root).unwrap(), 1);
        std::fs::write(root.join("mods/example.jar"), b"changed").unwrap();
        assert!(validate(&root).is_err());
        assert_eq!(refresh(&root).unwrap(), 1);
        assert_eq!(validate(&root).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_index_path_traversal() {
        let root = std::env::temp_dir().join(format!("w1-packwiz-path-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        init(&root, "Test", "1.21", None, None).unwrap();
        let mut pack = read_pack(&root).unwrap();
        pack.index.file = "../outside.toml".into();
        std::fs::write(root.join("pack.toml"), toml::to_string_pretty(&pack).unwrap()).unwrap();
        assert!(read_pack(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
