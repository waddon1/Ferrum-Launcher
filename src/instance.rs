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

impl Instance {
    pub fn dir_for(name: &str) -> Result<PathBuf> {
        if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
            bail!("invalid instance name: {name:?}");
        }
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
