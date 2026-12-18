//! Open links using the operating system's default browser.
use std::process::Command;

pub(super) fn open_url(target: &str) {
    #[cfg(target_os = "windows")]
    { let _ = Command::new("cmd").args(["/C", "start", "", target]).spawn(); }
    #[cfg(target_os = "macos")]
    { let _ = Command::new("open").arg(target).spawn(); }
    #[cfg(all(unix, not(target_os = "macos")))]
    { let _ = Command::new("xdg-open").arg(target).spawn(); }
}
