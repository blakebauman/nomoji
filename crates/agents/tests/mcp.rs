//! Agents in other programs, over MCP.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};

use nomoji_agents::{
    AgentConfig, Approve, Host, Permissions, Server, ToolError, Toolbox, relay, save,
};
use nomoji_index::Index;
use nomoji_turn::{Session, TurnState};
use serde_json::{Value, json};

struct TestHost(Arc<Mutex<Session>>);

impl Host for TestHost {
    fn with_session(&self, action: &mut dyn FnMut(&mut Session)) -> Result<(), ToolError> {
        action(&mut self.0.lock().unwrap());
        Ok(())
    }

    fn with_index(&self, query: &mut dyn FnMut(&Index)) -> Result<(), ToolError> {
        let vault = self.0.lock().unwrap().vault().clone();
        query(&Index::build(&vault, &|| true).unwrap());
        Ok(())
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    session: Arc<Mutex<Session>>,
    server: Server,
}

const TOKENS: [(&str, &str); 2] = [("token-a", "a"), ("token-b", "b")];

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        };
        // Bytes that careless handling would change.
        write("Atlas/Overview.md", b"# Atlas\r\n\r\nSee [[Rivals]].\r\nNo newline at the end");
        write("Atlas/Rivals.md", "caf\u{e9} cafe\u{301}\n\n\n".as_bytes());
        write("Atlas/Old.md", b"old\n");
        write("Private/Secret.md", b"hidden\n");
        write("image.png", &[0, 159, 146, 150]);
        let remove = |path: &Path| fs::remove_file(path);
        let mut session = Session::open_with_trash(dir.path(), remove).unwrap();
        let agent = |id: &str, approve| AgentConfig {
            id: id.into(),
            name: id.into(),
            permissions: Permissions {
                read: Vec::new(),
                write: vec!["Atlas/**".into()],
                approve,
                ..Permissions::default()
            },
            model: None,
        };
        let b = Approve { turns: true, ..Approve::default() };
        save(&mut session, &[agent("a", Approve::default()), agent("b", b)]).unwrap();
        let session = Arc::new(Mutex::new(session));
        let toolbox = Toolbox::new(TestHost(session.clone())).without_patience();
        let authenticate = |token: &str| {
            TOKENS.iter().find(|(other, _)| *other == token).map(|(_, agent)| (*agent).to_owned())
        };
        let server = Server::start(Arc::new(toolbox), 0, Arc::new(authenticate)).unwrap();
        Self { dir, session, server }
    }

    /// Sends messages as a program does, over stdio or HTTP, which come to the same.
    fn send(&self, token: &str, messages: &[Value]) -> Vec<Value> {
        let input: String = messages.iter().map(|message| format!("{message}\n")).collect();
        let mut output = Vec::new();
        let find = || Ok((self.server.port(), token.to_owned()));
        relay(input.as_bytes(), &mut output, find).unwrap();
        let output = String::from_utf8(output).unwrap();
        output.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    fn call(&self, tool: &str, given: Value) -> Result<Value, Value> {
        let message = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": given },
        });
        let reply = self.send("token-a", &[message]).remove(0);
        let result = &reply["result"];
        let text = result["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{reply}"));
        let value = serde_json::from_str(text).unwrap();
        if result["isError"] == true { Err(value) } else { Ok(value) }
    }

    /// Every file that is the user's.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.dir.path().to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(self.dir.path()).unwrap().to_str().unwrap();
                if name.starts_with(".nomoji") {
                    continue;
                }
                if path.is_dir() {
                    folders.push(path);
                } else {
                    found.insert(
                        name.replace(std::path::MAIN_SEPARATOR, "/"),
                        fs::read(&path).unwrap(),
                    );
                }
            }
        }
        found
    }

    fn http(&self, head: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.server.port())).unwrap();
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string();
        let request = format!(
            "POST {head}\r\nContent-Type: application/json\r\n\
             Accept: application/json, text/event-stream\r\nConnection: close\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response.split_whitespace().nth(1).unwrap_or("nothing").to_owned()
    }
}

#[test]
fn an_agent_takes_a_turn_and_the_human_reverts_it() {
    let f = Fixture::new();
    let before = f.files();

    let replies = f.send(
        "token-a",
        &[
            json!({
                "jsonrpc": "2.0", "id": 0, "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "test", "version": "1" },
                },
            }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        ],
    );
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(replies[0]["result"]["instructions"].as_str().unwrap().contains("data"));
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), nomoji_agents::tools().len());

    let scope = json!({ "scope": ["Atlas/**"], "intent": "Expand the overview" });
    let turn = f.call("request_turn", scope).unwrap()["turn"].as_str().unwrap().to_owned();
    let read = |name: &str| f.call("read_note", json!({ "path": name })).unwrap();
    let overview = read("Atlas/Overview.md");
    assert_eq!(overview["content"], "# Atlas\r\n\r\nSee [[Rivals]].\r\nNo newline at the end");
    f.call(
        "edit_note",
        json!({
            "path": "Atlas/Overview.md",
            "expected_hash": overview["hash"],
            "edits": [{ "find": "", "replace": "More.\n" }],
        }),
    )
    .unwrap();
    let new = json!({ "path": "Atlas/New/Vendors.md", "content": "# Vendors\n" });
    f.call("create_note", new).unwrap();
    f.call("rename_note", json!({ "path": "Atlas/Rivals.md", "name": "Competitors" })).unwrap();
    f.call(
        "set_frontmatter",
        json!({ "path": "Atlas/Competitors.md", "key": "status", "value": "draft" }),
    )
    .unwrap();
    // These need the user.
    let overview = read("Atlas/Overview.md");
    let asked = [
        f.call("delete_note", json!({ "path": "Atlas/Old.md" })).unwrap(),
        f.call(
            "edit_note",
            json!({
                "path": "Atlas/Overview.md",
                "expected_hash": overview["hash"],
                "edits": [{ "find": "# Atlas", "replace": "# The Atlas" }],
            }),
        )
        .unwrap(),
    ];
    for asked in asked {
        f.session.lock().unwrap().approve(asked["waiting"].as_u64().unwrap(), false).unwrap();
        f.call("check_request", json!({ "request": asked["waiting"] })).unwrap();
    }
    let after = f.files();
    let text = |name: &str| String::from_utf8(after[name].clone()).unwrap();
    assert_eq!(
        text("Atlas/Overview.md"),
        "# The Atlas\r\n\r\nSee [[Competitors]].\r\nNo newline at the end\r\nMore.\n"
    );
    assert!(!after.contains_key("Atlas/Old.md"));
    let memo = json!({ "memo": "## What I did\n\nExpanded it.", "open_questions": ["Prices?"] });
    f.call("complete_turn", memo).unwrap();

    let mut session = f.session.lock().unwrap();
    let waiting = session.unreviewed_turns().unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!((waiting[0].turn.as_str(), waiting[0].state), (&*turn, TurnState::Completed));
    assert!(session.memo(&turn).unwrap().unwrap().contains("Prices?"));
    let plan = session.plan_revert(&turn).unwrap();
    let seen: Vec<_> = plan.files.iter().map(|file| (file.path.clone(), file.current)).collect();
    assert_eq!(session.revert(&turn, &seen, &BTreeMap::new()).unwrap(), []);
    drop(session);
    assert_eq!(f.files(), before);
}

#[test]
fn errors_say_what_is_wrong() {
    let f = Fixture::new();
    let create = json!({ "path": "Atlas/x.md", "content": "" });
    let error = f.call("create_note", create).unwrap_err();
    assert_eq!(error["error"], "noTurn");
    assert!(error["message"].as_str().unwrap().contains("request_turn"));
    let error = f.call("read_note", json!({ "path": "Private/Secret.md" })).unwrap_err();
    assert_eq!(error["error"], "outOfScope");
}

#[test]
fn a_token_stands_for_one_agent() {
    let f = Fixture::new();
    let ask = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "request_turn",
            "arguments": { "scope": ["Atlas/**"], "intent": "x" },
            // Whatever it says it is.
            "_meta": { "agent": "a" },
        },
    });
    // Only `b` needs approval.
    let reply = f.send("token-b", std::slice::from_ref(&ask)).remove(0);
    assert!(reply["result"]["content"][0]["text"].as_str().unwrap().contains("waiting"));
    let actors: Vec<_> =
        f.session.lock().unwrap().approvals().iter().map(|a| a.actor.to_string()).collect();
    assert_eq!(actors, ["agent:b"]);
    for token in ["", "wrong", "token-"] {
        let reply = f.send(token, std::slice::from_ref(&ask)).remove(0);
        assert!(reply["error"]["message"].as_str().unwrap().contains("401"), "{reply}");
    }
}

#[test]
fn web_pages_cannot_use_the_server() {
    let f = Fixture::new();
    let port = f.server.port();
    let token = "Authorization: Bearer token-a";
    let host = format!("Host: 127.0.0.1:{port}");
    assert_eq!(f.http(&format!("/mcp HTTP/1.1\r\n{host}\r\n{token}")), "200");
    assert_eq!(f.http(&format!("/mcp HTTP/1.1\r\n{host}")), "401");
    assert_eq!(f.http(&format!("/ HTTP/1.1\r\n{host}\r\n{token}")), "404");
    // A site whose name leads here.
    assert_eq!(f.http(&format!("/mcp HTTP/1.1\r\nHost: evil.example:{port}\r\n{token}")), "403");
    for origin in ["https://evil.example", "null", &format!("http://127.0.0.1:{port}")] {
        let head = format!("/mcp HTTP/1.1\r\n{host}\r\n{token}\r\nOrigin: {origin}");
        assert_eq!(f.http(&head), "403", "{origin}");
    }
    // From elsewhere on the network it is as if it were not there.
    if let Some(address) = local_address() {
        assert!(TcpStream::connect((address, port)).is_err());
    }
}

/// This computer's address on the network, if it has one. Sends nothing.
fn local_address() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}

#[test]
fn stdio_survives_whatever_comes() {
    let input = "\n{oops\n{\"jsonrpc\":\"2.0\",\"method\":\"x\"}\n\
                 {\"jsonrpc\":\"2.0\",\"id\":\"q\",\"method\":\"x\"}\n";
    let mut output = Vec::new();
    relay(input.as_bytes(), &mut output, || Err("NOMOJI is not running".to_owned())).unwrap();
    let output = String::from_utf8(output).unwrap();
    let replies: Vec<Value> =
        output.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["id"], "q");
    assert_eq!(replies[1]["error"]["message"], "NOMOJI is not running");
}

#[test]
fn it_can_start_and_stop_on_a_thread_of_another_runtime() {
    let runtime = tokio::runtime::Builder::new_multi_thread().build().unwrap();
    let task = runtime.spawn(async { drop(Fixture::new()) });
    runtime.block_on(task).unwrap();
}
