use crate::events::{self, Event};
use anyhow::{Context, Result, bail};
use futures_util::stream;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use sha2::Sha512;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static DOWNLOAD_ACTIVE: AtomicBool = AtomicBool::new(false);
static DOWNLOAD_PAUSED: AtomicBool = AtomicBool::new(false);
static DOWNLOAD_CANCELLED: AtomicBool = AtomicBool::new(false);

pub fn download_is_active() -> bool { DOWNLOAD_ACTIVE.load(Ordering::Relaxed) }
pub fn download_is_paused() -> bool { DOWNLOAD_PAUSED.load(Ordering::Relaxed) }
pub fn set_download_paused(paused: bool) {
    if download_is_active() { DOWNLOAD_PAUSED.store(paused, Ordering::Relaxed); }
}
pub fn cancel_downloads() {
    if download_is_active() { DOWNLOAD_CANCELLED.store(true, Ordering::Relaxed); }
}

async fn wait_for_download_permission() -> Result<()> {
    if DOWNLOAD_ACTIVE.load(Ordering::Relaxed) {
        if DOWNLOAD_CANCELLED.load(Ordering::Relaxed) {
            bail!("download cancelled; partial files have been kept for resuming");
        }
        while DOWNLOAD_PAUSED.load(Ordering::Relaxed) {
            if DOWNLOAD_CANCELLED.load(Ordering::Relaxed) {
                bail!("download cancelled; partial files have been kept for resuming");
            }
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
        if DOWNLOAD_CANCELLED.load(Ordering::Relaxed) {
            bail!("download cancelled; partial files have been kept for resuming");
        }
    }
    Ok(())
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Move an existing legacy data directory to the current product name without
/// overwriting an existing destination. A failed migration leaves the old data intact.
fn named_data_root(base: &Path, current_name: &str, legacy_names: &[&str]) -> PathBuf {
    let current = base.join(current_name);
    if current.exists() {
        return current;
    }
    for legacy_name in legacy_names {
        let legacy = base.join(legacy_name);
        if legacy.exists() {
            if std::fs::rename(&legacy, &current).is_ok() {
                return current;
            }
            // Keep using the existing directory if it cannot be renamed. This avoids
            // silently creating a fresh profile beside data the user already has.
            return legacy;
        }
    }
    current
}

/// Ferrum data root. Override with FERRUM_LAUNCHER_DIR.
pub fn root() -> PathBuf {
    if let Some(p) = env_path("FERRUM_LAUNCHER_DIR")
        .or_else(|| env_path("WADDON1_LAUNCHER_DIR"))
        .or_else(|| env_path("RUSTLAUNCH_DIR"))
    {
        return p;
    }
    #[cfg(target_os = "windows")]
    {
        let base = env_path("LOCALAPPDATA")
            .or_else(|| env_path("APPDATA"))
            .unwrap_or_else(|| PathBuf::from("."));
        return named_data_root(
            &base,
            "FerrumLauncher",
            &["Waddon1Launcher", "Waddon1-Launcher", "RustLaunch"],
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        let base = env_path("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| env_path("HOME").map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        named_data_root(
            &base,
            "ferrum-launcher",
            &["waddon1-launcher", "Waddon1-Launcher", "rustlaunch"],
        )
    }
}

/// Shared libraries / assets / versions (same layout as the vanilla launcher).
pub fn shared() -> PathBuf {
    root().join("shared")
}
pub fn instances_dir() -> PathBuf {
    root().join("instances")
}
pub fn runtimes_dir() -> PathBuf {
    root().join("runtimes")
}

pub fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!(
                "ferrum-launcher/",
                env!("CARGO_PKG_VERSION"),
                " (open-source launcher)"
            ))
            // Never speak (or get redirected to) plain HTTP.
            .https_only(true)
            .connect_timeout(std::time::Duration::from_secs(20))
            .read_timeout(std::time::Duration::from_secs(60))
            .build()
            .expect("failed to build HTTP client")
    })
}

pub async fn get_json<T: DeserializeOwned>(url: &str) -> Result<T> {
    http()
        .get(url)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("GET {url}"))?
        .json::<T>()
        .await
        .with_context(|| format!("parsing JSON from {url}"))
}

fn download_chunk_exceeds_limit(current_len: usize, chunk_len: usize, max: usize) -> bool {
    current_len > max || chunk_len > max.saturating_sub(current_len)
}

/// Largest single download we accept (mods, modpacks, the Java runtime).
pub const MAX_DOWNLOAD: usize = 2 * 1024 * 1024 * 1024;

/// Download into memory, refusing anything bigger than `max` bytes (checked while streaming, so a
/// server that lies about, or omits, Content-Length cannot make us exhaust memory).
pub async fn get_bytes_capped(url: &str, max: usize) -> Result<Vec<u8>> {
    get_bytes_capped_with_cache_policy(url, max, false, None, None).await
}

/// Fetch mutable repository metadata while bypassing intermediary HTTP caches.
pub async fn get_bytes_capped_fresh(url: &str, max: usize) -> Result<Vec<u8>> {
    get_bytes_capped_with_cache_policy(url, max, true, None, None).await
}

/// Download a bounded response while reporting byte-level progress.
pub async fn get_bytes_capped_with_progress(
    url: &str,
    max: usize,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<Vec<u8>> {
    get_bytes_capped_with_cache_policy(url, max, false, Some(progress), None).await
}

/// Download a bounded response with byte progress and a per-operation cancellation flag.
pub async fn get_bytes_capped_with_progress_and_cancel(
    url: &str,
    max: usize,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<Vec<u8>> {
    get_bytes_capped_with_cache_policy(url, max, false, Some(progress), Some(cancelled)).await
}

async fn get_bytes_capped_with_cache_policy(
    url: &str,
    max: usize,
    bypass_cache: bool,
    progress: Option<&(dyn Fn(u64, u64) + Send + Sync)>,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>> {
    use std::sync::atomic::Ordering;
    if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        bail!("download cancelled");
    }
    let mut request = http().get(url);
    if bypass_cache {
        request = request
            .header(reqwest::header::CACHE_CONTROL, "no-cache, no-store, max-age=0")
            .header(reqwest::header::PRAGMA, "no-cache");
    }
    let mut resp = request
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("GET {url}"))?;
    if resp.content_length().is_some_and(|l| l > max as u64) {
        bail!("{url} is larger than the allowed {max} bytes");
    }
    let expected = resp.content_length().unwrap_or(0);
    if let Some(progress) = progress {
        progress(0, expected);
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .with_context(|| format!("reading {url}"))?
    {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            bail!("download cancelled");
        }
        if download_chunk_exceeds_limit(buf.len(), chunk.len(), max) {
            bail!("{url} is larger than the allowed {max} bytes");
        }
        buf.extend_from_slice(&chunk);
        if let Some(progress) = progress {
            progress(buf.len() as u64, expected);
        }
    }
    Ok(buf)
}

pub async fn get_bytes(url: &str) -> Result<Vec<u8>> {
    get_bytes_capped(url, MAX_DOWNLOAD).await
}

pub fn verify_sha256(bytes: &[u8], expected: &str, what: &str) -> Result<()> {
    use sha2::Sha256;
    let got = hex(Sha256::digest(bytes));
    if !got.eq_ignore_ascii_case(expected.trim()) {
        bail!("sha256 mismatch for {what}: expected {expected}, got {got}");
    }
    Ok(())
}

/// Join an untrusted relative path onto `base`, refusing anything that could escape it.
pub fn safe_join(base: &Path, rel: &str) -> Result<PathBuf> {
    // Reject Windows separators on every platform and prevent traversal through existing links.
    if rel.is_empty() || rel.contains('\\') || rel.contains('\0') {
        bail!("unsafe path in archive: {rel}");
    }
    let mut out = base.to_path_buf();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(s) => {
                out.push(s);
                match std::fs::symlink_metadata(&out) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        bail!("refusing to write through a symbolic link: {}", out.display());
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
            Component::CurDir => {}
            _ => bail!("unsafe path in archive: {rel}"),
        }
    }
    Ok(out)
}

/// Validate an identifier used as one directory or file-name component.
pub fn validate_simple_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 128
        || id == "."
        || id == ".."
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
    {
        bail!("invalid identifier: {id:?}");
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Download {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    /// If the file exists, accept it without hashing (writes are atomic, so it is complete).
    pub trust_existing: bool,
}

impl Download {
    /// Expected hashes to verify the file against (either may be absent).
    pub fn with_hashes(mut self, sha1: Option<String>, sha512: Option<String>) -> Self {
        self.sha1 = sha1;
        self.sha512 = sha512;
        self
    }

    pub fn new(url: impl Into<String>, dest: PathBuf) -> Self {
        Self {
            url: url.into(),
            dest,
            sha1: None,
            sha512: None,
            trust_existing: false,
        }
    }
}

/// Lower-case hex of a byte string.
pub fn hex(bytes: impl AsRef<[u8]>) -> String {
    use std::fmt::Write;
    let bytes = bytes.as_ref();
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Feed a reader to `f` in 64 KiB chunks (constant memory, whatever the file size).
fn read_chunks(
    r: &mut impl std::io::Read,
    mut f: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        f(&buf[..n])?;
    }
}

/// sha1 of everything `r` yields. `budget` is how many more bytes may be read (it is reduced as the data
/// streams past), so a hostile archive that expands without end is cut off instead of filling the disk or CPU.
pub fn sha1_reader(r: &mut impl std::io::Read, budget: &mut u64) -> Result<String> {
    let mut h = Sha1::new();
    read_chunks(r, |b| {
        *budget = budget
            .checked_sub(b.len() as u64)
            .ok_or_else(|| std::io::Error::other("data exceeds the allowed size"))?;
        h.update(b);
        Ok(())
    })?;
    Ok(hex(h.finalize()))
}

/// sha1 of a file, read in chunks. None if it can't be read.
pub fn sha1_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut unlimited = u64::MAX;
    sha1_reader(&mut file, &mut unlimited).ok()
}

/// Incremental sha1/sha512, computing only what the expected values need.
struct Digests {
    sha1: Option<Sha1>,
    sha512: Option<Sha512>,
}

impl Digests {
    fn new(want_sha1: bool, want_sha512: bool) -> Self {
        Self {
            sha1: want_sha1.then(Sha1::new),
            sha512: want_sha512.then(Sha512::new),
        }
    }

    fn for_download(d: &Download) -> Self {
        Self::new(d.sha1.is_some(), d.sha512.is_some())
    }

    fn update(&mut self, data: &[u8]) {
        if let Some(h) = &mut self.sha1 {
            h.update(data);
        }
        if let Some(h) = &mut self.sha512 {
            h.update(data);
        }
    }

    fn verify(self, sha1: Option<&str>, sha512: Option<&str>, what: &str) -> Result<()> {
        if let (Some(h), Some(want)) = (self.sha1, sha1) {
            let got = hex(h.finalize());
            if !got.eq_ignore_ascii_case(want) {
                bail!("sha1 mismatch for {what}: expected {want}, got {got}");
            }
        }
        if let (Some(h), Some(want)) = (self.sha512, sha512)
            && !hex(h.finalize()).eq_ignore_ascii_case(want)
        {
            bail!("sha512 mismatch for {what}");
        }
        Ok(())
    }
}

pub fn verify_hashes(
    bytes: &[u8],
    sha1: Option<&str>,
    sha512: Option<&str>,
    what: &str,
) -> Result<()> {
    let mut d = Digests::new(sha1.is_some(), sha512.is_some());
    d.update(bytes);
    d.verify(sha1, sha512, what)
}

/// Does the file already on disk match the expected hashes? (Hashed in the blocking pool, in chunks.)
async fn existing_matches(d: &Download) -> bool {
    let d = d.clone();
    tokio::task::spawn_blocking(move || {
        let Ok(mut file) = std::fs::File::open(&d.dest) else {
            return false;
        };
        let mut digests = Digests::for_download(&d);
        read_chunks(&mut file, |b| {
            digests.update(b);
            Ok(())
        })
        .is_ok()
            && digests
                .verify(d.sha1.as_deref(), d.sha512.as_deref(), &d.url)
                .is_ok()
    })
    .await
    .unwrap_or(false)
}

async fn fetch(d: &Download) -> Result<()> {
    if d.dest.exists()
        && (d.trust_existing
            || (d.sha1.is_none() && d.sha512.is_none())
            || existing_matches(d).await)
    {
        return Ok(());
    }
    if let Some(parent) = d.dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut last_err = None;
    for _ in 0..3 {
        match fetch_once(d).await {
            Ok(()) => return Ok(()),
            Err(e) if DOWNLOAD_CANCELLED.load(Ordering::Relaxed) => return Err(e),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.expect("the loop runs at least once"))
}

/// Rebuild the running digest from a partial download without loading the file into memory.
async fn digest_partial(path: PathBuf, d: Download) -> Result<Digests> {
    tokio::task::spawn_blocking(move || {
        let mut file = std::fs::File::open(path)?;
        let mut digests = Digests::for_download(&d);
        read_chunks(&mut file, |b| {
            digests.update(b);
            Ok(())
        })?;
        Ok(digests)
    })
    .await
    .context("waiting for partial-download verification")?
}

/// Stream to a `.part` file and resume with HTTP Range when the server supports it.
/// A final hash check is always performed before the partial file becomes the destination.
async fn fetch_once(d: &Download) -> Result<()> {
    use reqwest::header::RANGE;
    use tokio::io::AsyncWriteExt;

    let mut tmp = d.dest.clone().into_os_string();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);

    // Resuming is only safe when the completed file can be authenticated.
    let mut offset = if d.sha1.is_some() || d.sha512.is_some() {
        tokio::fs::metadata(&tmp).await.map(|m| m.len()).unwrap_or(0)
    } else {
        let _ = tokio::fs::remove_file(&tmp).await;
        0
    };
    if offset > MAX_DOWNLOAD as u64 {
        let _ = tokio::fs::remove_file(&tmp).await;
        offset = 0;
    }

    let mut request = http().get(&d.url);
    if offset > 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
    }
    let mut resp = request
        .send()
        .await
        .with_context(|| format!("GET {}", d.url))?;

    if resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        let _ = tokio::fs::remove_file(&tmp).await;
        bail!("server rejected the resume range for {}; restarting download", d.url);
    }
    if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        let range = resp.headers().get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes "))
            .and_then(|v| v.split_once('-'))
            .and_then(|(start, _)| start.parse::<u64>().ok());
        if range != Some(offset) {
            let _ = tokio::fs::remove_file(&tmp).await;
            bail!("server returned an invalid Content-Range for {}", d.url);
        }
    } else if resp.status().is_success() {
        // The server ignored Range (or does not support it): safely start over.
        offset = 0;
    } else {
        return Err(resp.error_for_status_ref().unwrap_err().into());
    }

    if resp.content_length().is_some_and(|l| l > MAX_DOWNLOAD as u64 - offset) {
        let _ = tokio::fs::remove_file(&tmp).await;
        bail!("{} is larger than the allowed {MAX_DOWNLOAD} bytes", d.url);
    }

    let mut digests = if offset > 0 {
        digest_partial(tmp.clone(), d.clone()).await?
    } else {
        Digests::for_download(d)
    };
    let mut file = if offset > 0 {
        tokio::fs::OpenOptions::new().append(true).open(&tmp).await?
    } else {
        tokio::fs::File::create(&tmp).await?
    };
    let mut total = offset as usize;
    let streamed: Result<()> = async {
        loop {
            wait_for_download_permission().await?;
            let Some(chunk) = resp.chunk().await.with_context(|| format!("reading {}", d.url))? else { break; };
            total = total.checked_add(chunk.len()).context("download size overflow")?;
            if total > MAX_DOWNLOAD {
                bail!("{} is larger than the allowed {MAX_DOWNLOAD} bytes", d.url);
            }
            digests.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        digests.verify(d.sha1.as_deref(), d.sha512.as_deref(), &d.url)
    }.await;
    drop(file);

    match streamed {
        Ok(()) => {
            // Windows rename does not replace an existing destination.
            if tokio::fs::try_exists(&d.dest).await.unwrap_or(false) {
                tokio::fs::remove_file(&d.dest).await?;
            }
            tokio::fs::rename(&tmp, &d.dest).await.map_err(Into::into)
        }
        Err(e) => {
            let message = format!("{e:#}");
            // Preserve interrupted transfers for the next attempt, but discard completed files
            // that failed validation and files that exceeded the safety limit.
            if message.contains("mismatch") || message.contains("larger than the allowed") {
                let _ = tokio::fs::remove_file(&tmp).await;
            }
            Err(e)
        }
    }
}

/// Download a single file quietly (no progress reporting), with the same checks and retries as `download_all`.
pub async fn download_one(d: &Download) -> Result<()> {
    fetch(d)
        .await
        .with_context(|| format!("downloading {}", d.url))
}

/// One-line text progress bar for the command line.
fn progress_line(label: &str, done: usize, total: usize) -> String {
    const WIDTH: usize = 40;
    let filled = (done * WIDTH / total.max(1)).min(WIDTH);
    let bar = if filled == WIDTH {
        "=".repeat(WIDTH)
    } else {
        format!("{}>{}", "=".repeat(filled), " ".repeat(WIDTH - filled - 1))
    };
    format!("{label:<10} [{bar}] {done}/{total}")
}

/// Download many files concurrently, reporting progress. Stops at the first failure.
pub async fn download_all(items: Vec<Download>, label: &str) -> Result<()> {
    use futures_util::TryStreamExt;
    use std::io::IsTerminal;
    let mut seen = HashSet::new();
    let items: Vec<Download> = items
        .into_iter()
        .filter(|d| seen.insert(d.dest.clone()))
        .collect();
    let total = items.len();
    if total == 0 {
        return Ok(());
    }
    DOWNLOAD_CANCELLED.store(false, Ordering::Relaxed);
    DOWNLOAD_PAUSED.store(false, Ordering::Relaxed);
    DOWNLOAD_ACTIVE.store(true, Ordering::Relaxed);
    let gui = events::gui_active();
    let tty = !gui && std::io::stderr().is_terminal();
    let step = (total / 100).max(1);
    if gui {
        events::emit(Event::Progress {
            label: label.to_string(),
            done: 0,
            total,
        });
    }
    let done = AtomicUsize::new(0);
    let done = &done;
    let result = stream::iter(items.into_iter().map(Ok::<_, anyhow::Error>))
        .try_for_each_concurrent(16, |d| async move {
            fetch(&d)
                .await
                .with_context(|| format!("downloading {}", d.url))?;
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if gui {
                events::emit(Event::Progress {
                    label: label.to_string(),
                    done: n,
                    total,
                });
            } else if tty && (n == total || n.is_multiple_of(step)) {
                eprint!("\r{}", progress_line(label, n, total));
            }
            Ok(())
        })
        .await;
    DOWNLOAD_ACTIVE.store(false, Ordering::Relaxed);
    DOWNLOAD_PAUSED.store(false, Ordering::Relaxed);
    result?;
    if tty {
        eprintln!();
    } else if !gui {
        eprintln!("{label}: {total} file(s)");
    }
    Ok(())
}

/// Run a child process. In the GUI its output goes to the log panel; in the CLI it is inherited.
pub async fn run_command(mut cmd: tokio::process::Command) -> Result<std::process::ExitStatus> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    if !events::gui_active() {
        return Ok(cmd.status().await?);
    }
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn()?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let t1 = tokio::spawn(async move {
        let mut lines = BufReader::new(out).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            events::say(l);
        }
    });
    let t2 = tokio::spawn(async move {
        let mut lines = BufReader::new(err).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            events::say(l);
        }
    });
    let status = child.wait().await?;
    let _ = t1.await;
    let _ = t2.await;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA1_ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";
    const SHA512_ABC: &str = "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f";

    #[test]
    fn ferrum_data_root_migrates_legacy_names_without_overwriting() {
        let base = std::env::temp_dir().join(format!("ferrum-root-migration-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let legacy = base.join("Waddon1-Launcher");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("keep.txt"), "preserve").unwrap();

        let current = named_data_root(&base, "ferrum-launcher", &["waddon1-launcher", "Waddon1-Launcher"]);
        assert_eq!(current, base.join("ferrum-launcher"));
        assert_eq!(std::fs::read_to_string(current.join("keep.txt")).unwrap(), "preserve");
        assert!(!legacy.exists());

        let second_legacy = base.join("waddon1-launcher");
        std::fs::create_dir_all(&second_legacy).unwrap();
        std::fs::write(second_legacy.join("old.txt"), "do not overwrite").unwrap();
        let selected = named_data_root(&base, "ferrum-launcher", &["waddon1-launcher"]);
        assert_eq!(selected, base.join("ferrum-launcher"));
        assert!(second_legacy.join("old.txt").exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn hex_is_lowercase_and_padded() {
        assert_eq!(hex([0x00, 0xff, 0x10]), "00ff10");
        assert_eq!(hex(""), "");
    }

    #[test]
    fn hashes_are_verified_against_known_vectors() {
        assert!(verify_hashes(b"abc", Some(SHA1_ABC), Some(SHA512_ABC), "t").is_ok());
        assert!(
            verify_hashes(b"abc", Some(&SHA1_ABC.to_uppercase()), None, "t").is_ok(),
            "case-insensitive"
        );
        assert!(verify_hashes(b"abd", Some(SHA1_ABC), None, "t").is_err());
        assert!(verify_hashes(b"abd", None, Some(SHA512_ABC), "t").is_err());
        assert!(
            verify_hashes(b"anything", None, None, "t").is_ok(),
            "nothing to check"
        );
        assert!(
            verify_sha256(
                b"abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                "t"
            )
            .is_ok()
        );
        assert!(
            verify_sha256(
                b"abd",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                "t"
            )
            .is_err()
        );
    }

    #[test]
    fn download_size_check_handles_boundaries_without_overflow() {
        assert!(!download_chunk_exceeds_limit(0, 0, 0));
        assert!(!download_chunk_exceeds_limit(0, 10, 10));
        assert!(download_chunk_exceeds_limit(0, 11, 10));
        assert!(!download_chunk_exceeds_limit(5, 5, 10));
        assert!(download_chunk_exceeds_limit(5, 6, 10));
        assert!(download_chunk_exceeds_limit(usize::MAX, 1, usize::MAX));
    }

    #[test]
    fn streaming_hash_obeys_its_size_budget() {
        let data = [7u8; 10];
        let mut budget = 5;
        assert!(
            sha1_reader(&mut &data[..], &mut budget).is_err(),
            "oversized data is cut off"
        );
        let mut budget = 10;
        assert!(sha1_reader(&mut &data[..], &mut budget).is_ok());
        assert_eq!(budget, 0);
        assert_eq!(sha1_reader(&mut &b"abc"[..], &mut 100).unwrap(), SHA1_ABC);
    }

    #[test]
    fn safe_join_cannot_escape_the_base() {
        let base = Path::new("/base");
        assert!(safe_join(base, "../x").is_err());
        assert!(safe_join(base, "/etc/passwd").is_err());
        assert!(safe_join(base, "a/../../x").is_err());
        assert_eq!(
            safe_join(base, "a/./b").unwrap(),
            PathBuf::from("/base/a/b")
        );
    }

    #[test]
    fn simple_ids_reject_path_syntax() {
        assert!(validate_simple_id("1.21.1").is_ok());
        assert!(validate_simple_id("fabric-loader-0.16.0").is_ok());
        assert!(validate_simple_id("../outside").is_err());
        assert!(validate_simple_id("folder/name").is_err());
        assert!(validate_simple_id("C:\\outside").is_err());
        assert!(validate_simple_id("").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn safe_join_rejects_existing_symlink_components() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("w1-link-test-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("w1-link-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, root.join("linked")).unwrap();
        assert!(safe_join(&root, "linked/payload.txt").is_err());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn progress_bar_never_panics() {
        assert!(progress_line("x", 0, 10).contains("[>"));
        assert!(progress_line("x", 10, 10).contains(&"=".repeat(40)));
        assert!(progress_line("x", 0, 0).contains("0/0"));
        assert!(
            progress_line("x", 99, 10).contains(&"=".repeat(40)),
            "overshoot is clamped"
        );
    }
}
