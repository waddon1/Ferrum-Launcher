use anyhow::{Context, Result};
use std::path::Path;

/// Copy a regular file, using filesystem copy-on-write when supported.
/// Unsupported filesystems transparently use an ordinary byte-for-byte copy.
pub fn copy_file(source: &Path, target: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        reflink_copy::reflink_or_copy(source, target)
            .with_context(|| format!("copying '{}' (reflink preferred)", source.display()))?;
        // Match std::fs::copy's permission-preservation behaviour explicitly.
        let permissions = std::fs::metadata(source)
            .with_context(|| format!("reading permissions for '{}'", source.display()))?
            .permissions();
        std::fs::set_permissions(target, permissions)
            .with_context(|| format!("preserving permissions for '{}'", target.display()))?;
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    {
        std::fs::copy(source, target)
            .with_context(|| format!("copying '{}'", source.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_file_contents() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("waddon1-storage-test-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.bin");
        let target = dir.join("target.bin");
        std::fs::write(&source, b"reflink-safe copy test").unwrap();

        copy_file(&source, &target).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"reflink-safe copy test");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
