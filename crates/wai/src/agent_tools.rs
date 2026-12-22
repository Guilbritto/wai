//! wai's own MCP tools for agents: list, read, open, prompt, cancel, close and settle other
//! sessions, and link a pull request. A session gets them as the stdio server `wai`, which is
//! this binary run as `wai --agent-tools` (the relay); the relay hands each call to the running
//! wai over loopback.

#![cfg_attr(not(test), allow(dead_code))]

use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use smol::channel::{Receiver, Sender};

/// `<addr>/<token>` of the wai that started the session: where the relay sends its calls.
const VAR: &str = "WAI_AGENT_TOOLS";

/// How long a connection has to send its request line.
const WAIT: Duration = Duration::from_secs(2);

/// What the relay does with one line from the agent.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    /// Nothing to answer: a notification, or a line that is not a request.
    Silent,
    Reply(Value),
    Call {
        id: Value,
        name: String,
        args: Value,
    },
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
    })
}

pub(crate) static TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    let session = json!({"type": "string", "description": "A session id from list_sessions."});
    vec![
        tool(
            "list_sessions",
            "List the sessions open in wai: id, agent, title, state, lifecycle, folder, worktree branch, linked pull request and the session that opened it.",
            json!({}),
            &[],
        ),
        tool(
            "read_session",
            "Read another session's transcript, from an item and at most a number of items, with the total.",
            json!({
                "session": session,
                "from": {"type": "integer", "minimum": 0, "description": "First item, 0 when absent."},
                "limit": {"type": "integer", "minimum": 1, "description": "At most this many items."},
            }),
            &["session"],
        ),
        tool(
            "open_session",
            "Open a new session with the same agent, mode and folder as this one and send it the prompt; answers its id. With a worktree it waits for the user to approve the worktree's setup script.",
            json!({
                "prompt": {"type": "string", "description": "What the new session is asked to do."},
                "title": {"type": "string", "description": "A name for the new session."},
                "worktree": {"type": "boolean", "description": "Start in a new worktree of this session's repository."},
            }),
            &["prompt"],
        ),
        tool(
            "prompt_session",
            "Send a prompt to another session. A session that is working or needs the user gets it queued.",
            json!({"session": session, "text": {"type": "string", "description": "The prompt."}}),
            &["session", "text"],
        ),
        tool(
            "cancel_session",
            "Stop another session's current turn.",
            json!({"session": session}),
            &["session"],
        ),
        tool(
            "close_session",
            "Close another session, as its row's close does. A working session, or one the user is looking at, stays open.",
            json!({"session": session}),
            &["session"],
        ),
        tool(
            "settle_session",
            "Mark a session done, now or when its turn ends. Without a session, this one, when its turn ends.",
            json!({"session": session}),
            &[],
        ),
        tool(
            "link_pr",
            "Link a pull request of the session's repository to a session so wai watches it.",
            json!({
                "pr": {"type": "string", "description": "A pull request number or its GitHub URL."},
                "session": session,
            }),
            &["pr"],
        ),
    ]
});

fn result(id: Value, result: Value) -> Step {
    Step::Reply(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// The MCP answer to one line from the agent.
pub(crate) fn answer(line: &str) -> Step {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Step::Silent;
    };
    let (Some(id), Some(method)) = (
        message.get("id").cloned(),
        message.get("method").and_then(Value::as_str),
    ) else {
        return Step::Silent;
    };
    let params = message.get("params");
    match method {
        "initialize" => {
            let version = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "wai", "version": env!("CARGO_PKG_VERSION")},
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({"tools": *TOOLS})),
        "tools/call" => Step::Call {
            id,
            name: params
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            args: params
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({})),
        },
        _ => Step::Reply(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32601, "message": "Method not found"},
        })),
    }
}

/// One tool call from a session's relay, answered through `reply`.
pub(crate) struct Call {
    pub token: String,
    pub tool: String,
    pub args: Value,
    pub reply: Sender<Result<Value, String>>,
}

/// Listens on a free local port (the address is `127.0.0.1:<port>`); every call comes out of the
/// channel, and its answer goes back once `reply` gets it.
pub(crate) fn serve() -> io::Result<(String, Receiver<Call>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?.to_string();
    let (tx, rx) = smol::channel::unbounded();
    std::thread::Builder::new()
        .name("wai-agent-tools".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || handle(stream, tx));
            }
        })?;
    Ok((addr, rx))
}

/// One `<token> {"tool","args"}` line in, one `{"ok":..}` or `{"error":".."}` line out. A bad or
/// late line closes the connection unanswered.
fn handle(mut stream: TcpStream, calls: Sender<Call>) -> Option<()> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    let mut line = String::new();
    BufReader::new((&stream).take(8 * 1024))
        .read_line(&mut line)
        .ok()?;
    let (token, request) = line.strip_suffix('\n')?.split_once(' ')?;
    let request: Value = serde_json::from_str(request).ok()?;
    let (reply, answer) = smol::channel::bounded(1);
    calls
        .send_blocking(Call {
            token: token.to_string(),
            tool: request.get("tool")?.as_str()?.to_string(),
            args: request.get("args").cloned().unwrap_or_else(|| json!({})),
            reply,
        })
        .ok()?;
    let answer = match answer.recv_blocking().ok()? {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"error": e}),
    };
    writeln!(stream, "{answer}").ok()
}

/// Sends one tool call to the wai at `addr_token` (`WAI_AGENT_TOOLS`' value, `<addr>/<token>`)
/// and waits for its answer: no timeout, wai answers every call.
pub(crate) fn call(addr_token: &str, tool: &str, args: Value) -> Result<Value, String> {
    const GONE: &str = "wai is not running.";
    let (addr, token) = addr_token.split_once('/').ok_or(GONE)?;
    let socket = addr.parse().map_err(|_| GONE)?;
    let mut stream = TcpStream::connect_timeout(&socket, WAIT).map_err(|_| GONE)?;
    let request = json!({"tool": tool, "args": args});
    writeln!(stream, "{token} {request}").map_err(|_| GONE)?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|_| GONE)?;
    let mut answer: Value = serde_json::from_str(&line).map_err(|_| GONE)?;
    if let Some(ok) = answer.get_mut("ok") {
        return Ok(ok.take());
    }
    match answer.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_string()),
        None => Err(GONE.into()),
    }
}

/// `wai --agent-tools`: the session's MCP server on this process's stdio, until the agent closes it.
pub(crate) fn relay() {
    relay_with(io::stdin().lock(), io::stdout(), std::env::var(VAR).ok());
}

/// Answers each line of `stdin` on `stdout`. A tool call runs on its own thread, so a long one
/// never holds up a `ping`; the relay ends at EOF once the calls in flight have answered.
fn relay_with(stdin: impl io::BufRead, stdout: impl io::Write + Send, var: Option<String>) {
    let stdout = Mutex::new(stdout);
    let send = |message: Value| {
        let mut out = stdout.lock().unwrap_or_else(|e| e.into_inner());
        writeln!(out, "{message}").and_then(|()| out.flush()).ok();
    };
    std::thread::scope(|scope| {
        for line in stdin.lines().map_while(Result::ok) {
            match answer(&line) {
                Step::Silent => {}
                Step::Reply(message) => send(message),
                Step::Call { id, name, args } => {
                    let (send, var) = (&send, var.as_deref());
                    scope.spawn(move || {
                        let called = match var {
                            Some(at) => call(at, &name, args),
                            None => Err("wai is not running.".into()),
                        };
                        let (text, is_error) = match called {
                            Ok(Value::String(text)) => (text, false),
                            Ok(Value::Null) => ("ok".into(), false),
                            Ok(value) => (value.to_string(), false),
                            Err(e) => (e, true),
                        };
                        send(json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{"type": "text", "text": text}],
                                "isError": is_error,
                            },
                        }));
                    });
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(line: &str) -> Value {
        match answer(line) {
            Step::Reply(v) => v,
            other => panic!("expected a reply, got {other:?}"),
        }
    }

    #[test]
    fn r06_initialize_echoes_the_version() {
        let v = reply(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        );
        assert_eq!(v["id"], 1);
        assert_eq!(v["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(v["result"]["serverInfo"]["name"], "wai");
        assert!(v["result"]["capabilities"]["tools"].is_object());
        let none = reply(r#"{"jsonrpc":"2.0","id":2,"method":"initialize"}"#);
        assert!(none["result"]["protocolVersion"].is_string());
        assert_eq!(
            answer(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            Step::Silent
        );
        assert_eq!(reply(r#"{"id":3,"method":"ping"}"#)["result"], json!({}));
    }

    #[test]
    fn r06_lists_the_eight_tools() {
        let v = reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
        let names: Vec<_> = v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "list_sessions",
                "read_session",
                "open_session",
                "prompt_session",
                "cancel_session",
                "close_session",
                "settle_session",
                "link_pr"
            ]
        );
        let open = &v["result"]["tools"][2];
        assert!(open["description"].as_str().unwrap().contains("approve"));
    }

    #[test]
    fn r06_open_session_takes_no_agent_mode_or_model() {
        let open = TOOLS.iter().find(|t| t["name"] == "open_session").unwrap();
        let mut keys: Vec<_> = open["inputSchema"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort();
        assert_eq!(keys, ["prompt", "title", "worktree"]);
    }

    #[test]
    fn r06_tools_call_becomes_a_call() {
        let step = answer(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"read_session","arguments":{"session":"s1","limit":2}}}"#,
        );
        assert_eq!(
            step,
            Step::Call {
                id: json!(7),
                name: "read_session".into(),
                args: json!({"session": "s1", "limit": 2}),
            }
        );
        let bare = answer(r#"{"id":8,"method":"tools/call","params":{"name":"list_sessions"}}"#);
        assert_eq!(
            bare,
            Step::Call {
                id: json!(8),
                name: "list_sessions".into(),
                args: json!({}),
            }
        );
    }

    #[test]
    fn r06_unknown_method_is_an_error() {
        let v = reply(r#"{"jsonrpc":"2.0","id":9,"method":"resources/list"}"#);
        assert_eq!(v["id"], 9);
        assert_eq!(v["error"]["code"], -32601);
    }

    #[test]
    fn r06_call_round_trips_over_loopback() {
        let (addr, calls) = serve().unwrap();
        let wai = std::thread::spawn(move || {
            let first = calls.recv_blocking().unwrap();
            assert_eq!(first.token, "tok-1");
            assert_eq!(first.tool, "read_session");
            assert_eq!(first.args, json!({"session": "s1", "from": 2}));
            first.reply.send_blocking(Ok(json!({"total": 5}))).unwrap();
            let second = calls.recv_blocking().unwrap();
            assert_eq!(second.args, json!({}));
            second
                .reply
                .send_blocking(Err("No session s9 is open in wai.".into()))
                .unwrap();
        });
        let at = format!("{addr}/tok-1");
        let ok = call(&at, "read_session", json!({"session": "s1", "from": 2}));
        assert_eq!(ok, Ok(json!({"total": 5})));
        let err = call(&at, "list_sessions", json!({}));
        assert_eq!(err, Err("No session s9 is open in wai.".to_string()));
        wai.join().unwrap();
    }

    #[test]
    fn r06_call_without_wai_says_so() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = free.local_addr().unwrap();
        drop(free);
        let err = call(&format!("{addr}/tok"), "list_sessions", json!({}));
        assert_eq!(err, Err("wai is not running.".to_string()));
        assert_eq!(
            call("garbage", "list_sessions", json!({})),
            Err("wai is not running.".to_string())
        );
    }

    #[test]
    fn r06_server_drops_an_oversized_line() {
        let (addr, calls) = serve().unwrap();
        let mut stream = TcpStream::connect(&addr).unwrap();
        let big = "x".repeat(9 * 1024);
        stream.write_all(format!("tok {big}\n").as_bytes()).unwrap();
        let mut answer = String::new();
        // Closing on unread bytes may reset the connection instead of ending it.
        stream.read_to_string(&mut answer).ok();
        assert_eq!(answer, "");
        assert!(calls.try_recv().is_err());
    }

    fn relay_replies(input: &str, var: Option<String>) -> Vec<Value> {
        let mut out = Vec::new();
        relay_with(input.as_bytes(), &mut out, var);
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn by_id(replies: &[Value], id: i64) -> &Value {
        replies.iter().find(|r| r["id"] == id).unwrap()
    }

    #[test]
    fn r06_relay_answers_a_tool_call() {
        let (addr, calls) = serve().unwrap();
        std::thread::spawn(move || {
            while let Ok(c) = calls.recv_blocking() {
                let answer = match c.tool.as_str() {
                    "list_sessions" => Ok(json!({"sessions": []})),
                    _ => Err("No session s9 is open in wai.".into()),
                };
                assert_eq!(c.token, "tok");
                c.reply.send_blocking(answer).unwrap();
            }
        });
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_sessions","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"read_session","arguments":{"session":"s9"}}}"#,
        ]
        .join("\n");
        let replies = relay_replies(&input, Some(format!("{addr}/tok")));
        assert_eq!(replies.len(), 4);
        assert_eq!(by_id(&replies, 1)["result"]["serverInfo"]["name"], "wai");
        assert_eq!(
            by_id(&replies, 2)["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            8
        );
        let listed = &by_id(&replies, 3)["result"];
        assert_eq!(listed["isError"], false);
        assert_eq!(listed["content"][0]["type"], "text");
        assert_eq!(listed["content"][0]["text"], r#"{"sessions":[]}"#);
        let refused = &by_id(&replies, 4)["result"];
        assert_eq!(refused["isError"], true);
        assert_eq!(
            refused["content"][0]["text"],
            "No session s9 is open in wai."
        );
    }

    #[test]
    fn r06_relay_ends_on_eof() {
        assert!(relay_replies("", None).is_empty());
        let call =
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list_sessions"}}"#;
        let replies = relay_replies(call, None);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0]["result"]["isError"], true);
        assert_eq!(
            replies[0]["result"]["content"][0]["text"],
            "wai is not running."
        );
    }
}
