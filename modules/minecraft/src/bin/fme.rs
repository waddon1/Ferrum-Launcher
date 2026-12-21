//! Initial FME command-line entry point.
//! The CLI and Ferrum module use the same native FME manifest implementation.

#[path = "../fme.rs"]
mod fme;

use std::{env, fs, process::ExitCode};

fn usage() {
    println!("Ferrum Modpack Engine (FME)\n\nUSAGE:\n  fme --help\n  fme --version\n  fme manifest validate <ferrum-modpack.toml>");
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
