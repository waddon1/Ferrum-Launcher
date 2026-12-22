use crate::instance::Instance;
use crate::sandbox::{self, SandboxEnv};
use crate::{args, auth, events, java, mojang, util};
use anyhow::{Context, Result, bail};
use md5::{Digest, Md5};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Opts {
    /// Skip Microsoft login and play with a local-only name.
    pub offline: bool,
    pub username: String,
    /// Explicit max memory for this run (e.g. "6G"); beats the pack's and the global setting.
    pub memory: Option<String>,
    /// Global default max memory (used when neither the run nor the pack sets one).
    pub default_memory: String,
    pub java: Option<PathBuf>,
    pub dry_run: bool,
    /// Run the game inside a bubblewrap sandbox (experimental).
    pub sandbox: bool,
}

/// Offline-mode UUID, identical to Java's UUID.nameUUIDFromBytes("OfflinePlayer:<name>").
fn offline_uuid(name: &str) -> String {
    let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    h[6] = (h[6] & 0x0f) | 0x30;
    h[8] = (h[8] & 0x3f) | 0x80;
    crate::util::hex(h)
}

pub async fn run(inst: &Instance, o: Opts) -> Result<()> {
    // Authenticate first so a bad login fails before any big downloads.
    let (name, uuid, token, user_type) = if o.offline {
        (
            o.username.clone(),
            offline_uuid(&o.username),
            "0".to_string(),
            "legacy",
        )
    } else if let Some(session) = crate::module_system::minecraft_client::launch_session(&util::root()).await? {
        let username = session["username"].as_str().context("Minecraft module returned no account username")?.to_owned();
        let uuid = session["uuid"].as_str().context("Minecraft module returned no account UUID")?.to_owned();
        let token = session["access_token"].as_str().context("Minecraft module returned no launch token")?.to_owned();
        (username, uuid, token, "msa")
    } else {
        // Compatibility for installations that have not installed/enabled the Minecraft module yet.
        let a = auth::session().await?;
        (a.username, a.uuid, a.mc_token, "msa")
    };

    let game_dir = inst.game_dir();
    std::fs::create_dir_all(&game_dir)?;
    inst.import_module_files()?;
    let p = mojang::prepare(&inst.version_id).await?;
    // Native libraries get their own folder per instance, next to (not inside) the game folder, so that
    // a sandboxed game can write them without touching anything shared between instances.
    let natives_dir = game_dir
        .parent()
        .map_or_else(|| game_dir.join("natives"), |d| d.join("natives"));
    std::fs::create_dir_all(&natives_dir)?;
    // Java: --java flag, then this pack's setting, then the managed runtime for this Minecraft version.
    let pack_java = inst.launch.java_path.trim();
    let java_override = o
        .java
        .clone()
        .or_else(|| (!pack_java.is_empty()).then(|| PathBuf::from(pack_java)));
    if let Some(p) = &java_override
        && !p.is_file()
    {
        bail!(
            "the Java path set for this modpack does not exist: {}",
            p.display()
        );
    }
    let java = java::resolve(p.java_major, java_override).await?;

    let classpath = p
        .classpath
        .iter()
        .map(|x| x.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(if cfg!(target_os = "windows") { ";" } else { ":" });
    let lib_dir = util::shared().join("libraries");

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", name.clone());
    vars.insert("auth_uuid", uuid);
    vars.insert("auth_access_token", token);
    vars.insert("auth_session", "0".into());
    vars.insert("auth_xuid", "0".into());
    vars.insert("clientid", "0".into());
    vars.insert("user_type", user_type.into());
    vars.insert("user_properties", "{}".into());
    vars.insert("version_name", inst.version_id.clone());
    vars.insert("version_type", "waddon1-launcher".into());
    vars.insert("game_directory", game_dir.to_string_lossy().into_owned());
    vars.insert("assets_root", p.assets_root.to_string_lossy().into_owned());
    vars.insert("assets_index_name", p.assets_id.clone());
    vars.insert(
        "natives_directory",
        natives_dir.to_string_lossy().into_owned(),
    );
    vars.insert("launcher_name", "Waddon1's Modpack Launcher".into());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    vars.insert("classpath", classpath.clone());
    vars.insert("classpath_separator", if cfg!(target_os = "windows") { ";".into() } else { ":".into() });
    vars.insert("library_directory", lib_dir.to_string_lossy().into_owned());

    let v = &p.version;
    let Some(main_class) = v.main_class.clone() else {
        bail!("version has no mainClass");
    };

    // Memory: explicit flag > this pack's setting > global default.
    let max_mb = match o.memory.as_deref() {
        Some(m) => args::parse_mem_mb(m)
            .with_context(|| format!("invalid memory value '{m}' (use e.g. 4G or 4096M)"))?,
        None => inst
            .launch
            .memory_mb
            .or_else(|| args::parse_mem_mb(&o.default_memory))
            .unwrap_or(4096),
    };
    let mut jvm: Vec<String> = vec![format!("-Xmx{max_mb}M")];
    if let Some(min) = inst.launch.min_memory_mb {
        if min <= max_mb {
            jvm.push(format!("-Xms{min}M"));
        } else {
            events::say(format!(
                "Ignoring the initial heap ({min} MB): it is larger than the max heap ({max_mb} MB)."
            ));
        }
    }
    let mut declared = v
        .arguments
        .as_ref()
        .map_or_default(|a| mojang::expand_args(&a.jvm, &vars));
    if !declared
        .iter()
        .any(|a| a.starts_with("-Djava.library.path"))
    {
        declared.insert(0, format!("-Djava.library.path={}", natives_dir.display()));
    }
    if !declared.iter().any(|a| a == "-cp" || a == "-classpath") {
        declared.push("-cp".into());
        declared.push(classpath);
    }
    // Forge/NeoForge name the client jar via ${version_name}.jar, but a loader profile reuses the
    // vanilla jar (versions/<mc>/<mc>.jar). Make sure the bootstrap ignores that file name too.
    let jar_name = format!("{}.jar", v.jar_id);
    for a in &mut declared {
        if a.starts_with("-DignoreList=") && !a.split(['=', ',']).any(|x| x == jar_name) {
            a.push(',');
            a.push_str(&jar_name);
        }
    }
    jvm.extend(declared);
    // This pack's own JVM arguments go last so they can override anything above (e.g. -Xmx, GC flags).
    jvm.extend(args::split_args(&inst.launch.jvm_args).context("this modpack's JVM arguments")?);

    let mut game: Vec<String> = v
        .arguments
        .as_ref()
        .map_or_default(|a| mojang::expand_args(&a.game, &vars));
    game.extend(args::split_args(&inst.launch.game_args).context("this modpack's game arguments")?);

    if o.dry_run {
        // Never print the access token.
        let redact = |s: &str| {
            let t = vars["auth_access_token"].as_str();
            if t.len() > 1 {
                s.replace(t, "<token>")
            } else {
                s.to_string()
            }
        };
        let prefix = if o.sandbox {
            format!(
                "bwrap {} ",
                sandbox::bwrap_args(&SandboxEnv::detect(&game_dir, &natives_dir)).join(" ")
            )
        } else {
            String::new()
        };
        println!(
            "{}",
            redact(&format!(
                "{prefix}{} {} {} {}",
                java.display(),
                jvm.join(" "),
                main_class,
                game.join(" ")
            ))
        );
        return Ok(());
    }

    events::say(format!("Launching {} as {name} ...", inst.name));
    #[cfg(target_os = "windows")]
    if o.sandbox { bail!("The bubblewrap sandbox is only available on Linux."); }
    #[cfg(not(target_os = "windows"))]
    let mut cmd = if o.sandbox {
        let has_bwrap = std::process::Command::new("bwrap")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !has_bwrap {
            bail!(
                "sandbox is enabled but bubblewrap (bwrap) is not installed or cannot run. Install it, or turn the sandbox off."
            );
        }
        events::say("Sandbox: on (the game can only write to its own instance folder)");
        let mut c = tokio::process::Command::new("bwrap");
        c.args(sandbox::bwrap_args(&SandboxEnv::detect(
            &game_dir,
            &natives_dir,
        )))
        .arg(&java);
        c
    } else {
        tokio::process::Command::new(&java)
    };
    #[cfg(target_os = "windows")]
    let mut cmd = tokio::process::Command::new(&java);
    cmd.args(&jvm)
        .arg(&main_class)
        .args(&game)
        .current_dir(&game_dir);
    let status = util::run_command(cmd).await?;
    if !status.success() {
        let hint = if o.sandbox {
            " (the sandbox was on: if it only fails with the sandbox, turn it off in Account & Settings)"
        } else {
            ""
        };
        bail!("Minecraft exited with {status}{hint}");
    }
    Ok(())
}
