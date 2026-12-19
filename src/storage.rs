use anyhow::{Context, Result, bail};
use std::path::Path;

/// Copy a file using filesystem copy-on-write when the platform supports it.
///
/// On Linux, GNU coreutils' --reflink=auto asks Btrfs (and other reflink-capable
/// filesystems) to share extents and transparently falls back to a normal copy.
/// Windows keeps the existing standard-library copy path.
pub fn copy_file(source: &Path, target: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;

        match Command::new("cp")
            .arg("--reflink=auto")
            .arg("--preserve=mode,timestamps")
            .arg("--")
            .arg(source)
            .arg(target)
            .status()
        {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => bail!("copy utility exited with status {status}"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::copy(source, target)
                    .with_context(|| format!("copying '{}' without reflink support", source.display()))?;
                Ok(())
            }
            Err(error) => Err(error).with_context(|| format!("starting copy of '{}'", source.display())),
        }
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
