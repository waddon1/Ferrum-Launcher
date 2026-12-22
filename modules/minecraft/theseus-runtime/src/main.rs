//! Persistent, isolated bridge to the Modrinth Theseus runtime.
//!
//! This process is deliberately separate from Ferrum's short-lived Minecraft
//! module RPC process. Theseus owns a process-global State singleton and must
//! remain alive while installation jobs and background recovery are active.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env, fs,
    os::unix::{fs::PermissionsExt, net::SocketAddr},
    path::{Path, PathBuf},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};
use uuid::Uuid;

const APP_IDENTIFIER: &str = "io.github.waddon1.ferrum";
const MAX_REQUEST_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
struct Request {
    id: Value,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct Response {
    id: Value,
    result: Option<Value>,
    error: Option<String>,
}

fn socket_path() -> Result<PathBuf> {
    let raw = env::var_os("FERRUM_THESEUS_SOCKET")
        .context("FERRUM_THESEUS_SOCKET must point to the private runtime socket")?;
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        bail!("runtime socket path must be absolute");
    }
    let parent = path.parent().context("runtime socket has no parent directory")?;
    fs::create_dir_all(parent)?;
    let meta = fs::symlink_metadata(parent)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        bail!("runtime socket parent must be a real directory");
    }
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    Ok(path)
}

fn prepare_socket(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => bail!("refusing to replace a non-socket runtime path"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

async fn dispatch(request: Request) -> Result<Value> {
    match request.method.as_str() {
        "runtime.health" => Ok(json!({
            "status": "ready",
            "backend": "theseus",
            "protocol": 1,
            "upstream_revision": "40db6f53103793ff08b8b725e09094a7091bba91"
        })),
        "instances.list" => {
            let instances = theseus::instance::list().await?;
            serde_json::to_value(instances).context("serializing Theseus instance list")
        }
        "packs.install_modrinth" => {
            let location: theseus::pack::install_from::CreatePackLocation =
                serde_json::from_value(request.params.get("location")
                    .cloned().context("missing pack location")?)?;
            let post_install_edit = request.params.get("post_install_edit")
                .cloned().filter(|value| !value.is_null())
                .map(serde_json::from_value).transpose()?;
            let job = theseus::install::create_modpack_instance(location, post_install_edit).await?;
            serde_json::to_value(job).context("serializing Theseus install job")
        }
        "jobs.list" => {
            let include_finished = request.params.get("include_finished")
                .and_then(Value::as_bool).unwrap_or(true);
            let jobs = theseus::install::list_jobs(include_finished).await?;
            serde_json::to_value(jobs).context("serializing Theseus install jobs")
        }
        "jobs.get" => {
            let id = parse_job_id(&request.params)?;
            let job = theseus::install::get_job(id).await?;
            serde_json::to_value(job).context("serializing Theseus install job")
        }
        "jobs.cancel" => {
            let id = parse_job_id(&request.params)?;
            let job = theseus::install::cancel_job(id).await?;
            serde_json::to_value(job).context("serializing canceled install job")
        }
        "jobs.pause" => {
            let id = parse_job_id(&request.params)?;
            let job = theseus::install::pause_job(id).await?;
            serde_json::to_value(job).context("serializing paused install job")
        }
        "jobs.resume" => {
            let id = parse_job_id(&request.params)?;
            let job = theseus::install::resume_job(id).await?;
            serde_json::to_value(job).context("serializing resumed install job")
        }
        "jobs.retry" => {
            let id = parse_job_id(&request.params)?;
            let job = theseus::install::retry_job(id).await?;
            serde_json::to_value(job).context("serializing retried install job")
        }
        other => bail!("unsupported runtime method: {other}"),
    }
}

fn parse_job_id(params: &Value) -> Result<Uuid> {
    let raw = params.get("job_id").and_then(Value::as_str)
        .context("job_id must be a UUID string")?;
    Ok(Uuid::parse_str(raw)?)
}

async fn handle_connection(stream: UnixStream) -> Result<()> {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    while let Some(line) = lines.next_line().await? {
        if line.len() > MAX_REQUEST_BYTES {
            bail!("runtime request exceeds size limit");
        }
        let parsed = serde_json::from_str::<Request>(&line);
        let response = match parsed {
            Ok(request) => {
                let id = request.id.clone();
                match dispatch(request).await {
                    Ok(result) => Response { id, result: Some(result), error: None },
                    Err(error) => Response { id, result: None, error: Some(format!("{error:#}")) },
                }
            }
            Err(error) => Response {
                id: Value::Null,
                result: None,
                error: Some(format!("invalid runtime request: {error}")),
            },
        };
        let mut encoded = serde_json::to_vec(&response)?;
        encoded.push(b'\n');
        write.write_all(&encoded).await?;
        write.flush().await?;
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    theseus::install_crypto_provider();
    theseus::EventState::init().await.context("initializing Theseus event state")?;
    theseus::State::init(APP_IDENTIFIER.to_owned()).await.context("initializing Theseus state")?;

    let socket = socket_path()?;
    prepare_socket(&socket)?;
    let listener = UnixListener::bind(&socket)
        .with_context(|| format!("binding runtime socket {}", socket.display()))?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _peer): (UnixStream, SocketAddr) = accepted?;
                tokio::spawn(async move {
                    if let Err(error) = handle_connection(stream).await {
                        eprintln!("Theseus runtime connection error: {error:#}");
                    }
                });
            }
            _ = tokio::signal::ctrl_c() => break,
        }
    }

    let _ = fs::remove_file(&socket);
    Ok(())
}
