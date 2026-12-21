//! Initial FME command-line entry point.
//! The CLI and Ferrum module use the same native FME manifest implementation.

#[path = "../fme.rs"]
mod fme;
#[path = "../fme_resolver.rs"]
mod fme_resolver;

use std::{env, fs, process::ExitCode};

fn usage() {
    println!("Ferrum Modpack Engine (FME)\n\nUSAGE:\n  fme --help\n  fme --version\n  fme manifest validate <ferrum-modpack.toml>\n  fme lock validate <ferrum-modpack.toml> <ferrum-modpack.lock>\n  fme lock verify <ferrum-modpack.toml> <ferrum-modpack.lock> <instance-directory>\\n  fme install <ferrum-modpack.toml> <instance-directory>");
}

fn run() -> Result<(), String> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => { usage(); Ok(()) }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("fme {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [group, command, path] if group == "manifest" && command == "validate" => {
            let contents = fs::read_to_string(path)
                .map_err(|error| format!("could not read {path}: {error}"))?;
            match fme::Manifest::parse(&contents) {
                Ok(manifest) => {
                    println!("Valid FME manifest");
                    println!("  Pack: {} ({})", manifest.pack.name, manifest.pack.id);
                    println!("  Version: {}", manifest.pack.version);
                    println!("  Minecraft: {}", manifest.minecraft.version);
                    println!("  Loader: {:?}", manifest.minecraft.loader);
                    println!("  Mod dependencies: {}", manifest.mods.len());
                    Ok(())
                }
                Err(issues) => {
                    for issue in issues {
                        eprintln!("{}: {}", issue.field, issue.message);
                    }
                    Err("manifest validation failed".into())
                }
            }
        }
        [command, manifest_path, instance_path] if command == "install" => {
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not read {manifest_path}: {error}"))?;
            let manifest_text = std::str::from_utf8(&manifest_bytes)
                .map_err(|error| format!("manifest is not UTF-8: {error}"))?;
            let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\\n")
            })?;
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start async runtime: {error}"))?;
            let resolution = runtime.block_on(fme_resolver::resolve_manifest(&manifest))
                .map_err(|error| error.to_string())?;
            if !resolution.notices.is_empty() {
                for notice in &resolution.notices {
                    eprintln!("dependency notice: {} ({:?})", notice.kind, notice.project_id);
                }
                if resolution.notices.iter().any(|notice| notice.kind == "required_not_pinned") {
                    return Err("required dependencies must be pinned in the manifest before installation".into());
                }
            }
            println!("Downloading {} resolved mod files (up to 4 concurrently)...", resolution.artifacts.len());
            let lock = runtime.block_on(fme_resolver::download_and_lock(
                &manifest, &manifest_bytes, &resolution, std::path::Path::new(instance_path)
            )).map_err(|error| error.to_string())?;
            println!("FME installation completed");
            println!("  Verified files: {}", lock.entries.len());
            println!("  Lockfile: {}", std::path::Path::new(instance_path).join(fme::LOCK_FILE).display());
            Ok(())
        }
        [group, command, manifest_path, lock_path]
            if group == "lock" && command == "validate" =>
        {
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not read {manifest_path}: {error}"))?;
            let manifest_text = std::str::from_utf8(&manifest_bytes)
                .map_err(|error| format!("manifest is not UTF-8: {error}"))?;
            let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let lock_text = fs::read_to_string(lock_path)
                .map_err(|error| format!("could not read {lock_path}: {error}"))?;
            let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let issues = lock.validate_against(&manifest, &manifest_bytes);
            if issues.is_empty() {
                println!("Valid FME lockfile");
                println!("  Pack: {} ({})", manifest.pack.name, manifest.pack.id);
                println!("  Locked files: {}", lock.entries.len());
                println!("  Manifest SHA-256: {}", lock.manifest_sha256);
                Ok(())
            } else {
                for issue in issues {
                    eprintln!("{}: {}", issue.field, issue.message);
                }
                Err("lockfile validation failed".into())
            }
        }
        [group, command, manifest_path, lock_path, instance_path]
            if group == "lock" && command == "verify" =>
        {
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|error| format!("could not read {manifest_path}: {error}"))?;
            let manifest_text = std::str::from_utf8(&manifest_bytes)
                .map_err(|error| format!("manifest is not UTF-8: {error}"))?;
            let manifest = fme::Manifest::parse(manifest_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let lock_text = fs::read_to_string(lock_path)
                .map_err(|error| format!("could not read {lock_path}: {error}"))?;
            let lock = fme::Lockfile::parse(&lock_text).map_err(|issues| {
                issues.into_iter().map(|item| format!("{}: {}", item.field, item.message))
                    .collect::<Vec<_>>().join("\n")
            })?;
            let mut issues = lock.validate_against(&manifest, &manifest_bytes);
            if issues.is_empty() {
                issues.extend(lock.verify_files(std::path::Path::new(instance_path)));
            }
            if issues.is_empty() {
                println!("FME lockfile and installed files verified");
                println!("  Verified files: {}", lock.entries.len());
                Ok(())
            } else {
                for issue in issues {
                    eprintln!("{}: {}", issue.field, issue.message);
                }
                Err("FME lock verification failed".into())
            }
        }
        _ => {
            usage();
            Err("unknown or incomplete command".into())
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("fme: {message}");
            ExitCode::FAILURE
        }
    }
}
