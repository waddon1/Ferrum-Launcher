//! Persistent host-owned activation preferences for installed modules.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateFile {
    schema_version: u32,
    enabled: BTreeMap<String, bool>,
}

#[derive(Clone, Debug)]
pub struct ModuleLifecycleStore {
    path: PathBuf,
    state: StateFile,
}

impl ModuleLifecycleStore {
    pub fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join("module-state.json");
        let state = match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 1024 * 1024 {
                    bail!("module lifecycle state must be a regular file no larger than 1 MiB");
                }
                let state: StateFile = serde_json::from_slice(&fs::read(&path)?)
                    .context("parsing module lifecycle state")?;
                if state.schema_version != 1 { bail!("unsupported module lifecycle state schema"); }
                for id in state.enabled.keys() { validate_id(id)?; }
                state
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound =>
                StateFile { schema_version: 1, enabled: BTreeMap::new() },
            Err(error) => return Err(error.into()),
        };
        Ok(Self { path, state })
    }

    /// Unrecorded modules remain enabled to preserve existing installations.
    pub fn is_enabled(&self, module_id: &str) -> Result<bool> {
        validate_id(module_id)?;
        Ok(self.state.enabled.get(module_id).copied().unwrap_or(true))
    }

    pub fn set_enabled(&mut self, module_id: &str, enabled: bool) -> Result<()> {
        validate_id(module_id)?;
        let previous = self.state.enabled.insert(module_id.to_owned(), enabled);
        if let Err(error) = self.persist() {
            match previous {
                Some(value) => { self.state.enabled.insert(module_id.to_owned(), value); }
                None => { self.state.enabled.remove(module_id); }
            }
            return Err(error);
        }
        Ok(())
    }

    fn persist(&self) -> Result<()> {
        let parent = self.path.parent().context("missing state parent")?;
        fs::create_dir_all(parent)?;
        let meta = fs::symlink_metadata(parent)?;
        if meta.file_type().is_symlink() || !meta.is_dir() { bail!("data root must be a real directory"); }
        let temp = parent.join(format!(".module-state-{}.tmp", std::process::id()));
        let bytes = serde_json::to_vec_pretty(&self.state)?;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        use std::io::Write;
        let result = (|| -> Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&temp, &self.path)?;
            Ok(())
        })();
        if result.is_err() { let _ = fs::remove_file(&temp); }
        result
    }
}

fn validate_id(id: &str) -> Result<()> {
    let parts: Vec<_> = id.split('.').collect();
    if parts.len() < 3 || !parts.iter().all(|part| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_lowercase()
            && part.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
            && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    }) { bail!("invalid module identifier"); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let p = std::env::temp_dir().join(format!("ferrum-lifecycle-{n}"));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    #[test]
    fn unknown_modules_default_enabled_and_changes_persist() {
        let root = Temp::new();
        let mut store = ModuleLifecycleStore::load(&root.0).unwrap();
        assert!(store.is_enabled("io.example.game").unwrap());
        store.set_enabled("io.example.game", false).unwrap();
        assert!(!ModuleLifecycleStore::load(&root.0).unwrap().is_enabled("io.example.game").unwrap());
        let mut store = ModuleLifecycleStore::load(&root.0).unwrap();
        store.set_enabled("io.example.game", true).unwrap();
        assert!(ModuleLifecycleStore::load(&root.0).unwrap().is_enabled("io.example.game").unwrap());
    }

    #[test]
    fn rejects_invalid_ids_and_unsupported_schema() {
        let root = Temp::new();
        let store = ModuleLifecycleStore::load(&root.0).unwrap();
        assert!(store.is_enabled("../outside").is_err());
        fs::write(root.0.join("module-state.json"), r#"{"schema_version":9,"enabled":{}}"#).unwrap();
        assert!(ModuleLifecycleStore::load(&root.0).is_err());
    }
}
