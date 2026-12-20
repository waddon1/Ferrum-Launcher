//! Headless first-party Minecraft module fixture used by host integration tests.
//! It implements only metadata and read-only instance listing; it never touches user data.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

#[derive(Deserialize)]
struct InitializeRequest {
    module_id: String,
    module_version: String,
    supported_protocols: Vec<ProtocolRange>,
}

#[derive(Clone, Copy, Deserialize)]
struct ProtocolRange {
    major: u16,
    min_minor: u16,
    max_minor: u16,
}

#[derive(Serialize)]
struct InitializeResponse {
    module_id: String,
    module_version: String,
    protocol: ProtocolVersion,
    capabilities: Vec<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct ProtocolVersion {
    major: u16,
    minor: u16,
}

#[derive(Deserialize)]
struct Request {
    protocol: ProtocolVersion,
    id: u64,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct Response {
    protocol: ProtocolVersion,
    id: u64,
    outcome: ResponseOutcome,
}

#[derive(Serialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
enum ResponseOutcome {
    Success(Value),
    Error(ProtocolError),
}

#[derive(Serialize)]
struct ProtocolError {
    code: String,
    message: String,
}

fn write_line<T: Serialize>(stdout: &mut impl Write, value: &T) -> io::Result<()> {
    serde_json::to_writer(&mut *stdout, value)?;
    stdout.write_all(b"\n")?;
    stdout.flush()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let initialize_line = lines.next().ok_or("host closed stdin before handshake")??;
    let initialize: InitializeRequest = serde_json::from_str(&initialize_line)?;
    let protocol = initialize
        .supported_protocols
        .iter()
        .find(|range| range.major == 1 && range.min_minor == 0 && range.max_minor >= 0)
        .map(|range| ProtocolVersion {
            major: range.major,
            minor: 0,
        })
        .ok_or("host does not support protocol 1.0")?;

    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    write_line(
        &mut stdout,
        &InitializeResponse {
            module_id: initialize.module_id,
            module_version: initialize.module_version,
            protocol,
            capabilities: vec![
                "minecraft.instances.list".into(),
                "module.describe".into(),
            ],
        },
    )?;

    for line in lines {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Request = serde_json::from_str(&line)?;
        if request.protocol.major != protocol.major || request.protocol.minor != protocol.minor {
            return Err("request protocol changed after handshake".into());
        }

        let outcome = match request.method.as_str() {
            "module.describe" => ResponseOutcome::Success(json!({
                "id": "io.github.waddon1.minecraft",
                "name": "Ferrum Minecraft",
                "version": "0.1.0",
                "game_ids": ["minecraft"],
                "capabilities": ["minecraft.instances.list"]
            })),
            "minecraft.instances.list" => {
                if !request.params.is_object() && !request.params.is_null() {
                    ResponseOutcome::Error(ProtocolError {
                        code: "invalid_argument".into(),
                        message: "instance-list parameters must be an object".into(),
                    })
                } else {
                    ResponseOutcome::Success(json!({ "instances": [] }))
                }
            }
            _ => ResponseOutcome::Error(ProtocolError {
                code: "unsupported_method".into(),
                message: "The fixture does not implement this method".into(),
            }),
        };

        write_line(
            &mut stdout,
            &Response {
                protocol,
                id: request.id,
                outcome,
            },
        )?;
    }

    Ok(())
}
