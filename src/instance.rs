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
        || name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'))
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
        util::instances_dir().join(&self.name).join("minecraft")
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
            std::fs::copy(&from, &to)
                .with_context(|| format!("copying '{}'", from.display()))?;
        }
    }
    Ok(())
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
        for name in ["", " ", ".", "..", "../escape", "a/b", "a\\\\b", "name:", "name?", "trailing.", "trailing ", "CON", "nul.txt", "COM1", "LPT9"] {
            assert!(validate_instance_name(name).is_err(), "accepted {name:?}");
        }
    }
}
