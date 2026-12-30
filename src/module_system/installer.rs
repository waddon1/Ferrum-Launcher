//! Verified, staged installation of independently packaged modules.

use crate::module_system::{
    manifest::ModuleManifest,
    release::{ArchiveFormat, ModuleRelease, current_platform},
};
use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_ARCHIVE_BYTES: usize = 512 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 50_000;
static STAGING_ID: AtomicU64 = AtomicU64::new(1);

/// Download, verify, extract and atomically publish one module version.
///
/// Existing versions are never overwritten. The release metadata must come from
/// a catalogue the user has chosen to trust; SHA-256 verifies package integrity,
/// not publisher identity.
/// Install a module using the normal freshly fetched manifest.
pub async fn install_module(release: &ModuleRelease, data_root: &Path) -> Result<PathBuf> {
    install_module_inner(release, None, None, None, data_root).await
}

/// Install only if the freshly fetched manifest is byte-for-byte equivalent to
/// the manifest shown in the user's permission review.
pub async fn install_module_reviewed(
    release: &ModuleRelease,
    reviewed_manifest: &ModuleManifest,
    data_root: &Path,
) -> Result<PathBuf> {
    install_module_inner(release, Some(reviewed_manifest), None, None, data_root).await
}

/// Install a reviewed release and report archive download bytes as they arrive.
pub async fn install_module_reviewed_with_progress(
    release: &ModuleRelease,
    reviewed_manifest: &ModuleManifest,
    data_root: &Path,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<PathBuf> {
    install_module_inner(release, Some(reviewed_manifest), Some(progress), None, data_root).await
}

/// Install a reviewed release with byte progress and cancellation scoped to this task.
pub async fn install_module_reviewed_with_progress_and_cancel(
    release: &ModuleRelease,
    reviewed_manifest: &ModuleManifest,
    data_root: &Path,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf> {
    install_module_inner(release, Some(reviewed_manifest), Some(progress), Some(cancelled), data_root).await
}

async fn install_module_inner(
    release: &ModuleRelease,
    reviewed_manifest: Option<&ModuleManifest>,
    progress: Option<&(dyn Fn(u64, u64) + Send + Sync)>,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
    data_root: &Path,
) -> Result<PathBuf> {
    release.validate()?;
    let (os, architecture) = current_platform();
    let asset = release.asset_for(os, architecture)
        .context("no package is available for this operating system and architecture")?
        .clone();

    let archive = match (progress, cancelled) {
        (Some(progress), Some(cancelled)) => crate::util::get_bytes_capped_with_progress_and_cancel(
            &asset.archive_url, MAX_ARCHIVE_BYTES, progress, cancelled,
        ).await,
        (Some(progress), None) => crate::util::get_bytes_capped_with_progress(
            &asset.archive_url, MAX_ARCHIVE_BYTES, progress,
        ).await,
        _ => crate::util::get_bytes_capped(&asset.archive_url, MAX_ARCHIVE_BYTES).await,
    }.with_context(|| format!("downloading module package for {}", release.module_id))?;
    // Publish a definitive completed-transfer value even when the server omitted
    // Content-Length, so the UI can hide Cancel before verification/extraction.
    if let Some(progress) = progress {
        let complete = archive.len() as u64;
        progress(complete, complete);
    }
    if cancelled.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
        bail!("module installation cancelled");
    }
    let digest = Sha256::digest(&archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if !digest.eq_ignore_ascii_case(&asset.sha256) {
        bail!("SHA-256 verification failed for module package");
    }

    let manifest_bytes = if reviewed_manifest.is_some() {
        crate::util::get_bytes_capped_fresh(&release.manifest_url, 1024 * 1024).await
    } else {
        crate::util::get_bytes_capped(&release.manifest_url, 1024 * 1024).await
    }.context("downloading module manifest")?;
    let manifest: ModuleManifest = serde_json::from_slice(&manifest_bytes)
        .context("module manifest is invalid JSON")?;
    manifest.validate().map_err(anyhow::Error::msg)?;
    if reviewed_manifest.is_some_and(|reviewed| reviewed != &manifest) {
        bail!("module manifest changed after permission review; review it again");
    }
    manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;
    if manifest.id != release.module_id || manifest.version != release.version {
        bail!("release metadata and module manifest identity/version do not match");
    }
    if !manifest.targets.iter().any(|target| target.os == os && target.architecture == architecture) {
        bail!("module manifest does not declare support for this platform");
    }

    let modules_root = data_root.join("modules");
    fs::create_dir_all(&modules_root)
        .with_context(|| format!("creating module directory {}", modules_root.display()))?;
    let root_metadata = fs::symlink_metadata(&modules_root)?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        bail!("module installation root must be a real directory, not a symbolic link");
    }
    let canonical_modules_root = modules_root.canonicalize()?;
    let module_root = canonical_modules_root.join(&manifest.id);
    match fs::symlink_metadata(&module_root) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            bail!("module ID path exists but is not a regular directory");
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&module_root)?;
        }
        Err(error) => return Err(error.into()),
    }
    let canonical_module_root = module_root.canonicalize()?;
    if canonical_module_root.parent() != Some(canonical_modules_root.as_path()) {
        bail!("module ID directory resolves outside the module installation root");
    }
    let destination = canonical_module_root.join(&manifest.version);
    if destination.exists() {
        bail!("module version {} {} is already installed", manifest.id, manifest.version);
    }

    let staging = canonical_module_root.join(format!(
        ".staging-{}-{}",
        std::process::id(),
        STAGING_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&staging).context("creating module staging directory")?;
    let extraction = match asset.archive_format.unwrap_or(ArchiveFormat::Zip) {
        ArchiveFormat::Zip => extract_zip(&archive, &staging),
        ArchiveFormat::TarGz => extract_tar_gz(&archive, &staging),
        ArchiveFormat::TarZst => Err(anyhow::anyhow!(
            "TAR.ZST packages are not supported by this build; publish ZIP or TAR.GZ for now"
        )),
    };
    if let Err(error) = extraction {
        let _ = fs::remove_dir_all(&staging);
        return Err(error).context("extracting module package");
    }

    let staged_manifest_path = staging.join("module.json");
    let staged_manifest: ModuleManifest = match fs::read(&staged_manifest_path)
        .context("module archive must contain module.json")
        .and_then(|bytes| serde_json::from_slice(&bytes).context("packaged module.json is invalid"))
    {
        Ok(value) => value,
        Err(error) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
    };
    if staged_manifest != manifest {
        let _ = fs::remove_dir_all(&staging);
        bail!("packaged module.json does not match the separately published manifest");
    }

    let canonical_staging = staging.canonicalize()?;
    let executable = match staging.join(&manifest.entrypoint).canonicalize() {
        Ok(path) if path.starts_with(&canonical_staging) && path.is_file() => path,
        _ => {
            let _ = fs::remove_dir_all(&staging);
            bail!("module entrypoint is missing or resolves outside the package");
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(&executable)?.permissions().mode() & 0o111 == 0 {
            let _ = fs::remove_dir_all(&staging);
            bail!("module entrypoint is not marked executable in the package");
        }
    }

    if let Err(error) = fs::rename(&staging, &destination) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error).context("publishing installed module version");
    }
    Ok(destination)
}

fn safe_archive_path(raw: &str) -> Result<PathBuf> {
    if raw.is_empty() || raw.contains('\\') || raw.contains('\0') || raw.contains(':') {
        bail!("archive contains an unsafe path");
    }
    let path = Path::new(raw);
    let mut safe = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => safe.push(part),
            Component::CurDir => {}
            _ => bail!("archive contains an absolute or traversing path: {raw}"),
        }
    }
    if safe.as_os_str().is_empty() {
        bail!("archive contains an empty path");
    }
    Ok(safe)
}

fn create_parent_dirs(root: &Path, relative: &Path) -> Result<PathBuf> {
    let destination = root.join(relative);
    let parent = destination.parent().context("archive path has no parent")?;
    fs::create_dir_all(parent)?;
    let canonical_root = root.canonicalize()?;
    let canonical_parent = parent.canonicalize()?;
    if !canonical_parent.starts_with(&canonical_root) {
        bail!("archive path resolves outside staging directory");
    }
    Ok(destination)
}

fn write_file(root: &Path, relative: &Path, reader: &mut impl Read, remaining: &mut u64) -> Result<()> {
    let destination = create_parent_dirs(root, relative)?;
    let mut output = OpenOptions::new().write(true).create_new(true).open(&destination)
        .with_context(|| format!("creating extracted file {}", relative.display()))?;
    let copied = std::io::copy(reader, &mut output)?;
    *remaining = remaining.checked_sub(copied)
        .context("module archive expands beyond the 1 GiB extraction limit")?;
    output.flush()?;
    Ok(())
}

fn extract_zip(bytes: &[u8], root: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).context("opening ZIP module package")?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        bail!("module archive contains too many entries");
    }
    let mut remaining = MAX_EXTRACTED_BYTES;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let raw_name = entry.name().context("reading ZIP entry name")?.to_owned();
        if entry.is_dir() && (raw_name == "." || raw_name == "./") {
            continue;
        }
        let relative = safe_archive_path(&raw_name)?;
        if entry.is_dir() {
            let dir = create_parent_dirs(root, &relative)?;
            fs::create_dir_all(dir)?;
            continue;
        }
        if entry.unix_mode().is_some_and(|mode| {
            let kind = mode & 0o170000;
            kind != 0 && kind != 0o100000 && kind != 0o040000
        }) {
            bail!("module ZIP contains a symbolic link or special filesystem entry");
        }
        let expected = entry.size();
        if expected > remaining {
            bail!("module archive expands beyond the 1 GiB extraction limit");
        }
        let destination = create_parent_dirs(root, &relative)?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(&destination)?;
        let mut bounded_entry = (&mut entry).take(expected.saturating_add(1));
        let copied = std::io::copy(&mut bounded_entry, &mut output)?;
        if copied != expected {
            bail!("module ZIP entry has an unexpected extracted size");
        }
        remaining = remaining.checked_sub(copied)
            .context("module archive expands beyond the extraction limit")?;
        output.flush()?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&destination, fs::Permissions::from_mode(mode & 0o777))?;
        }
    }
    Ok(())
}

fn extract_tar_gz(bytes: &[u8], root: &Path) -> Result<()> {
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = tar::Archive::new(decoder);
    let entries = archive.entries().context("reading TAR.GZ module package")?;
    let mut remaining = MAX_EXTRACTED_BYTES;
    let mut count = 0usize;
    for item in entries {
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            bail!("module archive contains too many entries");
        }
        let mut entry = item?;
        let kind = entry.header().entry_type();
        let raw = entry.path()?.to_string_lossy().into_owned();
        if kind.is_dir() && matches!(raw.as_str(), "." | "./") {
            continue;
        }
        let relative = safe_archive_path(&raw)?;
        if kind.is_dir() {
            let dir = create_parent_dirs(root, &relative)?;
            fs::create_dir_all(dir)?;
            continue;
        }
        if !kind.is_file() {
            bail!("module TAR.GZ contains a link or special filesystem entry");
        }
        let declared = entry.header().size()?;
        if declared > remaining {
            bail!("module archive expands beyond the 1 GiB extraction limit");
        }
        let destination = create_parent_dirs(root, &relative)?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(&destination)?;
        let mut bounded_entry = (&mut entry).take(declared.saturating_add(1));
        let copied = std::io::copy(&mut bounded_entry, &mut output)?;
        if copied != declared {
            bail!("module TAR entry has an unexpected extracted size");
        }
        remaining = remaining.checked_sub(copied)
            .context("module archive expands beyond the extraction limit")?;
        output.flush()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(mode) = entry.header().mode() {
                fs::set_permissions(&destination, fs::Permissions::from_mode(mode & 0o777))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_reject_traversal_and_platform_prefixes() {
        assert!(safe_archive_path("../outside").is_err());
        assert!(safe_archive_path("/etc/passwd").is_err());
        assert!(safe_archive_path(r"..\\outside").is_err());
        assert!(safe_archive_path("C:/outside").is_err());
        assert_eq!(safe_archive_path("./bin/module").unwrap(), PathBuf::from("bin/module"));
    }

    #[test]
    fn archive_paths_accept_normal_relative_files() {
        assert_eq!(safe_archive_path("module.json").unwrap(), PathBuf::from("module.json"));
        assert_eq!(safe_archive_path("bin/module").unwrap(), PathBuf::from("bin/module"));
    }
}
