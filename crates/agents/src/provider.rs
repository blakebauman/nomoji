//! Talks to models.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use thiserror::Error;
use ureq::http::Uri;

use crate::{Model, Provider, Tool};

/// Models can think for minutes.
const TIMEOUT: Duration = Duration::from_secs(600);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest that Anthropic's models may answer.
const MAX_TOKENS: u32 = 16_000;
const ATTEMPTS: u32 = 4;
const MAX_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("{0} did not accept the key")]
    BadKey(String),
    #[error("a key would be sent to {0} unencrypted: use https")]
    Insecure(String),
    #[error("could not reach {host}: {why}")]
    Unreachable { host: String, why: String },
    #[error("{host} answered with an error: {why}")]
    Failed { host: String, why: String },
    #[error("stopped")]
    Stopped,
}

/// The host that a provider's URL leads to. `None` if it is not one that can be used.
pub fn host(url: &str) -> Option<String> {
    let uri: Uri = url.parse().ok()?;
    let authority = uri.authority()?;
    let usable = matches!(uri.scheme_str(), Some("http" | "https"))
        && uri.query().is_none()
        && !authority.as_str().contains('@');
    usable.then(|| authority.to_string())
}

/// Whether nobody can listen in on the way to `url`.
fn private(url: &str) -> bool {
    let Ok(uri) = url.parse::<Uri>() else { return false };
    let local = matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"));
    local || uri.scheme_str() == Some("https")
}

/// A model, and what has been said to it.
pub struct Chat {
    /// Anything other than Anthropic is taken to be like OpenAI.
    anthropic: bool,
    url: String,
    host: String,
    model: String,
    key: Option<String>,
    http: ureq::Agent,
    system: String,
    tools: Value,
    /// As the provider writes them. They are only ever added to: thinking is valid only after what
    /// it came after.
    messages: Vec<Value>,
}

pub struct Reply {
    pub text: String,
    pub calls: Vec<Call>,
    /// How many it used, without those that the provider had cached.
    pub tokens: u64,
    pub end: End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// It has said all it has to, or waits for its calls.
    Done,
    TooLong,
    Refused,
}

pub struct Call {
    pub id: String,
    pub tool: String,
    /// Fails if these are not JSON.
    pub arguments: Result<Value, String>,
}

pub struct Answer {
    pub id: String,
    pub text: String,
    pub failed: bool,
}

impl Chat {
    pub fn new(
        model: &Model,
        key: Option<String>,
        system: String,
        tools: &[Tool],
    ) -> Result<Self, ProviderError> {
        let anthropic = model.provider == Provider::Anthropic;
        Self::at(model.provider.url(), anthropic, &model.name, key, system, tools)
    }

    fn at(
        url: &str,
        anthropic: bool,
        model: &str,
        key: Option<String>,
        system: String,
        tools: &[Tool],
    ) -> Result<Self, ProviderError> {
        let host = host(url).unwrap_or_else(|| url.to_owned());
        if key.is_some() && !private(url) {
            return Err(ProviderError::Insecure(host));
        }
        let tools = tools.iter().map(|tool| {
            let Tool { name, description, arguments, .. } = tool;
            if anthropic {
                json!({ "name": name, "description": description, "input_schema": arguments })
            } else {
                let function =
                    json!({ "name": name, "description": description, "parameters": arguments });
                json!({ "type": "function", "function": function })
            }
        });
        let http = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .http_status_as_error(false)
            // The key is for this address only.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build()
            .into();
        Ok(Self {
            anthropic,
            url: url.to_owned(),
            host,
            model: model.to_owned(),
            key,
            http,
            tools: tools.collect(),
            messages: match anthropic {
                true => Vec::new(),
                false => vec![json!({ "role": "system", "content": system })],
            },
            system,
        })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn say(&mut self, text: &str) {
        self.messages.push(json!({ "role": "user", "content": text }));
    }

    pub fn answer(&mut self, answers: Vec<Answer>) {
        if self.anthropic {
            let results = answers.into_iter().map(|Answer { id, text, failed }| {
                json!({ "type": "tool_result", "tool_use_id": id, "content": text, "is_error": failed })
            });
            let results: Vec<_> = results.collect();
            self.messages.push(json!({ "role": "user", "content": results }));
        } else {
            self.messages.extend(answers.into_iter().map(
                |Answer { id, text, .. }| json!({ "role": "tool", "tool_call_id": id, "content": text }),
            ));
        }
    }

    /// Waits for the model to say something.
    pub fn ask(&mut self, stopped: &dyn Fn() -> bool) -> Result<Reply, ProviderError> {
        let mut attempt = 1;
        loop {
            let wait = match self.send() {
                Ok(reply) => return self.read(&reply),
                Err((Some(wait), _)) if attempt < ATTEMPTS => {
                    wait.max(Duration::from_secs(2_u64.pow(attempt - 1))).min(MAX_WAIT)
                }
                Err((_, error)) => return Err(error),
            };
            attempt += 1;
            let started = Instant::now();
            while started.elapsed() < wait {
                if stopped() {
                    return Err(ProviderError::Stopped);
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// Failing gives how long to wait before trying again, if that could help.
    fn send(&self) -> Result<Value, (Option<Duration>, ProviderError)> {
        let (path, body) = if self.anthropic {
            let body = json!({
                "model": self.model,
                "max_tokens": MAX_TOKENS,
                "system": self.system,
                "tools": self.tools,
                "messages": self.messages,
                // All but the newest messages were sent before.
                "cache_control": { "type": "ephemeral" },
            });
            ("messages", body)
        } else {
            let body = json!({
                "model": self.model,
                "tools": self.tools,
                "messages": self.messages,
            });
            ("chat/completions", body)
        };
        let mut request = self.http.post(format!("{}/{path}", self.url));
        if self.anthropic {
            request = request.header("anthropic-version", "2026-10-21");
        }
        if let Some(key) = &self.key {
            request = match self.anthropic {
                true => request.header("x-api-key", key),
                false => request.header("Authorization", format!("Bearer {key}")),
            };
        }
        let host = || self.host.clone();
        let unreachable = |error: ureq::Error| {
            // Waiting ten minutes again would not help.
            let again = !matches!(error, ureq::Error::Timeout(_) | ureq::Error::HostNotFound);
            let why = error.to_string();
            (again.then_some(Duration::ZERO), ProviderError::Unreachable { host: host(), why })
        };
        let mut response = request.send_json(&body).map_err(unreachable)?;
        let status = response.status();
        let wait = response.headers().get("retry-after").and_then(|value| value.to_str().ok());
        let wait =
            wait.and_then(|value| value.parse().ok()).map_or(Duration::ZERO, Duration::from_secs);
        let text = response.body_mut().read_to_string().map_err(unreachable)?;
        let reply: Value = serde_json::from_str(&text).unwrap_or_default();
        if status.is_success() {
            return Ok(reply);
        }
        if status.as_u16() == 401 {
            return Err((None, ProviderError::BadKey(host())));
        }
        let message = reply["error"]["message"].as_str().or(reply["error"].as_str());
        let why = match message {
            Some(message) => message.chars().take(500).collect(),
            None => status.to_string(),
        };
        let again = matches!(status.as_u16(), 408 | 409 | 429 | 500..);
        Err((again.then_some(wait), ProviderError::Failed { host: host(), why }))
    }

    fn read(&mut self, reply: &Value) -> Result<Reply, ProviderError> {
        let found = if self.anthropic { read_anthropic(reply) } else { read_openai(reply) };
        let Some((message, reply)) = found else {
            let why = "it is not in the expected form".to_owned();
            return Err(ProviderError::Failed { host: self.host.clone(), why });
        };
        self.messages.push(message);
        Ok(reply)
    }
}

fn count(usage: &Value, field: &str) -> u64 {
    usage[field].as_u64().unwrap_or(0)
}

/// The message to repeat next time, and what it says.
fn read_anthropic(reply: &Value) -> Option<(Value, Reply)> {
    let blocks = reply["content"].as_array()?;
    let of = |kind: &'static str| blocks.iter().filter(move |block| block["type"] == kind);
    let text: Vec<_> = of("text").filter_map(|block| block["text"].as_str()).collect();
    let calls = of("tool_use").filter_map(|block| {
        Some(Call {
            id: block["id"].as_str()?.to_owned(),
            tool: block["name"].as_str()?.to_owned(),
            arguments: Ok(block["input"].clone()),
        })
    });
    let usage = &reply["usage"];
    let fields = ["input_tokens", "cache_creation_input_tokens", "output_tokens"];
    let read = Reply {
        text: text.join("\n\n"),
        calls: calls.collect(),
        tokens: fields.iter().map(|field| count(usage, field)).sum(),
        end: match reply["stop_reason"].as_str() {
            Some("max_tokens" | "model_context_window_exceeded") => End::TooLong,
            Some("refusal") => End::Refused,
            _ => End::Done,
        },
    };
    // All of it, as it was.
    Some((json!({ "role": "assistant", "content": blocks }), read))
}

fn read_openai(reply: &Value) -> Option<(Value, Reply)> {
    let choice = reply["choices"].get(0)?;
    let message = choice["message"].as_object()?;
    let text = message.get("content").and_then(Value::as_str).unwrap_or_default();
    let mut given =
        message.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut calls = Vec::new();
    for (index, call) in given.iter_mut().enumerate() {
        // Some programs leave these out.
        if call["id"].as_str().is_none_or(str::is_empty) {
            call["id"] = json!(format!("call_{index}"));
        }
        let arguments = match &call["function"]["arguments"] {
            Value::String(text) if text.trim().is_empty() => Ok(json!({})),
            Value::String(text) => serde_json::from_str(text).map_err(|error| error.to_string()),
            Value::Null => Ok(json!({})),
            other => Ok(other.clone()),
        };
        calls.push(Call {
            id: call["id"].as_str()?.to_owned(),
            tool: call["function"]["name"].as_str()?.to_owned(),
            arguments,
        });
    }
    let usage = &reply["usage"];
    let used = count(usage, "prompt_tokens") + count(usage, "completion_tokens");
    let cached = count(&usage["prompt_tokens_details"], "cached_tokens");
    let end = match choice["finish_reason"].as_str() {
        Some("length") => End::TooLong,
        Some("content_filter") => End::Refused,
        _ if message.get("refusal").is_some_and(Value::is_string) => End::Refused,
        _ => End::Done,
    };
    let mut repeat = json!({ "role": "assistant", "content": text });
    if !given.is_empty() {
        repeat["tool_calls"] = Value::Array(given);
    }
    let tokens = used.saturating_sub(cached);
    Some((repeat, Reply { text: text.to_owned(), calls, tokens, end }))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::tools;

    /// Stands in for a provider. Gives each of `replies` once, and says what it was sent.
    pub fn stand_in(replies: Vec<(u16, Value)>) -> (String, Receiver<(String, Value)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let (send, receive) = channel();
        thread::spawn(move || {
            for (status, reply) in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut head, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    let line = line.to_lowercase();
                    if let Some(value) = line.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    head += &line;
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let _ = send.send((head, serde_json::from_slice(&body).unwrap()));
                let reply = reply.to_string();
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        (url, receive)
    }

    fn chat(url: &str, anthropic: bool, key: Option<&str>) -> Result<Chat, ProviderError> {
        Chat::at(url, anthropic, "model", key.map(Into::into), "Be good".into(), &tools())
    }

    #[test]
    fn talks_to_anthropic() {
        let content = json!([
            { "type": "thinking", "thinking": "", "signature": "abc" },
            { "type": "text", "text": "Looking" },
            { "type": "tool_use", "id": "t1", "name": "read_note", "input": { "path": "a.md" } },
        ]);
        let usage = json!({
            "input_tokens": 5, "cache_creation_input_tokens": 7,
            "cache_read_input_tokens": 100, "output_tokens": 11,
        });
        let (url, sent) = stand_in(vec![
            (200, json!({ "content": content, "stop_reason": "tool_use", "usage": usage })),
            (529, json!({ "error": { "message": "busy" } })),
            (200, json!({ "content": [], "stop_reason": "refusal", "usage": {} })),
        ]);
        let mut chat = chat(&url, true, Some("secret")).unwrap();
        chat.say("Hello");
        let reply = chat.ask(&|| false).unwrap();
        assert_eq!((reply.text.as_str(), reply.tokens, reply.end), ("Looking", 23, End::Done));
        assert_eq!(reply.calls[0].tool, "read_note");
        let (head, body) = sent.recv().unwrap();
        assert!(head.starts_with("post /v1/messages ") && head.contains("x-api-key: secret"));
        assert!(head.contains("anthropic-version: 2026-10-21"));
        assert_eq!(body["system"], "Be good");
        assert_eq!(body["tools"].as_array().unwrap().len(), tools().len());

        chat.answer(vec![Answer { id: "t1".into(), text: "no".into(), failed: true }]);
        assert_eq!(chat.ask(&|| false).unwrap().end, End::Refused);
        sent.recv().unwrap();
        let messages = sent.recv().unwrap().1["messages"].clone();
        // Nothing about what it said has changed, thinking included.
        assert_eq!(messages[1], json!({ "role": "assistant", "content": content }));
        assert_eq!(messages[2]["content"][0]["tool_use_id"], "t1");
        assert_eq!(messages[2]["content"][0]["is_error"], true);
    }

    #[test]
    fn talks_to_the_others() {
        let calls = json!([
            { "id": "c1", "type": "function", "function": { "name": "get_tags", "arguments": "" } },
            { "type": "function", "function": { "name": "search", "arguments": "{oops" } },
        ]);
        let usage = json!({
            "prompt_tokens": 50, "completion_tokens": 8,
            "prompt_tokens_details": { "cached_tokens": 40 },
        });
        let message = json!({ "role": "assistant", "content": null, "tool_calls": calls });
        let (url, sent) = stand_in(vec![
            (
                200,
                json!({ "choices": [{ "message": message, "finish_reason": "tool_calls" }], "usage": usage }),
            ),
            (
                200,
                json!({ "choices": [{ "message": { "content": "Hi" }, "finish_reason": "length" }] }),
            ),
            (401, json!({})),
            (307, json!({})),
            (400, json!({ "error": { "message": "no such model" } })),
            (200, json!("hello")),
        ]);
        let mut chat = chat(&url, false, Some("secret")).unwrap();
        chat.say("Hello");
        let reply = chat.ask(&|| false).unwrap();
        assert_eq!((reply.calls.len(), reply.tokens), (2, 18));
        assert_eq!(reply.calls[0].arguments, Ok(json!({})));
        assert!(reply.calls[1].arguments.is_err());
        assert_ne!(reply.calls[1].id, "");
        let (head, body) = sent.recv().unwrap();
        assert!(head.starts_with("post /v1/chat/completions "));
        assert!(head.contains("authorization: bearer secret"));
        assert_eq!(body["messages"][0], json!({ "role": "system", "content": "Be good" }));

        chat.answer(vec![Answer { id: "c1".into(), text: "[]".into(), failed: false }]);
        let reply = chat.ask(&|| false).unwrap();
        assert_eq!((reply.text.as_str(), reply.end), ("Hi", End::TooLong));
        assert_eq!(sent.recv().unwrap().1["messages"][3]["tool_call_id"], "c1");

        let fails = |chat: &mut Chat| chat.ask(&|| false).err().unwrap().to_string();
        assert!(fails(&mut chat).contains("key"));
        assert!(fails(&mut chat).contains("307"));
        assert!(fails(&mut chat).contains("no such model"));
        assert!(fails(&mut chat).contains("form"));
    }

    #[test]
    fn a_key_is_never_sent_where_others_can_read_it() {
        for url in
            ["http://192.168.0.2/v1", "http://localhost.example.com/v1", "http://example.com/v1"]
        {
            assert!(matches!(chat(url, false, Some("secret")), Err(ProviderError::Insecure(_))));
            assert!(chat(url, false, None).is_ok());
        }
        for url in ["http://localhost:1/v1", "http://127.0.0.1/v1", "https://example.com/v1"] {
            assert!(chat(url, false, Some("secret")).is_ok());
        }
    }
}
