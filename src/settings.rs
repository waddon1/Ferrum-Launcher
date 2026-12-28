use crate::util;
use serde::{Deserialize, Serialize};

/// Accent colour of the interface.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Crimson,
    Green,
    Orange,
    Yellow,
    Blue,
    Purple,
}

impl Accent {
    pub const ALL: [Self; 6] = [
        Self::Crimson,
        Self::Green,
        Self::Orange,
        Self::Yellow,
        Self::Blue,
        Self::Purple,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Crimson => "Crimson",
            Self::Green => "Green",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        }
    }

    /// Main accent colour.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Crimson => [0xd2, 0x0b, 0x32],
            Self::Green => [0x5d, 0xa5, 0x3a],
            Self::Orange => [0xf0, 0x8a, 0x24],
            Self::Yellow => [0xe8, 0xbc, 0x2c],
            Self::Blue => [0x3b, 0x8e, 0xea],
            Self::Purple => [0x9b, 0x6b, 0xf2],
        }
    }

    /// Darker shade for selections and pressed states.
    pub fn dark_rgb(self) -> [u8; 3] {
        match self {
            Self::Crimson => [0x8d, 0x08, 0x22],
            Self::Green => [0x3f, 0x7a, 0x26],
            Self::Orange => [0xb0, 0x61, 0x14],
            Self::Yellow => [0xa8, 0x85, 0x14],
            Self::Blue => [0x2a, 0x64, 0xad],
            Self::Purple => [0x6e, 0x45, 0xb8],
        }
    }

    /// Text colour that stays readable on top of the accent.
    pub fn text_on_rgb(self) -> [u8; 3] {
        match self {
            Self::Orange | Self::Yellow => [0x1a, 0x1a, 0x1a],
            Self::Crimson => [0xff, 0xff, 0xff],
            _ => [0xff, 0xff, 0xff],
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub memory_gb: u32,
    pub offline: bool,
    pub offline_name: String,
    /// Run the game in a bubblewrap sandbox.
    pub sandbox: bool,
    pub accent: Accent,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            memory_gb: 4,
            offline: false,
            offline_name: "Player".into(),
            sandbox: false,
            accent: Accent::Crimson,
        }
    }
}

impl Settings {
    fn path() -> std::path::PathBuf {
        util::root().join("settings.json")
    }

    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }

    /// Persist settings and report failures to native frontends.
    pub fn save_checked(&self) -> anyhow::Result<()> {
        let path = Self::path();
        let root = util::root();
        std::fs::create_dir_all(&root)?;
        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        let data = serde_json::to_vec_pretty(self)?;
        std::fs::write(&tmp, data)?;
        #[cfg(not(target_os = "windows"))]
        {
            std::fs::rename(&tmp, &path)?;
        }
        #[cfg(target_os = "windows")]
        {
            let backup = path.with_extension("json.bak");
            let had_old = path.exists();
            if had_old {
                std::fs::rename(&path, &backup)?;
            }
            if let Err(error) = std::fs::rename(&tmp, &path) {
                if had_old {
                    let _ = std::fs::rename(&backup, &path);
                }
                let _ = std::fs::remove_file(&tmp);
                return Err(error.into());
            }
            if had_old {
                let _ = std::fs::remove_file(backup);
            }
        }
        Ok(())
    }

    pub fn save(&self) {
        let _ = self.save_checked();
    }

        let path = Self::path();
        if std::fs::create_dir_all(util::root()).is_err() {
            return;
        }
        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        if let Ok(data) = serde_json::to_vec_pretty(self) {
            if std::fs::write(&tmp, data).is_err() {
                return;
            }
            #[cfg(not(target_os = "windows"))]
            {
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
            #[cfg(target_os = "windows")]
            {
                let backup = path.with_extension("json.bak");
                let had_old = path.exists();
                if had_old && std::fs::rename(&path, &backup).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return;
                }
                if std::fs::rename(&tmp, &path).is_err() {
                    if had_old {
                        let _ = std::fs::rename(&backup, &path);
                    }
                    let _ = std::fs::remove_file(&tmp);
                    return;
                }
                if had_old {
                    let _ = std::fs::remove_file(backup);
                }
            }
        }
    }
}
