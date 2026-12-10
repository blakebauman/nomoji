//! MCP over standard input and output, for programs that cannot use HTTP. It only passes messages
//! to a [`Server`](crate::Server): the app has the vault open, and only one process can.

use std::io::{self, BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};
use thiserror::Error;

/// Longer than a tool waits.
const TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Error)]
pub enum StdioError {
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Passes on each message until the input ends. `find` gives a server's port and an agent's token.
/// It is asked each time, as the app can restart, and says why if there is none.
pub fn relay(
    input: impl BufRead,
    mut output: impl Write,
    find: impl Fn() -> Result<(u16, String), String>,
) -> Result<(), StdioError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        // It must not leave this computer.
        .proxy(None)
        .max_redirects(0)
        .build()
        .into();
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            let error = json!({ "code": -32700, "message": "Not JSON" });
            writeln!(output, "{}", json!({ "jsonrpc": "2.0", "id": null, "error": error }))?;
            output.flush()?;
            continue;
        };
        let reply = find().and_then(|(port, token)| send(&agent, port, &token, &message));
        // Only requests get replies.
        let wants_reply = message.get("id").is_some() && message.get("method").is_some();
        let reply = match reply {
            Ok(reply) => reply,
            Err(why) if wants_reply => {
                let error = json!({ "code": -32000, "message": why });
                Some(json!({ "jsonrpc": "2.0", "id": message["id"], "error": error }))
            }
            Err(_) => None,
        };
        if let Some(reply) = reply {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn send(
    agent: &ureq::Agent,
    port: u16,
    token: &str,
    message: &Value,
) -> Result<Option<Value>, String> {
    let mut request = agent
        .post(format!("http://127.0.0.1:{port}{}", crate::server::PATH))
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/json, text/event-stream")
        .content_type("application/json");
    // Over HTTP, these say again what the message does.
    let version = &message["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"];
    if let Some(version) = version.as_str() {
        request = request.header("MCP-Protocol-Version", version);
        if let Some(method) = message["method"].as_str() {
            request = request.header("Mcp-Method", method);
        }
        if let Some(name) = message["params"]["name"].as_str() {
            request = request.header("Mcp-Name", name);
        }
    }
    let mut response = request.send(message.to_string()).map_err(|error| match error {
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed => {
            "NOMOJI is not running, or this vault is not open in it".to_owned()
        }
        error => error.to_string(),
    })?;
    let status = response.status();
    let body = response.body_mut().read_to_string().map_err(|error| error.to_string())?;
    if body.is_empty() && status.is_success() {
        return Ok(None);
    }
    let is_events = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|kind| kind.starts_with("text/event-stream"));
    let json = if is_events {
        // The last event is the answer.
        let data = body.lines().filter_map(|line| line.strip_prefix("data:"));
        data.map(str::trim).rfind(|data| !data.is_empty()).unwrap_or_default().to_owned()
    } else {
        body
    };
    match serde_json::from_str(&json) {
        Ok(reply) => Ok(Some(reply)),
        Err(_) => Err(format!("NOMOJI answered with {status}: {}", json.trim())),
    }
}
