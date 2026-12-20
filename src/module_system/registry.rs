//! Discovery of locally installed, versioned game modules.

use crate::module_system::manifest::ModuleManifest;
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// One validated module version installed on this machine.
#[derive(Clone, Debug)]
pub struct InstalledModule {
    pub manifest: ModuleManifest,
    /// Canonical directory containing this version's manifest and executable.
    pub install_dir: PathBuf,
    /// Canonical executable path, verified to remain inside `install_dir`.
    pub executable: PathBuf,
}

/// A module directory that could not be loaded. Discovery continues so one
/// broken installation does not hide every other installed module.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveryIssue {
    pub path: PathBuf,
    pub message: String,
}

/// Result of scanning the local module installation directory.
#[derive(Clone, Debug, Default)]
pub struct DiscoveryReport {
    pub modules: Vec<InstalledModule>,
    pub issues: Vec<DiscoveryIssue>,
}

impl DiscoveryReport {
    pub fn is_clean(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Locate installed modules beneath Ferrum's existing data root.
///
/// Layout:
/// `<data-root>/modules/<module-id>/<version>/module.json`
pub fn discover_installed_modules(data_root: &Path) -> Result<DiscoveryReport> {
    let modules_root = data_root.join("modules");
    let modules_metadata = match fs::symlink_metadata(&modules_root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(DiscoveryReport::default());
        }
        Err(error) => return Err(error).context("failed to inspect module directory"),
    };
    if modules_metadata.file_type().is_symlink() || !modules_metadata.is_dir() {
        bail!("module installation root must be a real directory, not a symbolic link");
    }
    let canonical_modules_root = modules_root.canonicalize().with_context(|| {
        format!(
            "failed to resolve module directory {}",
            modules_root.display()
        )
    })?;

    let mut report = DiscoveryReport::default();
    let mut module_dirs = sorted_directories(&canonical_modules_root)?;
    for module_dir in module_dirs.drain(..) {
        let module_id = match module_dir.file_name().and_then(|name| name.to_str()) {
            Some(id) => id.to_owned(),
            None => {
                report.issues.push(issue(
                    &module_dir,
                    "module directory name is not valid UTF-8",
                ));
                continue;
            }
        };

        let mut version_dirs = match sorted_directories(&module_dir) {
            Ok(dirs) => dirs,
            Err(error) => {
                report.issues.push(issue(
                    &module_dir,
                    &format!("cannot scan versions: {error:#}"),
                ));
                continue;
            }
        };

        for version_dir in version_dirs.drain(..) {
            match load_installed_version(&canonical_modules_root, &module_id, &version_dir) {
                Ok(module) => report.modules.push(module),
                Err(error) => report
                    .issues
                    .push(issue(&version_dir, &format!("{error:#}"))),
            }
        }
    }

    report.modules.sort_by(|a, b| {
        a.manifest
            .id
            .cmp(&b.manifest.id)
            .then_with(|| a.manifest.version.cmp(&b.manifest.version))
    });
    report.issues.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(report)
}

fn sorted_directories(parent: &Path) -> Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for entry in
        fs::read_dir(parent).with_context(|| format!("failed to read {}", parent.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn load_installed_version(
    modules_root: &Path,
    expected_id: &str,
    version_dir: &Path,
) -> Result<InstalledModule> {
    let install_dir = version_dir
        .canonicalize()
        .with_context(|| format!("cannot resolve install directory {}", version_dir.display()))?;
    if !install_dir.starts_with(modules_root) {
        bail!("module version directory resolves outside the modules directory");
    }

    let manifest_path = install_dir.join("module.json");
    let manifest_metadata = fs::symlink_metadata(&manifest_path)
        .with_context(|| format!("cannot inspect {}", manifest_path.display()))?;
    if manifest_metadata.file_type().is_symlink() || !manifest_metadata.is_file() {
        bail!("module manifest must be a regular file, not a symbolic link");
    }
    if manifest_metadata.len() > 1024 * 1024 {
        bail!("module manifest exceeds the 1 MiB limit");
    }
    let manifest_text = fs::read_to_string(&manifest_path)
        .with_context(|| format!("cannot read {}", manifest_path.display()))?;
    let manifest: ModuleManifest = serde_json::from_str(&manifest_text)
        .with_context(|| format!("invalid module manifest {}", manifest_path.display()))?;
    manifest.validate().map_err(anyhow::Error::msg)?;

    if manifest.id != expected_id {
        bail!(
            "manifest id '{}' does not match its installation directory '{}'",
            manifest.id,
            expected_id
        );
    }
    let directory_version = version_dir
        .file_name()
        .and_then(|name| name.to_str())
        .context("version directory name is not valid UTF-8")?;
    if manifest.version != directory_version {
        bail!(
            "manifest version '{}' does not match its installation directory '{}'",
            manifest.version,
            directory_version
        );
    }

    let executable = install_dir
        .join(&manifest.entrypoint)
        .canonicalize()
        .with_context(|| format!("module entrypoint '{}' does not exist", manifest.entrypoint))?;
    if !executable.starts_with(&install_dir) {
        bail!("module entrypoint resolves outside its installation directory");
    }
    if !executable.is_file() {
        bail!("module entrypoint is not a regular file");
    }

    Ok(InstalledModule {
        manifest,
        install_dir,
        executable,
    })
}

fn issue(path: &Path, message: &str) -> DiscoveryIssue {
    DiscoveryIssue {
        path: path.to_path_buf(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_system::manifest::{
        Architecture, CoreCompatibility, OperatingSystem, PlatformTarget,
    };
    use crate::module_system::protocol::ProtocolRange;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ferrum-module-registry-{}-{nonce}",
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

    fn fixture() -> ModuleManifest {
        ModuleManifest {
            schema_version: 1,
            id: "io.github.example.minecraft".into(),
            name: "Minecraft".into(),
            version: "0.1.0".into(),
            description: "Test module".into(),
            protocol: ProtocolRange {
                major: 1,
                min_minor: 0,
                max_minor: 0,
            },
            core_compatibility: CoreCompatibility {
                minimum_version: "1.0.0".into(),
                maximum_version: None,
            },
            targets: vec![PlatformTarget {
                os: OperatingSystem::Linux,
                architecture: Architecture::X86_64,
            }],
            entrypoint: "bin/minecraft-module".into(),
            permissions: Vec::new(),
            game_ids: vec!["example-game".into()],
            rpc_permissions: Vec::new(),
        }
    }

    fn install(root: &Path, manifest: &ModuleManifest) {
        let version_dir = root
            .join("modules")
            .join(&manifest.id)
            .join(&manifest.version);
        fs::create_dir_all(version_dir.join("bin")).unwrap();
        fs::write(version_dir.join("bin/minecraft-module"), b"test executable").unwrap();
        fs::write(
            version_dir.join("module.json"),
            serde_json::to_vec(manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn discovers_valid_installed_module() {
        let temp = TestDirectory::new();
        let manifest = fixture();
        install(&temp.0, &manifest);

        let report = discover_installed_modules(&temp.0).unwrap();
        assert!(report.issues.is_empty());
        assert_eq!(report.modules.len(), 1);
        assert_eq!(report.modules[0].manifest, manifest);
        assert!(report.modules[0].executable.is_file());
    }

    #[test]
    fn missing_modules_directory_is_an_empty_installation() {
        let temp = TestDirectory::new();
        let report = discover_installed_modules(&temp.0).unwrap();
        assert!(report.modules.is_empty());
        assert!(report.issues.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_modules_root_symlink() {
        use std::os::unix::fs::symlink;
        let temp = TestDirectory::new();
        let outside = temp.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, temp.0.join("modules")).unwrap();
        assert!(discover_installed_modules(&temp.0).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_manifest_symlink() {
        use std::os::unix::fs::symlink;
        let temp = TestDirectory::new();
        let manifest = fixture();
        let version_dir = temp
            .0
            .join("modules")
            .join(&manifest.id)
            .join(&manifest.version);
        fs::create_dir_all(version_dir.join("bin")).unwrap();
        fs::write(version_dir.join("bin/minecraft-module"), b"test executable").unwrap();
        let outside = temp.0.join("outside-manifest.json");
        fs::write(&outside, serde_json::to_vec(&manifest).unwrap()).unwrap();
        symlink(outside, version_dir.join("module.json")).unwrap();
        let report = discover_installed_modules(&temp.0).unwrap();
        assert!(report.modules.is_empty());
        assert_eq!(report.issues.len(), 1);
    }

    #[test]
    fn invalid_module_does_not_hide_valid_modules() {
        let temp = TestDirectory::new();
        let valid = fixture();
        install(&temp.0, &valid);
        let invalid_dir = temp.0.join("modules/io.github.example.broken/1.0.0");
        fs::create_dir_all(&invalid_dir).unwrap();
        fs::write(invalid_dir.join("module.json"), "{not json").unwrap();

        let report = discover_installed_modules(&temp.0).unwrap();
        assert_eq!(report.modules.len(), 1);
        assert_eq!(report.issues.len(), 1);
    }

    #[test]
    fn rejects_manifest_identity_mismatch() {
        let temp = TestDirectory::new();
        let mut manifest = fixture();
        manifest.id = "io.github.example.other".into();
        let version_dir = temp
            .0
            .join("modules/io.github.example.minecraft")
            .join(&manifest.version);
        fs::create_dir_all(version_dir.join("bin")).unwrap();
        fs::write(version_dir.join("bin/minecraft-module"), b"test executable").unwrap();
        fs::write(
            version_dir.join("module.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();

        let report = discover_installed_modules(&temp.0).unwrap();
        assert!(report.modules.is_empty());
        assert_eq!(report.issues.len(), 1);
    }
}
