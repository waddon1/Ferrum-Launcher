//! Local module inventory and safe version removal.

use crate::module_system::registry::{DiscoveryReport, discover_installed_modules};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static REMOVAL_ID: AtomicU64 = AtomicU64::new(1);

/// Return installed module versions and any directories that could not be loaded.
pub fn installed_modules(data_root: &Path) -> Result<DiscoveryReport> {
    discover_installed_modules(data_root)
}

/// Persist the activation preference for one installed module ID. Disabling a
/// module does not remove its installed files or module-owned data.
pub fn set_module_enabled(data_root: &Path, module_id: &str, enabled: bool) -> Result<()> {
    if !valid_module_id(module_id) {
        bail!("invalid module identifier");
    }
    let report = discover_installed_modules(data_root)?;
    if !report.modules.iter().any(|module| module.manifest.id == module_id) {
        bail!("module '{module_id}' is not installed");
    }
    crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)?
        .set_enabled(module_id, enabled)
}

/// Select the exact installed version that Ferrum should launch for a module.
pub fn set_active_module_version(data_root: &Path, module_id: &str, version: &str) -> Result<()> {
    if !valid_module_id(module_id) || !valid_version(version) {
        bail!("invalid module identifier or version");
    }
    let report = discover_installed_modules(data_root)?;
    if !report.modules.iter().any(|module| module.manifest.id == module_id && module.manifest.version == version) {
        bail!("module '{module_id}' version '{version}' is not installed and valid");
    }
    crate::module_system::lifecycle::ModuleLifecycleStore::load(data_root)?
        .set_active_version(module_id, version)
}

/// Remove every installed version of a module except the version just
/// activated by a successful upgrade.
pub fn remove_other_module_versions(data_root: &Path, module_id: &str, keep_version: &str) -> Result<()> {
    if !valid_module_id(module_id) || !valid_version(keep_version) {
        bail!("invalid module identifier or version");
    }
    let report = discover_installed_modules(data_root)?;
    let old_versions: Vec<String> = report.modules.iter()
        .filter(|module| module.manifest.id == module_id && module.manifest.version != keep_version)
        .map(|module| module.manifest.version.clone())
        .collect();
    for version in old_versions {
        remove_module_version(data_root, module_id, &version)
            .with_context(|| format!("removing previous version {module_id} {version} after upgrade"))?;
    }
    Ok(())
}

/// Remove one exact installed version. The caller must obtain explicit user
/// confirmation before invoking this operation.
pub fn remove_module_version(data_root: &Path, module_id: &str, version: &str) -> Result<()> {
    if !valid_module_id(module_id) {
        bail!("invalid module identifier");
    }
    if !valid_version(version) {
        bail!("invalid module version");
    }

    let modules_root = data_root.join("modules");
    let canonical_root = modules_root.canonicalize()
        .with_context(|| format!("module directory does not exist: {}", modules_root.display()))?;
    if !canonical_root.is_dir() {
        bail!("module installation root is not a directory");
    }

    let module_dir = canonical_root.join(module_id);
    let module_metadata = fs::symlink_metadata(&module_dir)
        .with_context(|| format!("module is not installed: {module_id}"))?;
    if module_metadata.file_type().is_symlink() || !module_metadata.is_dir() {
        bail!("module directory is not a regular directory");
    }
    let canonical_module_dir = module_dir.canonicalize()?;
    if canonical_module_dir.parent() != Some(canonical_root.as_path()) {
        bail!("module directory resolves outside the module installation root");
    }

    let version_dir = canonical_module_dir.join(version);
    let version_metadata = fs::symlink_metadata(&version_dir)
        .with_context(|| format!("module version is not installed: {module_id} {version}"))?;
    if version_metadata.file_type().is_symlink() || !version_metadata.is_dir() {
        bail!("module version is not a regular directory");
    }
    let canonical_version_dir = version_dir.canonicalize()?;
    if canonical_version_dir.parent() != Some(canonical_module_dir.as_path()) {
        bail!("module version directory resolves outside its module directory");
    }

    // Rename out of the visible version namespace before deleting. If deletion
    // fails, the hidden removal directory is left for diagnosis rather than
    // presenting a partially removed version as installed.
    let removal_dir = canonical_module_dir.join(format!(
        ".removing-{}-{}",
        std::process::id(),
        REMOVAL_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::rename(&version_dir, &removal_dir)
        .context("moving module version into removal staging")?;
    fs::remove_dir_all(&removal_dir)
        .context("deleting staged module version")?;

    // Remove the now-empty module ID directory; failure is harmless and does
    // not change the successful removal of the requested version.
    let _ = fs::remove_dir(&canonical_module_dir);
    Ok(())
}

fn valid_module_id(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 3 && parts.iter().all(|part| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_lowercase()
            && part.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
            && part.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
            })
    })
}

fn valid_version(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
        })
        && value != "."
        && value != ".."
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ferrum-module-manager-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn removes_only_the_requested_version() {
        let temp = TestDirectory::new();
        let module_dir = temp.0.join("modules/io.github.example.game");
        fs::create_dir_all(module_dir.join("1.0.0")).unwrap();
        fs::create_dir_all(module_dir.join("2.0.0")).unwrap();
        fs::write(module_dir.join("1.0.0/payload"), "old").unwrap();
        fs::write(module_dir.join("2.0.0/payload"), "new").unwrap();

        remove_module_version(&temp.0, "io.github.example.game", "1.0.0").unwrap();

        assert!(!module_dir.join("1.0.0").exists());
        assert!(module_dir.join("2.0.0/payload").exists());
    }

    #[test]
    fn refuses_path_traversal_identifiers_and_versions() {
        let temp = TestDirectory::new();
        assert!(remove_module_version(&temp.0, "../../outside", "1.0.0").is_err());
        assert!(remove_module_version(&temp.0, "io.github.example.game", "../outside").is_err());
        assert!(remove_module_version(&temp.0, "io.github.example.game", "C:\\outside").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_module_version_symlink() {
        use std::os::unix::fs::symlink;
        let temp = TestDirectory::new();
        let outside = temp.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let module_dir = temp.0.join("modules/io.github.example.game");
        fs::create_dir_all(&module_dir).unwrap();
        symlink(&outside, module_dir.join("1.0.0")).unwrap();
        assert!(remove_module_version(&temp.0, "io.github.example.game", "1.0.0").is_err());
        assert!(outside.exists());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_module_directory_symlink() {
        use std::os::unix::fs::symlink;
        let temp = TestDirectory::new();
        let outside = temp.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let modules = temp.0.join("modules");
        fs::create_dir_all(&modules).unwrap();
        symlink(&outside, modules.join("io.github.example.game")).unwrap();
        assert!(remove_module_version(&temp.0, "io.github.example.game", "1.0.0").is_err());
        assert!(outside.exists());
    }
}
