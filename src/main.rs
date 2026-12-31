#![deny(unsafe_code)]

mod args;
#[path = "aurora.rs"]
mod aurora;
mod backup;
mod auth;
mod events;
mod instance;
pub mod installation_registry;
mod java;
mod launch;
mod loaders;
mod modrinth;
mod mods;
mod packwiz;
mod mojang;
mod nexus;
mod nexus_download;
#[allow(dead_code)]
pub mod module_system;
mod sandbox;
mod secrets;
mod settings;
mod storage;
mod util;
mod updater;

use anyhow::Result;
use clap::{Parser, Subcommand};
use instance::Instance;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "waddon1-launcher",
    version,
    about = "Ferrum Launcher — cross-platform Minecraft launcher and mod manager"
)]
struct Cli {
    /// Omit to open the graphical launcher
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Search Modrinth for modpacks
    Search {
        query: String,
        #[arg(short, long, default_value_t = 10)]
        limit: u32,
    },
    /// Install a modpack from a Modrinth slug/URL or a local .mrpack file
    Install {
        source: String,
        /// Instance name (defaults to the pack's name)
        #[arg(short, long)]
        name: Option<String>,
        /// Specific pack version id or version number (defaults to latest)
        #[arg(long)]
        version: Option<String>,
    },
    /// Show or change one modpack's Java path, memory and arguments
    Config {
        instance: String,
        /// Path to a java binary ("" = managed runtime)
        #[arg(long)]
        java: Option<String>,
        /// Max heap, e.g. 6G ("" = global default)
        #[arg(long)]
        memory: Option<String>,
        /// Initial heap, e.g. 2G ("" = unset)
        #[arg(long)]
        min_memory: Option<String>,
        /// Extra JVM arguments, e.g. "-XX:+UseG1GC -Dfoo=bar"
        #[arg(long, allow_hyphen_values = true)]
        jvm_args: Option<String>,
        /// Extra game arguments
        #[arg(long, allow_hyphen_values = true)]
        game_args: Option<String>,
        /// Reset everything to defaults first
        #[arg(long)]
        reset: bool,
    },
    /// List the featured modpacks
    Featured,
    /// Check for modpack updates, or update one instance
    Update {
        /// Instance to update; omit to just list available updates
        instance: Option<String>,
    },
    /// List installed instances
    List,
    /// Sign in with a Microsoft account (device-code flow)
    Login,
    /// Forget the saved Microsoft account
    Logout,
    /// Show the signed-in Microsoft account
    Whoami,
    /// Connect to Ferrum's registered Nexus Mods application using SSO
    NexusSsoLogin,
    /// Experimental OAuth 2.0 + PKCE prototype (not registered-app SSO)
    NexusLogin,
    /// Disconnect the saved Nexus Mods account
    NexusLogout,
    /// Show Nexus Mods connection status
    NexusWhoami,
    /// Store and validate a Nexus personal API key (application-review build only)
    #[cfg(feature = "nexus-testing-personal-api-key")]
    NexusSetApiKey,
    /// List files for a Nexus mod using the connected account
    NexusModFiles {
        #[arg(long, default_value = "masseffectlegendaryedition")]
        game_domain: String,
        #[arg(long, default_value_t = 2009)]
        mod_id: u64,
    },
    /// Launch an instance
    Launch {
        instance: String,
        /// Skip Microsoft login and play offline (cannot join online-mode servers)
        #[arg(long)]
        offline: bool,
        /// Player name, offline mode only
        #[arg(short, long, default_value = "Player")]
        username: String,
        /// Max heap for this run, e.g. 4G or 6144M (default: the pack's setting, else 4G)
        #[arg(short, long)]
        memory: Option<String>,
        /// Use this Java binary instead of the managed runtime
        #[arg(long)]
        java: Option<PathBuf>,
        /// Print the command instead of running it
        #[arg(long)]
        dry_run: bool,
        /// Run the game in a bubblewrap sandbox (experimental)
        #[arg(long)]
        sandbox: bool,
    },
    /// Delete an instance (shared libraries/assets are kept)
    Remove { instance: String },
    /// Initialise a Packwiz-compatible modpack project
    PackwizInit {
        name: String,
        minecraft: String,
        #[arg(long)]
        loader: Option<String>,
        #[arg(long)]
        loader_version: Option<String>,
        #[arg(long)]
        author: Option<String>,
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Rebuild the Packwiz index after editing local project files
    PackwizRefresh {
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Verify Packwiz project metadata and file hashes
    PackwizValidate {
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Restore an instance to the newest automatic pre-update backup
    Rollback { instance: String },
    /// Export an instance to a portable ZIP archive
    Export {
        instance: String,
        destination: PathBuf,
    },
    /// Import an instance from a ZIP archive
    Import {
        archive: PathBuf,
        #[arg(short, long)]
        name: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        None => {
            aurora::run();
            Ok(())
        }
        Some(cmd) => {
            let rt = tokio::runtime::Runtime::new().expect("failed to start async runtime");
            rt.block_on(run(cmd))
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn run(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Search { query, limit } => modrinth::search(&query, limit).await,
        Cmd::Install {
            source,
            name,
            version,
        } => {
            let n = modrinth::install(&source, name, version).await?;
            println!("\nDone. Launch with: ferrum-launcher launch \"{n}\"");
            Ok(())
        }
        Cmd::Config {
            instance,
            java,
            memory,
            min_memory,
            jvm_args,
            game_args,
            reset,
        } => {
            let mut inst = Instance::load(&instance)?;
            let mem = |s: &str, what: &str| -> Result<Option<u32>> {
                if s.trim().is_empty() {
                    return Ok(None);
                }
                args::parse_mem_mb(s)
                    .map(Some)
                    .ok_or_else(|| anyhow::anyhow!("invalid {what} '{s}' (use e.g. 4G or 4096M)"))
            };
            if reset {
                inst.launch = Default::default();
            }
            if let Some(j) = java {
                inst.launch.java_path = j;
            }
            if let Some(m) = memory {
                inst.launch.memory_mb = mem(&m, "memory")?;
            }
            if let Some(m) = min_memory {
                inst.launch.min_memory_mb = mem(&m, "initial memory")?;
            }
            if let Some(a) = jvm_args {
                args::split_args(&a)?;
                inst.launch.jvm_args = a;
            }
            if let Some(a) = game_args {
                args::split_args(&a)?;
                inst.launch.game_args = a;
            }
            inst.save()?;
            let l = &inst.launch;
            let show = |v: &str| {
                if v.is_empty() {
                    "(default)".to_string()
                } else {
                    v.to_string()
                }
            };
            println!("Settings for '{}':", inst.name);
            println!("  java:        {}", show(&l.java_path));
            println!(
                "  max memory:  {}",
                l.memory_mb
                    .map_or("(default)".into(), |m| format!("{m} MB"))
            );
            println!(
                "  min memory:  {}",
                l.min_memory_mb
                    .map_or("(default)".into(), |m| format!("{m} MB"))
            );
            println!("  jvm args:    {}", show(&l.jvm_args));
            println!("  game args:   {}", show(&l.game_args));
            Ok(())
        }
        Cmd::Featured => {
            for f in modrinth::load_featured(false).await {
                let v = &f.versions[f.default];
                println!(
                    "{}  ({} downloads)\n  latest usable: {}  MC {}  {}\n  waddon1-launcher install {}\n",
                    f.title,
                    f.downloads,
                    v.number,
                    v.mc.join("/"),
                    v.loaders.join("/"),
                    f.slug
                );
            }
            Ok(())
        }
        Cmd::Update {
            instance: Some(name),
        } => {
            println!("{}", modrinth::update(&name).await?);
            Ok(())
        }
        Cmd::Update { instance: None } => {
            let (updates, failed) = modrinth::check_all().await;
            if failed > 0 {
                eprintln!("Could not check {failed} modpack(s).");
            } else if updates.is_empty() {
                println!("All modpacks are up to date.");
            }
            for u in updates {
                println!(
                    "{}: {} -> {}\n  waddon1-launcher update \"{}\"",
                    u.instance, u.current, u.version_number, u.instance
                );
            }
            Ok(())
        }
        Cmd::List => {
            let list = Instance::list()?;
            if list.is_empty() {
                println!("No instances yet. Try: waddon1-launcher search <query>");
            }
            for i in list {
                println!(
                    "{}  -  {} {}  (MC {}, {}{})",
                    i.name,
                    i.pack_name,
                    i.pack_version,
                    i.mc_version,
                    i.loader,
                    i.loader_version.map_or_default(|v| format!(" {v}"))
                );
            }
            Ok(())
        }
        Cmd::Login => {
            let a = auth::login().await?;
            println!("Signed in as {} ({})", a.username, a.uuid);
            Ok(())
        }
        Cmd::Logout => {
            println!(
                "{}",
                if auth::logout()? {
                    "Signed out."
                } else {
                    "Not signed in."
                }
            );
            Ok(())
        }
        Cmd::Whoami => {
            match auth::load()? {
                Some(a) => println!("{} ({})", a.username, a.uuid),
                None => println!("Not signed in. Run: waddon1-launcher login"),
            }
            Ok(())
        }
        Cmd::NexusSsoLogin => {
            let identity = nexus::login_sso().await?;
            println!("Connected to Nexus Mods as {}.", identity.username);
            Ok(())
        }
        Cmd::NexusLogin => {
            let tokens = nexus::login().await?;
            println!("Connected to Nexus Mods (token type: {}).", if tokens.token_type.is_empty() { "unspecified" } else { &tokens.token_type });
            Ok(())
        }
        Cmd::NexusLogout => {
            nexus::logout()?;
            println!("Nexus Mods connection removed.");
            Ok(())
        }
        Cmd::NexusWhoami => {
            match nexus::whoami().await? {
                Some(username) => println!("Connected to Nexus Mods as {username}."),
                None => println!("Not connected to Nexus Mods."),
            }
            Ok(())
        }
        Cmd::NexusModFiles { game_domain, mod_id } => {
            let files = nexus::mod_files(&game_domain, mod_id).await?;
            println!("{}", serde_json::to_string_pretty(&files)?);
            Ok(())
        }
        #[cfg(feature = "nexus-testing-personal-api-key")]
        Cmd::NexusSetApiKey => {
            let identity = nexus::set_test_api_key().await?;
            println!("Validated and stored the Nexus application-review API key for {}.", identity.username);
            Ok(())
        }
        Cmd::Launch {
            instance,
            offline,
            username,
            memory,
            java,
            dry_run,
            sandbox,
        } => {
            let inst = Instance::load(&instance)?;
            launch::run(
                &inst,
                launch::Opts {
                    offline,
                    username,
                    memory,
                    default_memory: "4G".into(),
                    java,
                    dry_run,
                    sandbox,
                },
            )
            .await
        }
        Cmd::Remove { instance } => {
            std::fs::remove_dir_all(Instance::dir_for(&instance)?)?;
            println!("Removed {instance}");
            Ok(())
        }
        Cmd::PackwizInit {
            name,
            minecraft,
            loader,
            loader_version,
            author,
            dir,
        } => {
            let selected_loader = match (loader.as_deref(), loader_version.as_deref()) {
                (Some(kind), Some(version)) => Some((kind, version)),
                (None, None) => None,
                _ => anyhow::bail!("--loader and --loader-version must be supplied together"),
            };
            packwiz::init(&dir, &name, &minecraft, selected_loader, author.as_deref())?;
            println!("Created Packwiz project in {}", dir.display());
            Ok(())
        }
        Cmd::PackwizRefresh { dir } => {
            let count = packwiz::refresh(&dir)?;
            println!("Refreshed Packwiz index: {count} file(s)");
            Ok(())
        }
        Cmd::PackwizValidate { dir } => {
            let count = packwiz::validate(&dir)?;
            println!("Packwiz project valid: {count} file(s)");
            Ok(())
        }
        Cmd::Rollback { instance } => {
            backup::restore_latest(&instance)?;
            println!("Restored '{instance}' from its latest pre-update backup.");
            Ok(())
        }
        Cmd::Export { instance, destination } => {
            instance::export_archive(&instance, &destination)?;
            println!("Exported {instance} to {}", destination.display());
            Ok(())
        }
        Cmd::Import { archive, name } => {
            let imported = instance::import_archive(&archive, name.as_deref())?;
            println!("Imported instance '{}'", imported.name);
            Ok(())
        }
    }
}
