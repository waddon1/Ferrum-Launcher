//! Process host for independently installed Ferrum modules.

use crate::module_system::{
    manifest::ModuleManifest,
    permissions::PermissionStore,
    protocol::{
        HOST_PROTOCOL, InitializeRequest, InitializeResponse, ProtocolVersion, Request, Response,
        ResponseOutcome,
    },
};
use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
// Module actions can legitimately download a complete game installation.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// A running module process with a negotiated protocol connection.
pub struct ModuleProcess {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next_request_id: u64,
    module_id: String,
    module_version: String,
    protocol: ProtocolVersion,
}

impl ModuleProcess {
    /// Start a module, negotiate the protocol, and reject mismatched identities.
    pub async fn start(
        executable: &Path,
        args: &[String],
        manifest: &ModuleManifest,
        host_version: &str,
    ) -> Result<Self> {
        manifest.validate().map_err(anyhow::Error::msg)?;
        manifest.ensure_core_compatible(host_version).map_err(anyhow::Error::msg)?;
        if !manifest.protocol.supports(HOST_PROTOCOL) {
            bail!(
                "module '{}' does not support host protocol {}.{}",
                manifest.id,
                HOST_PROTOCOL.major,
                HOST_PROTOCOL.minor
            );
        }

        // Third-party credentials are supplied only through permission-checked RPCs.
        // Do not inherit the launcher's CurseForge key into an independently installed module.
        let mut child = Command::new(executable)
            .env_remove("WADDON1_CURSEFORGE_API_KEY")
            .env_remove("FERRUM_NEXUS_TEST_API_KEY")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("failed to start module '{}'", manifest.id))?;

        let mut input = child.stdin.take().context("module stdin was not piped")?;
        let output = child.stdout.take().context("module stdout was not piped")?;
        let mut output = BufReader::new(output);

        let initialize = InitializeRequest {
            module_id: manifest.id.clone(),
            module_version: manifest.version.clone(),
            supported_protocols: vec![manifest.protocol],
            host_version: host_version.to_owned(),
        };
        if let Err(error) = write_message(&mut input, &initialize).await {
            let _ = child.kill().await;
            return Err(error).context("failed to send module initialization");
        }

        let response = match timeout(
            HANDSHAKE_TIMEOUT,
            read_message::<_, InitializeResponse>(&mut output),
        )
        .await
        {
            Ok(Ok(response)) => response,
            Ok(Err(error)) => {
                let _ = child.kill().await;
                return Err(error).context("failed to read module initialization response");
            }
            Err(_) => {
                let _ = child.kill().await;
                bail!("module '{}' timed out during initialization", manifest.id);
            }
        };

        if response.module_id != manifest.id || response.module_version != manifest.version {
            let _ = child.kill().await;
            bail!("module identity/version did not match its installed manifest");
        }
        if response.protocol != HOST_PROTOCOL || !manifest.protocol.supports(response.protocol) {
            let _ = child.kill().await;
            bail!("module selected an unsupported protocol version");
        }

        Ok(Self {
            child,
            input,
            output,
            next_request_id: 1,
            module_id: manifest.id.clone(),
            module_version: manifest.version.clone(),
            protocol: response.protocol,
        })
    }

    /// Send one request and wait for its matching response.
    /// Dispatch an RPC operation only when the exact module version has all
    /// permissions required by the host's operation policy.
    pub async fn request_authorized(
        &mut self,
        manifest: &ModuleManifest,
        permissions: &PermissionStore,
        method: &str,
        params: Value,
    ) -> Result<ResponseOutcome> {
        if manifest.id != self.module_id || manifest.version != self.module_version {
            bail!("permission manifest does not match the running module identity/version");
        }
        permissions.authorize_method(manifest, method)?;
        self.request_unchecked(method, params).await
    }

    /// Permission-checked request with intermediate progress notifications.
    pub async fn request_authorized_with_progress<F>(
        &mut self, manifest: &ModuleManifest, permissions: &PermissionStore,
        method: &str, params: Value, on_progress: F,
    ) -> Result<ResponseOutcome>
    where F: FnMut(Value) {
        if manifest.id != self.module_id || manifest.version != self.module_version {
            bail!("permission manifest does not match the running module identity/version");
        }
        permissions.authorize_method(manifest, method)?;
        self.request_unchecked_with_progress(method, params, on_progress).await
    }

    /// Dispatch an authorised request and deserialize a successful response into
    /// a stable module API DTO.
    pub async fn request_authorized_typed<T: DeserializeOwned>(
        &mut self,
        manifest: &ModuleManifest,
        permissions: &PermissionStore,
        method: &str,
        params: Value,
    ) -> Result<T> {
        match self
            .request_authorized(manifest, permissions, method, params)
            .await?
        {
            ResponseOutcome::Success(value) => serde_json::from_value(value)
                .context("module response did not match the expected DTO"),
            ResponseOutcome::Error(error) => {
                bail!(
                    "module operation '{}' failed ({}): {}",
                    method,
                    error.code,
                    error.message
                )
            }
        }
    }

    async fn request_unchecked(&mut self, method: &str, params: Value) -> Result<ResponseOutcome> {
        self.request_unchecked_with_progress(method, params, |_| {}).await
    }

    /// Send one request, forwarding intermediate progress messages until its final response.
    async fn request_unchecked_with_progress<F>(
        &mut self, method: &str, params: Value, mut on_progress: F,
    ) -> Result<ResponseOutcome>
    where F: FnMut(Value) {
        if method.trim().is_empty() { bail!("module method must not be empty"); }
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.checked_add(1)
            .context("module request ID space exhausted")?;
        let request = Request { protocol: self.protocol, id, method: method.to_owned(), params };
        write_message(&mut self.input, &request).await
            .with_context(|| format!("failed to send request to module '{}'", self.module_id))?;

        timeout(REQUEST_TIMEOUT, async {
            loop {
                let message: Value = match read_message(&mut self.output).await {
                    Ok(message) => message,
                    Err(error) => {
                        // A closed protocol pipe is often the first visible symptom of a
                        // module crash. Include the child exit status when it is available
                        // so callers can distinguish a dead process from malformed output.
                        if let Ok(Some(status)) = self.child.try_wait() {
                            return Err(error).with_context(|| {
                                format!(
                                    "module '{}' exited with status {status} while handling '{}'",
                                    self.module_id, method
                                )
                            });
                        }
                        return Err(error).with_context(|| {
                            format!(
                                "failed to read response from module '{}' while handling '{}'",
                                self.module_id, method
                            )
                        });
                    }
                };
                if message.get("type").and_then(Value::as_str) == Some("progress") {
                    let progress_id = message.get("id").and_then(Value::as_u64)
                        .ok_or_else(|| anyhow::anyhow!("module progress message has no request ID"))?;
                    let progress_protocol: ProtocolVersion = serde_json::from_value(
                        message.get("protocol").cloned().unwrap_or(Value::Null)
                    ).context("module progress message has an invalid protocol")?;
                    if progress_id != id { bail!("module progress ID mismatch: expected {id}, received {progress_id}"); }
                    if progress_protocol != self.protocol { bail!("module progress protocol changed during the session"); }
                    on_progress(message.get("progress").cloned().unwrap_or(Value::Null));
                    continue;
                }
                let response: Response = serde_json::from_value(message)
                    .context("module response did not match the response schema")?;
                if response.id != id { bail!("module response ID mismatch: expected {id}, received {}", response.id); }
                if response.protocol != self.protocol { bail!("module response protocol changed during the session"); }
                return Ok(response.outcome);
            }
        }).await.context("module request timed out")?
    }

    /// Terminate the module process.
    pub async fn terminate(&mut self) -> Result<()> {
        if self.child.id().is_some() {
            self.child
                .kill()
                .await
                .context("failed to terminate module process")?;
        }
        Ok(())
    }
}

async fn write_message<W, T>(writer: &mut W, message: &T) -> Result<()>
where
    W: AsyncWriteExt + Unpin,
    T: serde::Serialize,
{
    let encoded = serde_json::to_vec(message)?;
    writer.write_all(&encoded).await?;
    writer.write_all(b"\n").await?;
    writer.flush().await?;
    Ok(())
}

const MAX_PROTOCOL_LINE_BYTES: usize = 1024 * 1024;

async fn read_message<R, T>(reader: &mut R) -> Result<T>
where
    R: AsyncBufRead + Unpin,
    T: DeserializeOwned,
{
    // Read incrementally so a malformed or hostile module cannot make the host
    // allocate an unbounded String by sending a line without a newline.
    let mut line = Vec::with_capacity(4096);
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if line.is_empty() {
                bail!("module closed its protocol output");
            }
            break;
        }

        let newline = available.iter().position(|byte| *byte == b'\n');
        let count = newline.map_or(available.len(), |index| index + 1);
        if line.len().saturating_add(count) > MAX_PROTOCOL_LINE_BYTES {
            bail!("module protocol message exceeds the 1 MiB limit");
        }
        line.extend_from_slice(&available[..count]);
        reader.consume(count);
        if newline.is_some() {
            break;
        }
    }

    if line.last() == Some(&b'\n') {
        line.pop();
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    serde_json::from_slice(&line).map_err(|error| {
        let preview = String::from_utf8_lossy(&line[..line.len().min(160)]);
        anyhow::anyhow!("module sent invalid JSON ({error}); response began with: {preview:?}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncWriteExt, BufReader};

    #[test]
    fn reads_a_single_json_message() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let (mut writer, reader) = tokio::io::duplex(128);
                writer.write_all(br#"{"ok":true}"#).await.unwrap();
                writer.shutdown().await.unwrap();
                let mut reader = BufReader::new(reader);
                let value: Value = read_message(&mut reader).await.unwrap();
                assert_eq!(value["ok"], true);
            });
    }

    #[test]
    fn rejects_oversized_protocol_messages() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let (mut writer, reader) = tokio::io::duplex(MAX_PROTOCOL_LINE_BYTES + 16);
                let payload = vec![b'a'; MAX_PROTOCOL_LINE_BYTES + 1];
                writer.write_all(&payload).await.unwrap();
                let mut reader = BufReader::new(reader);
                let result = read_message::<_, Value>(&mut reader).await;
                assert!(result.is_err());
            });
    }
}
