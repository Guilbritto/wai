//! wai's own MCP tools for agents: list, read, open, prompt, cancel, close and settle other
//! sessions, and link a pull request. A session gets them as the stdio server `wai`, which is
//! this binary run as `wai --agent-tools` (the relay); the relay hands each call to the running
//! wai over loopback.

#![cfg_attr(not(test), allow(dead_code))]

use std::sync::LazyLock;

use serde_json::{Value, json};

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
}
