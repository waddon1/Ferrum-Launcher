//! Optional bubblewrap sandbox for the game process.

use crate::util;
use std::path::{Path, PathBuf};

/// What the sandbox needs to know about the host.
pub struct SandboxEnv {
    pub home: String,
    pub runtime_dir: Option<String>,
    pub wayland_display: Option<String>,
    pub xauthority: Option<String>,
    pub game_dir: PathBuf,
    /// Per-instance natives folder. Minecraft 26+ unpacks its native libraries here at start-up, so it
    /// must be writable; it is the only writable place besides the game folder.
    pub natives_dir: PathBuf,
    pub shared: PathBuf,
    pub runtimes: PathBuf,
    /// GPU device nodes to pass through (besides /dev/dri), e.g. /dev/nvidia0.
    pub gpu_devices: Vec<String>,
}

impl SandboxEnv {
    pub fn detect(game_dir: &Path, natives_dir: &Path) -> Self {
        let gpu_devices = std::fs::read_dir("/dev").map_or_default(|rd| {
            rd.filter_map(std::result::Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.starts_with("nvidia"))
                .map(|n| format!("/dev/{n}"))
                .collect()
        });
        Self {
            home: std::env::var("HOME").unwrap_or_default(),
            runtime_dir: std::env::var("XDG_RUNTIME_DIR").ok(),
            wayland_display: std::env::var("WAYLAND_DISPLAY").ok(),
            xauthority: std::env::var("XAUTHORITY").ok().or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| format!("{h}/.Xauthority"))
            }),
            game_dir: game_dir.to_path_buf(),
            natives_dir: natives_dir.to_path_buf(),
            shared: util::shared(),
            runtimes: util::runtimes_dir(),
            gpu_devices,
        }
    }
}

/// bubblewrap arguments (without the program to run). The game keeps network, GPU, audio and
/// display access, can write only to its own instance folder, and cannot see the rest of your home
/// directory, other launchers' data, SSH/GPG keys, the session bus or the host's /run sockets.
pub fn bwrap_args(e: &SandboxEnv) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    let mut add = |items: &[&str]| a.extend(items.iter().map(std::string::ToString::to_string));
    add(&[
        "--die-with-parent",
        "--new-session",
        "--unshare-pid",
        "--unshare-uts",
        "--unshare-cgroup-try",
    ]);
    add(&["--cap-drop", "ALL"]);
    add(&["--ro-bind", "/", "/"]);
    add(&["--dev", "/dev"]);
    add(&["--proc", "/proc"]);
    add(&["--ro-bind", "/sys", "/sys"]);
    add(&["--tmpfs", "/tmp"]);
    add(&["--tmpfs", "/run"]);
    // Name resolution may be a symlink into /run.
    add(&[
        "--ro-bind-try",
        "/run/systemd/resolve",
        "/run/systemd/resolve",
    ]);
    add(&[
        "--ro-bind-try",
        "/run/NetworkManager",
        "/run/NetworkManager",
    ]);
    // Device metadata that SDL and Mesa use to find GPUs and controllers (read-only, harmless).
    add(&["--ro-bind-try", "/run/udev", "/run/udev"]);
    if !e.home.is_empty() {
        a.extend(["--tmpfs".to_string(), e.home.clone()]);
    }
    let mut add_path =
        |flag: &str, p: &str| a.extend([flag.to_string(), p.to_string(), p.to_string()]);
    add_path("--dev-bind-try", "/dev/dri");
    for d in &e.gpu_devices {
        add_path("--dev-bind-try", d);
    }
    // Display and audio sockets only.
    add_path("--ro-bind-try", "/tmp/.X11-unix");
    if let Some(x) = &e.xauthority {
        add_path("--ro-bind-try", x);
    }
    if let Some(rd) = &e.runtime_dir {
        if let Some(wl) = &e.wayland_display {
            add_path("--ro-bind-try", &format!("{rd}/{wl}"));
        }
        add_path("--ro-bind-try", &format!("{rd}/pipewire-0"));
        add_path("--ro-bind-try", &format!("{rd}/pulse/native"));
    }
    // The game's own files: writable only inside the instance; libraries and Java are read-only.
    add_path("--bind", &e.game_dir.to_string_lossy());
    add_path("--ro-bind", &e.shared.to_string_lossy());
    add_path("--ro-bind", &e.runtimes.to_string_lossy());
    add_path("--bind", &e.natives_dir.to_string_lossy());
    a.extend([
        "--chdir".to_string(),
        e.game_dir.to_string_lossy().into_owned(),
    ]);
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> SandboxEnv {
        SandboxEnv {
            home: "/var/home/me".into(),
            runtime_dir: Some("/run/user/1000".into()),
            wayland_display: Some("wayland-0".into()),
            xauthority: None,
            game_dir: "/data/instances/Pack/minecraft".into(),
            natives_dir: "/data/instances/Pack/natives".into(),
            shared: "/data/shared".into(),
            runtimes: "/data/runtimes".into(),
            gpu_devices: vec!["/dev/nvidia0".into()],
        }
    }

    fn has_seq(a: &[String], seq: &[&str]) -> bool {
        a.windows(seq.len())
            .any(|w| w.iter().zip(seq).all(|(x, y)| x == y))
    }

    #[test]
    fn sandbox_hides_home_and_limits_writes() {
        let a = bwrap_args(&env());
        assert!(
            has_seq(&a, &["--tmpfs", "/var/home/me"]),
            "home must be hidden"
        );
        assert!(
            has_seq(&a, &["--tmpfs", "/run"]),
            "host sockets must be hidden"
        );
        assert!(has_seq(
            &a,
            &[
                "--bind",
                "/data/instances/Pack/minecraft",
                "/data/instances/Pack/minecraft"
            ]
        ));
        assert!(has_seq(&a, &["--ro-bind", "/data/shared", "/data/shared"]));
        assert!(
            has_seq(
                &a,
                &[
                    "--bind",
                    "/data/instances/Pack/natives",
                    "/data/instances/Pack/natives"
                ]
            ),
            "minecraft 26+ must be able to unpack natives"
        );
        assert!(
            has_seq(&a, &["--ro-bind", "/", "/"]),
            "root must be read-only"
        );
        assert!(has_seq(
            &a,
            &[
                "--ro-bind-try",
                "/run/user/1000/wayland-0",
                "/run/user/1000/wayland-0"
            ]
        ));
        assert!(has_seq(
            &a,
            &["--dev-bind-try", "/dev/nvidia0", "/dev/nvidia0"]
        ));
        assert!(has_seq(&a, &["--cap-drop", "ALL"]));
        assert!(
            !a.iter().any(|x| x == "--unshare-net"),
            "game needs the network"
        );
        // The home tmpfs must come before the binds that live inside it.
        let home = a.iter().position(|x| x == "/var/home/me").unwrap();
        let game = a.iter().position(|x| x == "--bind").unwrap();
        assert!(home < game);
    }
}
