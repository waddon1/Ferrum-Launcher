//! Secure GitHub Actions / GitHub Releases updater for the launcher itself.
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

const RELEASE_API: &str = "https://api.github.com/repos/waddon1/Ferrum-Launcher/releases/latest";
const ACTIONS_RUNS_API: &str = "https://api.github.com/repos/waddon1/Ferrum-Launcher/actions/workflows/modular-launcher-appimage.yml/runs?branch=modular-architecture&status=success&per_page=10";

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub version: String,
    pub notes: String,
    pub asset_name: String,
    download_url: String,
    checksum_url: String,
    artifact_archive: bool,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}
#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}
#[derive(Deserialize)]
struct WorkflowRuns { workflow_runs: Vec<WorkflowRun> }
#[derive(Deserialize)]
struct WorkflowRun { id: u64, head_sha: String, run_number: u64, conclusion: Option<String> }
#[derive(Deserialize)]
struct WorkflowArtifacts { artifacts: Vec<WorkflowArtifact> }
#[derive(Deserialize)]
struct WorkflowArtifact { id: u64, name: String, expired: bool }

fn asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    { "Ferrum-Launcher-Windows-x86_64.zip" }
    #[cfg(target_os = "linux")]
    {
        if option_env!("WADDON1_LAUNCHER_VARIANT") == Some("linux-vulkan") {
            "ferrum-launcher-modular-linux-vulkan-x86_64.AppImage"
        } else {
            "ferrum-launcher-linux-x86_64.AppImage"
        }
    }
}

fn trusted_release_url(raw: &str) -> bool {
    reqwest::Url::parse(raw).ok().is_some_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("github.com")
            && u.path().starts_with("/waddon1/Ferrum-Launcher/releases/download/")
    })
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim_start_matches(|c| c == 'v' || c == 'V')
        .split('.')
        .map(|p| p.split(['-', '+']).next().unwrap_or("0").parse().unwrap_or(0))
        .collect()
}

fn newer(candidate: &str, current: &str) -> bool {
    let a = version_parts(candidate);
    let b = version_parts(current);
    for i in 0..a.len().max(b.len()) {
        match a.get(i).copied().unwrap_or(0).cmp(&b.get(i).copied().unwrap_or(0)) {
            std::cmp::Ordering::Greater => return true,
            std::cmp::Ordering::Less => return false,
            std::cmp::Ordering::Equal => {}
        }
    }
    false
}

/// Flatpak installations are updated by Flatpak, not by replacing the sandboxed executable.
pub fn is_flatpak_install() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}

pub async fn check() -> Result<Option<ReleaseInfo>> {
    if is_flatpak_install() {
        bail!("launcher self-updates are managed by Flatpak");
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("Ferrum-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()?;
    #[cfg(target_os = "linux")]
    if option_env!("WADDON1_LAUNCHER_VARIANT") == Some("linux-vulkan") {
        return check_actions_build(&client).await;
    }
    let release: GithubRelease = client.get(RELEASE_API).send().await?
        .error_for_status()?.json().await.context("Invalid GitHub release response")?;
    let version = release.tag_name.trim_start_matches(|c| c == 'v' || c == 'V').to_string();
    if !newer(&version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let wanted = asset_name();
    let checksum_name = format!("{wanted}.sha256");
    let asset = release.assets.iter().find(|a| a.name == wanted)
        .context("The latest GitHub release does not contain a build for this platform")?;
    let checksum = release.assets.iter().find(|a| a.name == checksum_name)
        .context("The latest GitHub release is missing its SHA-256 checksum")?;
    if !trusted_release_url(&asset.browser_download_url) || !trusted_release_url(&checksum.browser_download_url) {
        bail!("GitHub returned an untrusted release download URL");
    }
    Ok(Some(ReleaseInfo {
        version,
        notes: release.body.unwrap_or_default(),
        asset_name: wanted.to_string(),
        download_url: asset.browser_download_url.clone(),
        checksum_url: checksum.browser_download_url.clone(),
        artifact_archive: false,
    }))
}

pub async fn stage_and_launch(info: ReleaseInfo) -> Result<String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Ferrum-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let (bytes, expected) = if info.artifact_archive {
        let archive = client.get(&info.download_url).send().await?
            .error_for_status()?.bytes().await?;
        extract_actions_appimage(&archive, &info.asset_name)?
    } else {
        let checksum_text = client.get(&info.checksum_url).send().await?
            .error_for_status()?.text().await?;
        let expected = checksum_text.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        let bytes = client.get(&info.download_url).send().await?
            .error_for_status()?.bytes().await?.to_vec();
        (bytes, expected)
    };
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("The update SHA-256 checksum is invalid");
    }
    let actual = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if actual != expected {
        bail!("The downloaded update failed SHA-256 verification");
    }

    let target = update_target()?;
    let staged = std::env::temp_dir().join(format!(
        "waddon1-launcher-update-{}{}",
        std::process::id(),
        if cfg!(target_os = "windows") { ".exe" } else { ".AppImage" }
    ));
    prepare_staged_update(&bytes, &staged)?;
    launch_replacer(&staged, &target)?;
    Ok(format!("Update {} verified. Restarting launcher...", info.version))
}

#[cfg(target_os = "linux")]
async fn check_actions_build(client: &reqwest::Client) -> Result<Option<ReleaseInfo>> {
    let runs: WorkflowRuns = client.get(ACTIONS_RUNS_API).send().await?
        .error_for_status()?.json().await.context("Invalid GitHub Actions workflow response")?;
    let current_commit = option_env!("FERRUM_BUILD_COMMIT").unwrap_or("");
    let Some(run) = runs.workflow_runs.into_iter()
        .find(|run| run.conclusion.as_deref() == Some("success") && !run.head_sha.is_empty())
    else {
        bail!("No successful Ferrum Core GitHub Actions build is available");
    };
    if !current_commit.is_empty() && run.head_sha == current_commit {
        return Ok(None);
    }
    let artifacts_url = format!("https://api.github.com/repos/waddon1/Ferrum-Launcher/actions/runs/{}/artifacts", run.id);
    let artifacts: WorkflowArtifacts = client.get(artifacts_url).send().await?
        .error_for_status()?.json().await.context("Invalid GitHub Actions artifact response")?;
    let wanted = "ferrum-launcher-modular-linux-vulkan-x86_64-AppImage";
    let artifact = artifacts.artifacts.iter()
        .find(|artifact| artifact.name == wanted && !artifact.expired)
        .context("The latest successful GitHub Actions run has no unexpired AppImage artifact")?;
    Ok(Some(ReleaseInfo {
        version: format!("Actions build #{} ({})", run.run_number, &run.head_sha[..7.min(run.head_sha.len())]),
        notes: format!("Latest successful build from modular-architecture. Commit: {}", run.head_sha),
        asset_name: "ferrum-launcher-modular-linux-vulkan-x86_64.AppImage".into(),
        download_url: format!("https://api.github.com/repos/waddon1/Ferrum-Launcher/actions/artifacts/{}/zip", artifact.id),
        checksum_url: String::new(),
        artifact_archive: true,
    }))
}

#[cfg(target_os = "linux")]
fn extract_actions_appimage(archive_bytes: &[u8], wanted: &str) -> Result<(Vec<u8>, String)> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive_bytes))
        .context("Could not open the GitHub Actions artifact archive")?;
    let checksum_name = format!("{wanted}.sha256");
    let mut appimage = archive.by_name(wanted)
        .context("GitHub Actions artifact does not contain the AppImage")?;
    if appimage.size() == 0 || appimage.size() > 1024 * 1024 * 1024 {
        bail!("GitHub Actions AppImage has an invalid size");
    }
    let mut bytes = Vec::with_capacity(appimage.size() as usize);
    appimage.read_to_end(&mut bytes)?;
    drop(appimage);
    let mut checksum = archive.by_name(&checksum_name)
        .context("GitHub Actions artifact does not contain its SHA-256 checksum")?;
    let mut checksum_text = String::new();
    checksum.read_to_string(&mut checksum_text)?;
    Ok((bytes, checksum_text.split_whitespace().next().unwrap_or("").to_ascii_lowercase()))
}

#[cfg(target_os = "linux")]
fn prepare_staged_update(bytes: &[u8], staged: &Path) -> Result<()> {
    std::fs::write(staged, bytes).context("Could not save the downloaded AppImage update")
}

#[cfg(target_os = "windows")]
fn prepare_staged_update(bytes: &[u8], staged: &Path) -> Result<()> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .context("Could not open the Windows update archive")?;
    let mut executable = archive.by_name("ferrum-launcher.exe")
        .context("Windows update archive does not contain ferrum-launcher.exe")?;
    if executable.size() > 512 * 1024 * 1024 {
        bail!("Windows launcher update exceeds the 512 MiB size limit");
    }
    let mut output = Vec::with_capacity(executable.size() as usize);
    executable.read_to_end(&mut output)
        .context("Could not extract the Windows launcher update")?;
    if output.is_empty() {
        bail!("Windows launcher update executable is empty");
    }
    std::fs::write(staged, output).context("Could not save the extracted launcher update")
}

fn update_target() -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var_os("APPIMAGE") {
        return Ok(PathBuf::from(path));
    }
    std::env::current_exe().context("Could not locate the running launcher")
}

#[cfg(target_os = "linux")]
fn launch_replacer(staged: &Path, target: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let helper = std::env::temp_dir().join(format!("waddon1-update-{}.sh", std::process::id()));
    let script = "#!/bin/sh\nset -eu\npid=\"$1\"; src=\"$2\"; dst=\"$3\"\nwhile kill -0 \"$pid\" 2>/dev/null; do sleep 0.25; done\nchmod 755 \"$src\"\nmv -f \"$src\" \"$dst\"\nnohup \"$dst\" >/dev/null 2>&1 &\nrm -f \"$0\"\n";
    std::fs::write(&helper, script)?;
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700))?;
    Command::new("sh").arg(&helper)
        .arg(std::process::id().to_string()).arg(staged).arg(target)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .spawn().context("Could not start the Linux update helper")?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn launch_replacer(staged: &Path, target: &Path) -> Result<()> {
    let helper = std::env::temp_dir().join(format!("waddon1-update-{}.ps1", std::process::id()));
    let script = r#"param([int]$PidToWait, [string]$Source, [string]$Target)
while (Get-Process -Id $PidToWait -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 250 }
Copy-Item -LiteralPath $Source -Destination $Target -Force
Start-Process -FilePath $Target
Remove-Item -LiteralPath $Source -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue
"#;
    std::fs::write(&helper, script)?;
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&helper).arg(std::process::id().to_string()).arg(staged).arg(target)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .spawn().context("Could not start the Windows update helper")?;
    Ok(())
}
