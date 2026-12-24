//! Shared, host-owned installation receipts for independently running Ferrum modules.
//!
//! Modules submit standard installation events in their RPC response. Core owns
//! persistence, snapshots, version history and verification; modules retain their
//! game-specific detection and update logic.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, atomic::{AtomicU64, Ordering}},
    time::{SystemTime, UNIX_EPOCH},
};

const STORE_FILE: &str = "installation-registry.json";
const SCHEMA_VERSION: u32 = 1;
const MAX_STORE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_FILES: usize = 100_000;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(1);
static REGISTRY_WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InstallationRegistry {
    pub schema_version: u32,
    #[serde(default)]
    pub installations: Vec<InstallationRecord>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InstallationRecord {
    pub module_id: String,
    pub component_id: String,
    pub installation_root: String,
    pub version: String,
    pub source: String,
    #[serde(default)]
    pub scope_paths: Vec<String>,
    pub installed_at: u64,
    pub last_updated: u64,
    #[serde(default)]
    pub history: Vec<InstallationEvent>,
    #[serde(default)]
    pub files: Vec<ManagedFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InstallationEvent {
    pub version: String,
    pub source: String,
    pub installed_at: u64,
    pub file_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ManagedFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerificationReport {
    pub status: String,
    pub module_id: String,
    pub component_id: String,
    pub installation_root: String,
    pub recorded_version: String,
    pub observed_version: Option<String>,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub missing: Vec<String>,
    pub checked_files: usize,
}

impl Default for InstallationRegistry {
    fn default() -> Self {
        Self { schema_version: SCHEMA_VERSION, installations: Vec::new() }
    }
}

impl InstallationRegistry {
    pub fn load(data_root: &Path) -> Result<Self> {
        let path = store_path(data_root);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).with_context(|| format!("inspecting {}", path.display())),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > MAX_STORE_BYTES {
            bail!("installation registry must be a regular file within the 32 MiB limit");
        }
        let registry: Self = serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("parsing {}", path.display()))?;
        registry.validate()?;
        Ok(registry)
    }

    pub fn save(&self, data_root: &Path) -> Result<()> {
        self.validate()?;
        ensure_real_directory(data_root)?;
        let path = store_path(data_root);
        let temp = data_root.join(format!(
            ".{STORE_FILE}.{}.{}.tmp",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let bytes = serde_json::to_vec_pretty(self)?;
        let result = (|| -> Result<()> {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)
                .with_context(|| format!("creating {}", temp.display()))?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            #[cfg(not(windows))]
            fs::rename(&temp, &path).with_context(|| format!("publishing {}", path.display()))?;
            #[cfg(windows)]
            {
                if path.exists() {
                    let backup = data_root.join(format!(".{STORE_FILE}.{}.{}.backup", std::process::id(), TEMP_ID.fetch_add(1, Ordering::Relaxed)));
                    let _ = fs::remove_file(&backup);
                    fs::rename(&path, &backup).with_context(|| format!("staging previous {}", path.display()))?;
                    if let Err(error) = fs::rename(&temp, &path) {
                        let _ = fs::rename(&backup, &path);
                        return Err(error).with_context(|| format!("publishing {}", path.display()));
                    }
                    let _ = fs::remove_file(backup);
                } else {
                    fs::rename(&temp, &path).with_context(|| format!("publishing {}", path.display()))?;
                }
            }
            if let Ok(directory) = File::open(data_root) { let _ = directory.sync_all(); }
            Ok(())
        })();
        if result.is_err() { let _ = fs::remove_file(&temp); }
        result
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            bail!("unsupported installation registry schema {}", self.schema_version);
        }
        let mut keys = std::collections::BTreeSet::new();
        for record in &self.installations {
            validate_identity(&record.module_id, &record.component_id, &record.version, &record.source)?;
            if record.installation_root.is_empty() || !Path::new(&record.installation_root).is_absolute() {
                bail!("installation registry contains a non-absolute root");
            }
            if !keys.insert((record.module_id.as_str(), record.component_id.as_str(), record.installation_root.as_str())) {
                bail!("installation registry contains duplicate component roots");
            }
            if record.files.len() > MAX_FILES { bail!("installation registry record exceeds file-count limit"); }
            for path in &record.scope_paths { validate_relative_path(path)?; }
            let mut paths = std::collections::BTreeSet::new();
            for file in &record.files {
                validate_relative_path(&file.path)?;
                if !paths.insert(file.path.as_str()) { bail!("duplicate managed file path"); }
                if file.size > MAX_FILE_BYTES || file.sha256.len() != 64
                    || !file.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                    bail!("invalid managed file digest");
                }
            }
        }
        Ok(())
    }
}

/// Record a completed module installation/update after capturing a safe SHA-256 snapshot.
/// Repeated versions are retained as history events but do not duplicate consecutive entries.
pub fn record_installation(
    data_root: &Path, module_id: &str, component_id: &str, installation_root: &Path,
    version: &str, source: &str,
) -> Result<InstallationRecord> {
    validate_identity(module_id, component_id, version, source)?;
    record_installation_scoped(data_root, module_id, component_id, installation_root, version, source, &[])
}

pub fn record_installation_scoped(
    data_root: &Path, module_id: &str, component_id: &str, installation_root: &Path,
    version: &str, source: &str, scope_paths: &[String],
) -> Result<InstallationRecord> {
    let _guard = REGISTRY_WRITE_LOCK.lock()
        .map_err(|_| anyhow::anyhow!("installation registry lock is poisoned"))?;
    validate_identity(module_id, component_id, version, source)?;
    let root = canonical_real_directory(installation_root)?;
    let files = snapshot_scope(&root, scope_paths)?;
    let now = unix_time();
    let root_text = root.to_string_lossy().into_owned();
    let mut registry = InstallationRegistry::load(data_root)?;
    let key = |record: &InstallationRecord| record.module_id == module_id
        && record.component_id == component_id && record.installation_root == root_text;
    let mut record = if let Some(index) = registry.installations.iter().position(key) {
        registry.installations.remove(index)
    } else {
        InstallationRecord {
            module_id: module_id.into(), component_id: component_id.into(),
            installation_root: root_text, version: version.into(), source: source.into(),
            scope_paths: scope_paths.to_vec(), installed_at: now, last_updated: now, history: Vec::new(), files: Vec::new(),
        }
    };
    if record.version != version || record.source != source || record.history.is_empty() {
        record.history.push(InstallationEvent {
            version: version.into(), source: source.into(), installed_at: now, file_count: files.len(),
        });
    }
    record.version = version.into();
    record.source = source.into();
    record.scope_paths = scope_paths.to_vec();
    record.last_updated = now;
    record.files = files;
    registry.installations.push(record.clone());
    registry.installations.sort_by(|a,b|
        a.module_id.cmp(&b.module_id).then(a.component_id.cmp(&b.component_id))
            .then(a.installation_root.cmp(&b.installation_root))
    );
    registry.save(data_root)?;
    Ok(record)
}

/// Compare a recorded receipt with the current installation without modifying either.
pub fn verify_installation(
    data_root: &Path, module_id: &str, component_id: &str, installation_root: &Path,
    observed_version: Option<&str>,
) -> Result<VerificationReport> {
    validate_identity(module_id, component_id, "0", "verify")?;
    verify_installation_scoped(data_root, module_id, component_id, installation_root, observed_version)
}

pub fn verify_installation_scoped(
    data_root: &Path, module_id: &str, component_id: &str, installation_root: &Path,
    observed_version: Option<&str>,
) -> Result<VerificationReport> {
    validate_identity(module_id, component_id, "0", "verify")?;
    let root = canonical_real_directory(installation_root)?;
    let root_text = root.to_string_lossy().into_owned();
    let registry = InstallationRegistry::load(data_root)?;
    let record = registry.installations.iter().find(|record|
        record.module_id == module_id && record.component_id == component_id
            && record.installation_root == root_text
    );
    let Some(record) = record else {
        return Ok(VerificationReport {
            status: "untracked".into(), module_id: module_id.into(), component_id: component_id.into(),
            installation_root: root_text, recorded_version: String::new(),
            observed_version: observed_version.map(str::to_owned), added: Vec::new(),
            changed: Vec::new(), missing: Vec::new(), checked_files: 0,
        });
    };
    let current = snapshot_scope(&root, &record.scope_paths)?;
    let old: BTreeMap<_, _> = record.files.iter().map(|file| (file.path.as_str(), file)).collect();
    let new: BTreeMap<_, _> = current.iter().map(|file| (file.path.as_str(), file)).collect();
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut missing = Vec::new();
    for (path, file) in &new {
        match old.get(path) {
            None => added.push((*path).to_owned()),
            Some(previous) if previous.size != file.size || previous.sha256 != file.sha256 =>
                changed.push((*path).to_owned()),
            _ => {}
        }
    }
    for path in old.keys() {
        if !new.contains_key(path) { missing.push((*path).to_string()); }
    }
    let version_changed = observed_version.is_some_and(|version| version != record.version);
    let status = if version_changed { "version_changed" }
        else if !added.is_empty() || !changed.is_empty() || !missing.is_empty() { "files_changed" }
        else { "verified" };
    Ok(VerificationReport {
        status: status.into(), module_id: module_id.into(), component_id: component_id.into(),
        installation_root: root_text, recorded_version: record.version.clone(),
        observed_version: observed_version.map(str::to_owned), added, changed, missing,
        checked_files: current.len(),
    })
}

fn snapshot_scope(root: &Path, paths: &[String]) -> Result<Vec<ManagedFile>> {
    if paths.is_empty() { return snapshot_tree(root); }
    if paths.len() > MAX_FILES { bail!("installation scope exceeds file-count limit"); }
    let mut files = Vec::with_capacity(paths.len());
    let mut seen = std::collections::BTreeSet::new();
    for relative in paths {
        validate_relative_path(relative)?;
        if !seen.insert(relative.as_str()) { bail!("duplicate scoped managed path"); }
        let mut path = root.to_path_buf();
        for component in Path::new(relative).components() {
            let std::path::Component::Normal(part) = component else { bail!("invalid scoped path"); };
            path.push(part);
            let metadata = fs::symlink_metadata(&path)
                .with_context(|| format!("managed file is missing: {relative}"))?;
            if metadata.file_type().is_symlink() { bail!("refusing a symbolic link in managed path: {relative}"); }
        }
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
            bail!("managed path must be a regular file within the size limit: {relative}");
        }
        let mut file = File::open(&path)?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 { break; }
            hasher.update(&buffer[..count]);
        }
        files.push(ManagedFile { path: relative.clone(), size: metadata.len(), sha256: hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect() });
    }
    files.sort_by(|a,b| a.path.cmp(&b.path));
    Ok(files)
}

fn snapshot_tree(root: &Path) -> Result<Vec<ManagedFile>> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).with_context(|| format!("reading {}", directory.display()))? {
            let entry = entry?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.file_type().is_symlink() {
                bail!("refusing to track a tree containing symbolic links: {}", path.display());
            }
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() {
                if files.len() >= MAX_FILES { bail!("installation contains more than {MAX_FILES} files"); }
                if metadata.len() > MAX_FILE_BYTES { bail!("file exceeds installation registry size limit: {}", path.display()); }
                let relative = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                validate_relative_path(&relative)?;
                let mut file = File::open(&path)?;
                let mut hasher = Sha256::new();
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    let count = file.read(&mut buffer)?;
                    if count == 0 { break; }
                    hasher.update(&buffer[..count]);
                }
                files.push(ManagedFile { path: relative, size: metadata.len(), sha256: hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect() });
            } else {
                bail!("refusing to track special filesystem entry: {}", path.display());
            }
        }
    }
    files.sort_by(|a,b| a.path.cmp(&b.path));
    Ok(files)
}

fn store_path(data_root: &Path) -> PathBuf { data_root.join(STORE_FILE) }

fn ensure_real_directory(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("creating data root {}", path.display()))?;
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        bail!("Ferrum data root must be a real directory, not a symbolic link");
    }
    Ok(())
}

fn canonical_real_directory(path: &Path) -> Result<PathBuf> {
    let original = fs::symlink_metadata(path).with_context(|| format!("inspecting installation root {}", path.display()))?;
    if original.file_type().is_symlink() || !original.is_dir() { bail!("installation root must be a real directory, not a symbolic link"); }
    let canonical = path.canonicalize().with_context(|| format!("resolving installation root {}", path.display()))?;
    let metadata = fs::symlink_metadata(&canonical)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        bail!("installation root must be a real directory");
    }
    Ok(canonical)
}

fn validate_identity(module_id: &str, component_id: &str, version: &str, source: &str) -> Result<()> {
    if module_id.is_empty() || module_id.len() > 128
        || !module_id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-') {
        bail!("invalid module identifier");
    }
    if component_id.is_empty() || component_id.len() > 128
        || !component_id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' || b == b'.') {
        bail!("invalid installation component identifier");
    }
    if version.is_empty() || version.len() > 128 || version.chars().any(char::is_control) {
        bail!("invalid installation version");
    }
    if source.is_empty() || source.len() > 256 || source.chars().any(char::is_control) {
        bail!("invalid installation source");
    }
    Ok(())
}

fn validate_relative_path(value: &str) -> Result<()> {
    let path = Path::new(value);
    if value.is_empty() || value.contains('\\') || value.contains('\0') || path.is_absolute()
        || path.components().any(|component| !matches!(component, std::path::Component::Normal(_))) {
        bail!("invalid managed relative path: {value}");
    }
    Ok(())
}

fn unix_time() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("ferrum-install-registry-{}-{}",
                std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    #[test]
    fn records_history_and_detects_modified_added_and_missing_files() {
        let temp = Temp::new();
        let data = temp.0.join("data");
        let game = temp.0.join("game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("a.bin"), b"original").unwrap();
        record_installation(&data, "io.github.example.game", "component", &game, "1.0", "test").unwrap();
        fs::write(game.join("a.bin"), b"modified").unwrap();
        fs::write(game.join("b.bin"), b"added").unwrap();
        let report = verify_installation(&data, "io.github.example.game", "component", &game, Some("1.1")).unwrap();
        assert_eq!(report.status, "version_changed");
        assert_eq!(report.changed, vec!["a.bin"]);
        assert_eq!(report.added, vec!["b.bin"]);
        fs::remove_file(game.join("a.bin")).unwrap();
        let report = verify_installation(&data, "io.github.example.game", "component", &game, None).unwrap();
        assert_eq!(report.missing, vec!["a.bin"]);
        let registry = InstallationRegistry::load(&data).unwrap();
        assert_eq!(registry.installations[0].history.len(), 1);
    }

    #[test]
    fn repeated_version_updates_refresh_snapshot_without_duplicate_history() {
        let temp = Temp::new();
        let data = temp.0.join("data");
        let game = temp.0.join("game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("a"), b"1").unwrap();
        record_installation(&data, "io.github.example.game", "lmp", &game, "1.0", "updater").unwrap();
        fs::write(game.join("a"), b"2").unwrap();
        record_installation(&data, "io.github.example.game", "lmp", &game, "1.0", "updater").unwrap();
        assert_eq!(InstallationRegistry::load(&data).unwrap().installations[0].history.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_trees() {
        use std::os::unix::fs::symlink;
        let temp = Temp::new();
        let data = temp.0.join("data");
        let game = temp.0.join("game");
        let outside = temp.0.join("outside");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, game.join("linked")).unwrap();
        assert!(record_installation(&data, "io.github.example.game", "lmp", &game, "1.0", "test").is_err());
    }

    #[test]
    fn rejects_path_traversal_and_invalid_component_names() {
        assert!(validate_relative_path("../outside").is_err());
        assert!(validate_identity("io.github.example.game", "../lmp", "1.0", "test").is_err());
    }
}


#[cfg(test)]
mod scoped_receipt_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn scoped_component_receipt_does_not_claim_sibling_files() {
        let temp = std::env::temp_dir().join(format!(
            "ferrum-scoped-receipt-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let data = temp.join("data");
        let root = temp.join("lmp");
        fs::create_dir_all(root.join("Binaries/Win64/ASI")).unwrap();
        fs::write(root.join("Binaries/Win64/ASI/LMPMilanHost-v25.0.asi"), b"host").unwrap();
        fs::write(root.join("Binaries/Win64/ASI/TextureOverride-v5.asi"), b"other plugin").unwrap();
        let scope = vec!["Binaries/Win64/ASI/LMPMilanHost-v25.0.asi".to_owned()];
        record_installation_scoped(
            &data, "io.github.example.mass-effect", "milanhost", &root, "25.0", "test", &scope
        ).unwrap();
        fs::write(root.join("Binaries/Win64/ASI/TextureOverride-v5.asi"), b"changed other plugin").unwrap();
        let report = verify_installation_scoped(
            &data, "io.github.example.mass-effect", "milanhost", &root, Some("25.0")
        ).unwrap();
        assert_eq!(report.status, "verified");
        assert_eq!(report.checked_files, 1);
        let _ = fs::remove_dir_all(temp);
    }
}
