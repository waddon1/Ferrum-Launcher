//! Automatic restore points for in-place modpack updates.
//!
//! Backups live outside the instance directory so they are not included in a later backup.
use crate::instance::{self, Instance};
use crate::util;
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

const KEEP_BACKUPS: usize = 5;

fn backup_dir(name: &str) -> Result<PathBuf> {
    // Reuse instance-name validation before using the name as a path component.
    let _ = Instance::dir_for(name)?;
    Ok(util::instances_dir().join(".backups").join(name))
}

fn list_paths(name: &str) -> Result<Vec<PathBuf>> {
    let dir = backup_dir(name)?;
    if !dir.exists() { return Ok(Vec::new()); }
    let mut paths = std::fs::read_dir(&dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "zip"))
        .collect::<Vec<_>>();
    paths.sort();
    Ok(paths)
}

/// Create a full ZIP restore point before a destructive update. Keeps the newest five snapshots.
pub fn create(name: &str) -> Result<PathBuf> {
    let instance_dir = Instance::dir_for(name)?;
    if !instance_dir.is_dir() { bail!("instance '{name}' does not exist"); }
    let dir = backup_dir(name)?;
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = dir.join(format!("{stamp}.zip"));
    instance::export_archive(name, &path)
        .with_context(|| format!("creating a rollback backup for '{name}'"))?;
    let mut old = list_paths(name)?;
    while old.len() > KEEP_BACKUPS {
        let expired = old.remove(0);
        std::fs::remove_file(expired)?;
    }
    Ok(path)
}

/// Restore the newest snapshot transactionally, retaining the current directory if extraction fails.
pub fn restore_latest(name: &str) -> Result<()> {
    let mut backups = list_paths(name)?;
    let archive = backups.pop().with_context(|| format!("no rollback backup exists for '{name}'"))?;
    let current = Instance::dir_for(name)?;
    if !current.is_dir() { bail!("instance '{name}' does not exist"); }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let staged_name = format!("restore-stage-{nonce}");
    let old_name = format!("restore-old-{nonce}");
    let staged = Instance::dir_for(&staged_name)?;
    let old = Instance::dir_for(&old_name)?;

    let mut restored = Instance::import_archive(&archive, Some(&staged_name))?;
    std::fs::rename(&current, &old).context("could not move the current instance aside")?;
    if let Err(error) = std::fs::rename(&staged, &current) {
        let _ = std::fs::rename(&old, &current);
        let _ = std::fs::remove_dir_all(&staged);
        return Err(error).context("could not install the restored instance; the current instance was put back");
    }
    restored.name = name.to_string();
    if let Err(error) = restored.save() {
        let failed = current.with_extension("restore-failed");
        let _ = std::fs::rename(&current, &failed);
        let _ = std::fs::rename(&old, &current);
        let _ = std::fs::remove_dir_all(failed);
        return Err(error).context("could not save restored instance metadata; the previous instance was put back");
    }
    std::fs::remove_dir_all(old).context("restored successfully, but could not remove the previous instance directory")?;
    Ok(())
}

/// List available restore points for diagnostics and UI.
pub fn list(name: &str) -> Result<Vec<PathBuf>> { list_paths(name) }

