use crate::util;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Per-modpack launch options, editable in the GUI (and with `waddon1-launcher config`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct LaunchSettings {
    /// Path to a `java` binary. Empty means the managed runtime that matches the Minecraft version.
    pub java_path: String,
    /// Max heap in MB. None means the global default from Settings.
    pub memory_mb: Option<u32>,
    /// Initial heap (-Xms) in MB.
    pub min_memory_mb: Option<u32>,
    /// Extra JVM arguments, shell-style quoting. Added after the launcher's own, so they can override.
    pub jvm_args: String,
    /// Extra game (Minecraft) arguments.
    pub game_args: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Instance {
    pub name: String,
    pub pack_name: String,
    pub pack_version: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    /// Version id under shared/versions that is launched (vanilla id, or the loader's profile id).
    pub version_id: String,
    /// Provider that owns this modpack source (modrinth, curseforge, or another adapter).
    /// Prevents provider IDs from being interpreted by the wrong update adapter.
    #[serde(default)]
    pub source_provider: Option<String>,
    /// Modrinth project slug this instance was installed from (enables update checks).
    #[serde(default)]
    pub project: Option<String>,
    /// Modrinth version id that is currently installed.
    #[serde(default)]
    pub source_version: Option<String>,
    /// Modrinth icon of the pack.
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub launch: LaunchSettings,
    /// Paths (relative to the game folder) of the files the modpack itself ships, e.g. `mods/sodium.jar`.
    /// Lets the Mods window tell pack mods from ones you added.
    #[serde(default)]
    pub pack_files: Vec<String>,
    /// Set by the Minecraft module, whose installs use `.minecraft` rather than `minecraft`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_directory: Option<String>,
}


fn copy_missing(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_missing(&entry.path(), &target)?;
        } else if kind.is_file() && !target.exists() {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Validate names for portability across Windows, Linux and archive exports.
fn validate_instance_name(name: &str) -> Result<()> {
    if name != name.trim() {
        bail!("instance names cannot start or end with whitespace");
    }
    if name.is_empty()
        || name != name.trim_end_matches(['.', ' '])
        || name == "."
        || name == ".."
        || name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        bail!("invalid instance name: {name:?}");
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit() && stem.as_bytes()[3] != b'0')
    {
        bail!("'{name}' is reserved by Windows and cannot be used as an instance name");
    }
    if name.len() > 100 {
        bail!("instance names must be 100 bytes or fewer");
    }
    Ok(())
}

impl Instance {
    pub fn dir_for(name: &str) -> Result<PathBuf> {
        validate_instance_name(name)?;
        Ok(util::instances_dir().join(name))
    }

    pub fn game_dir(&self) -> PathBuf {
        // Only the two known layouts are accepted; metadata never supplies a free-form path.
        let folder = match self.game_directory.as_deref() {
            Some(".minecraft") => ".minecraft",
            _ => "minecraft",
        };
        util::instances_dir().join(&self.name).join(folder)
    }

    /// Copy loader profiles and libraries the module installed inside the instance
    /// into the shared folder that launching reads from. Existing files are kept.
    pub fn import_module_files(&self) -> Result<()> {
        if self.game_directory.as_deref() != Some(".minecraft") {
            return Ok(());
        }
        for folder in ["versions", "libraries"] {
            copy_missing(&self.game_dir().join(folder), &util::shared().join(folder))?;
        }
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        let dir = Self::dir_for(&self.name)?;
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("instance.json"), serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn load(name: &str) -> Result<Self> {
        let path = Self::dir_for(name)?.join("instance.json");
        let data = std::fs::read(&path).with_context(|| {
            format!("instance '{name}' not found (try `waddon1-launcher list`)")
        })?;
        Ok(serde_json::from_slice(&data)?)
    }


    /// Rename an instance directory and update its metadata atomically where possible.
    pub fn rename(&mut self, new_name: &str) -> Result<()> {
        let new_name = new_name.trim();
        let source = Self::dir_for(&self.name)?;
        let target = Self::dir_for(new_name)?;
        if new_name == self.name { bail!("the instance already has that name"); }
        if target.exists() { bail!("an instance named '{new_name}' already exists"); }
        std::fs::rename(&source, &target)
            .with_context(|| format!("renaming '{}' to '{new_name}'", self.name))?;
        let old_name = std::mem::replace(&mut self.name, new_name.to_string());
        if let Err(error) = self.save() {
            self.name = old_name;
            let _ = std::fs::rename(&target, &source);
            return Err(error);
        }
        Ok(())
    }

    /// Duplicate the complete instance, including worlds, mods, resource packs and settings.
    pub fn duplicate(&self, new_name: &str) -> Result<Self> {
        let target = Self::dir_for(new_name.trim())?;
        if target.exists() { bail!("an instance named '{}' already exists", new_name.trim()); }
        let source = Self::dir_for(&self.name)?;
        if let Err(error) = copy_instance_tree(&source, &target) {
            let _ = std::fs::remove_dir_all(&target);
            return Err(error);
        }
        let mut duplicate = self.clone();
        duplicate.name = new_name.trim().to_string();
        if let Err(error) = duplicate.save() {
            let _ = std::fs::remove_dir_all(&target);
            return Err(error);
        }
        Ok(duplicate)
    }

    pub fn list() -> Result<Vec<Self>> {
        let dir = util::instances_dir();
        let mut out = vec![];
        if !dir.exists() {
            return Ok(out);
        }
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            if let Some(n) = e.file_name().to_str()
                && let Ok(i) = Self::load(n)
            {
                out.push(i);
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
}

/// Copy only regular files and directories; never follow symbolic links out of an instance.
fn copy_instance_tree(source: &std::path::Path, target: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if file_type.is_symlink() {
            bail!("cannot duplicate an instance containing symbolic link '{}'", from.display());
        } else if file_type.is_dir() {
            copy_instance_tree(&from, &to)?;
        } else if file_type.is_file() {
            if from.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".part")) {
                continue;
            }
            crate::storage::copy_file(&from, &to)
                .with_context(|| format!("copying '{}'", from.display()))?;
        }
    }
    Ok(())
}


/// Export an instance as a portable ZIP archive. Partial downloads and symbolic links are excluded/rejected.
pub fn export_archive(name: &str, destination: &std::path::Path) -> Result<()> {
    use std::io::Write;
    let source = Instance::dir_for(name)?;
    if !source.is_dir() { bail!("instance '{name}' does not exist"); }
    let file = std::fs::File::create(destination)
        .with_context(|| format!("creating {}", destination.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    fn add_tree(
        zip: &mut zip::ZipWriter<std::fs::File>,
        root: &std::path::Path,
        dir: &std::path::Path,
        options: zip::write::SimpleFileOptions,
    ) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let ty = entry.file_type()?;
            if ty.is_symlink() {
                bail!("cannot export an instance containing symbolic link '{}'", path.display());
            }
            let rel = path.strip_prefix(root)?.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>().join("/");
            if ty.is_dir() {
                zip.add_directory(format!("{rel}/"), options)?;
                add_tree(zip, root, &path, options)?;
            } else if ty.is_file() {
                if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".part")) {
                    continue;
                }
                zip.start_file(rel, options)?;
                let mut input = std::fs::File::open(&path)?;
                std::io::copy(&mut input, zip)?;
            }
        }
        Ok(())
    }
    if let Err(error) = add_tree(&mut zip, &source, &source, options) {
        drop(zip);
        let _ = std::fs::remove_file(destination);
        return Err(error);
    }
    zip.finish()?.sync_all()?;
    Ok(())
}

/// Import a ZIP archive into the instances directory. Every path is checked and extraction is size-limited.
pub fn import_archive(source: &std::path::Path, requested_name: Option<&str>) -> Result<Instance> {
    use std::io::{Read, Write};
    const MAX_ENTRIES: usize = 100_000;
    const MAX_TOTAL: u64 = 8 * 1024 * 1024 * 1024;
    let file = std::fs::File::open(source)
        .with_context(|| format!("opening {}", source.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("opening instance archive")?;
    if archive.len() > MAX_ENTRIES {
        bail!("archive contains too many entries");
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let temp_name = format!(".import-{}-{nonce}", std::process::id());
    let temp = util::instances_dir().join(temp_name);
    std::fs::create_dir_all(&temp)?;
    let extraction = (|| -> Result<Instance> {
        let mut total = 0u64;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            if entry.is_symlink() || entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
                bail!("archive contains a symbolic link");
            }
            let raw = entry.name().context("invalid archive entry path")?.to_string();
            let output = util::safe_join(&temp, &raw)?;
            if entry.is_dir() {
                std::fs::create_dir_all(&output)?;
                continue;
            }
            if let Some(parent) = output.parent() { std::fs::create_dir_all(parent)?; }
            let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&output)
                .with_context(|| format!("creating archive file '{}'", raw))?;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let n = entry.read(&mut buffer)?;
                if n == 0 { break; }
                total = total.checked_add(n as u64).ok_or_else(|| anyhow::anyhow!("archive size overflow"))?;
                if total > MAX_TOTAL { bail!("archive expands beyond the 8 GiB import limit"); }
                out.write_all(&buffer[..n])?;
            }
        }
        let metadata = std::fs::read(temp.join("instance.json"))
            .context("archive does not contain instance.json")?;
        let mut instance: Instance = serde_json::from_slice(&metadata)
            .context("invalid instance.json in archive")?;
        let new_name = requested_name.map(str::to_string).unwrap_or_else(|| instance.name.clone());
        validate_instance_name(&new_name)?;
        let destination = Instance::dir_for(&new_name)?;
        if destination.exists() { bail!("an instance named '{new_name}' already exists"); }
        instance.name = new_name.clone();
        std::fs::write(temp.join("instance.json"), serde_json::to_vec_pretty(&instance)?)?;
        std::fs::rename(&temp, &destination)
            .with_context(|| format!("installing imported instance '{new_name}'"))?;
        Ok(instance)
    })();
    if extraction.is_err() { let _ = std::fs::remove_dir_all(&temp); }
    extraction
}


#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn accepts_portable_names() {
        assert!(validate_instance_name("My Modpack 1.21").is_ok());
        assert!(validate_instance_name("Fabric-Server_2").is_ok());
        assert!(validate_instance_name("世界").is_ok());
    }

    #[test]
    fn rejects_unsafe_or_nonportable_names() {
        for name in ["", " ", ".", "..", "../escape", "a/b", "a\\b", "name:", "name?", "trailing.", "trailing ", "CON", "nul.txt", "COM1", "LPT9"] {
            assert!(validate_instance_name(name).is_err(), "accepted {name:?}");
        }
    }
}

#[cfg(test)]
mod module_layout_tests {
    use super::*;

    #[test]
    fn module_instances_launch_from_dot_minecraft() {
        let mut value = serde_json::json!({"name":"a","pack_name":"","pack_version":"","mc_version":"1.21.11",
            "loader":"vanilla","loader_version":null,"version_id":"1.21.11"});
        let plain: Instance = serde_json::from_value(value.clone()).unwrap();
        assert!(plain.game_dir().ends_with("a/minecraft"));
        value["game_directory"] = ".minecraft".into();
        let module: Instance = serde_json::from_value(value.clone()).unwrap();
        assert!(module.game_dir().ends_with("a/.minecraft"));
        value["game_directory"] = "../../etc".into();
        let odd: Instance = serde_json::from_value(value).unwrap();
        assert!(odd.game_dir().ends_with("a/minecraft"));
    }
}
