//! wai's own MCP tools for agents: list, read, open, prompt, cancel, close and settle other
//! sessions, and link a pull request. A session gets them as the stdio server `wai`, which is
//! this binary run as `wai --agent-tools` (the relay); the relay hands each call to the running
//! wai over loopback.

use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Window};
use serde_json::{Value, json};
use smol::channel::{Receiver, Sender};
use wai_agent::{ConfigCategory, McpServer};

use crate::chat::{ChatSession, DraftView};
use crate::workspace::Workspace;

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

/// The running wai's tool server, set by `Workspace::serve_agent_tools`.
pub(crate) struct AgentTools {
    /// `127.0.0.1:<port>`.
    addr: String,
    /// Settings › AI › Tools for Agents.
    pub on: bool,
}

impl Global for AgentTools {}

/// The mode a session runs in: its mode option when the agent has one, else its ACP mode.
pub(crate) fn mode_of(s: &ChatSession) -> Option<String> {
    let option = (s.model.config.iter()).find(|o| o.category == ConfigCategory::Mode);
    match option {
        Some(option) => Some(option.current.clone()),
        None => s.model.current_mode.clone(),
    }
}

/// Adds the session's `wai` server while the switch is on. The token stays out of the arguments.
pub(crate) fn with_tools(mcp: &mut Vec<McpServer>, token: &str, cx: &App) {
    let Some(tools) = cx.try_global::<AgentTools>().filter(|t| t.on) else {
        return;
    };
    let Ok(command) = std::env::current_exe() else {
        return;
    };
    mcp.push(McpServer {
        name: "wai".into(),
        command,
        args: vec!["--agent-tools".into()],
        env: vec![(VAR.into(), format!("{}/{token}", tools.addr))],
    });
}

/// Who a hidden draft starts a session for: `open_session`'s caller, waiting on `reply`.
#[derive(Clone)]
pub(crate) struct Opener {
    pub session: String,
    pub mode: Option<String>,
    pub title: Option<String>,
    pub reply: Sender<Result<Value, String>>,
}

/// The nesting stops at four levels: a caller with three open openers above it is the fourth.
const DEPTH: &str = "Sessions nest at most four levels deep, and this session is on the fourth.";

const SELF: &str = "A session cannot do this to itself.";
const OFF: &str = "Tools for agents are off in wai's settings.";

impl Workspace {
    /// Starts the server the sessions' `wai` relays reach, before any session starts.
    pub fn serve_agent_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (addr, calls) = match serve() {
            Ok(served) => served,
            Err(e) => return eprintln!("wai: sessions cannot reach wai's tools: {e}"),
        };
        cx.set_global(AgentTools {
            addr,
            on: self.settings.agent_tools,
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(call) = calls.recv().await {
                let handled =
                    this.update_in(cx, |this, window, cx| this.agent_tool(call, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// One call from a session, answered on its `reply` now or, for a tool that waits, later.
    pub(crate) fn agent_tool(&mut self, call: Call, window: &mut Window, cx: &mut Context<Self>) {
        let Call {
            token,
            tool,
            args,
            reply,
        } = call;
        if let Some(answer) = self.run_tool(&token, &tool, &args, &reply, window, cx) {
            reply.try_send(answer).ok();
        }
    }

    /// `None`: the tool answers on `reply` itself.
    fn run_tool(
        &mut self,
        token: &str,
        tool: &str,
        args: &Value,
        reply: &Sender<Result<Value, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, String>> {
        if !self.settings.agent_tools {
            return Some(Err(OFF.into()));
        }
        let Some(caller) = (self.sessions.iter())
            .find(|s| s.read(cx).browser_token == token)
            .cloned()
        else {
            return Some(Err("This session is not open in wai.".into()));
        };
        let target = match args.get("session").and_then(Value::as_str) {
            Some(id) => match (self.visible_sessions())
                .find(|s| s.read(cx).id == id)
                .cloned()
            {
                Some(target) => Some(target),
                None => return Some(Err(format!("No session {id} is open in wai."))),
            },
            None => None,
        };
        let number = |key: &str| args.get(key).and_then(Value::as_u64).map(|n| n as usize);
        let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
        let other = || {
            let target = target.clone().ok_or("The session is missing.")?;
            match target == caller {
                true => Err(SELF.to_string()),
                false => Ok(target),
            }
        };
        Some(match tool {
            "list_sessions" => Ok(self.list_for_agent(cx)),
            "read_session" => match target {
                None => Err("The session is missing.".to_string()),
                Some(target) if target.read(cx).unloaded => {
                    target.update(cx, |s, cx| s.load_restored(window, cx));
                    let (from, limit) = (number("from"), number("limit"));
                    self.read_after_load(target, from, limit, reply.clone(), cx);
                    return None;
                }
                Some(target) => self.read_for_agent(&target, number("from"), number("limit"), cx),
            },
            "prompt_session" => other().and_then(|target| match text.trim().is_empty() {
                true => Err("The text is empty.".to_string()),
                false if target.read(cx).unloaded => {
                    target.update(cx, |s, cx| s.prompt_text(text, window, cx));
                    Ok(json!("Sent"))
                }
                false => {
                    let queued = target.update(cx, |s, cx| s.prompt_from_agent(text, cx));
                    Ok(json!(if queued { "Queued" } else { "Sent" }))
                }
            }),
            "cancel_session" => other().map(|target| {
                target.read(cx).stop();
                json!("Cancelled")
            }),
            "close_session" => other().and_then(|target| {
                if target.read(cx).busy() {
                    return Err("That session is working. Cancel its turn first.".into());
                }
                if self.panes.iter().any(|p| p.session() == Some(&target)) {
                    return Err("The user is looking at that session, so it stays open.".into());
                }
                self.archive_session(&target, window, cx);
                Ok(json!("Closed"))
            }),
            "settle_session" => {
                let session = target.clone().unwrap_or_else(|| caller.clone());
                self.settle_for_agent(&session, session == caller, window, cx)
            }
            "open_session" => match self.open_for_agent(&caller, args, reply.clone(), window, cx) {
                Ok(()) => return None,
                Err(e) => Err(e),
            },
            "link_pr" => {
                let session = target.clone().unwrap_or_else(|| caller.clone());
                match self.link_for_agent(session, args, reply.clone(), cx) {
                    Ok(()) => return None,
                    Err(e) => Err(e),
                }
            }
            _ => Err(format!("Unknown tool {tool}.")),
        })
    }

    /// `settle_session`: Done now when `session` is another idle one, else when its turn ends.
    fn settle_for_agent(
        &mut self,
        session: &Entity<ChatSession>,
        caller: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        if session.read(cx).model.lifecycle == crate::lifecycle::Lifecycle::Done {
            return Err("That session is already done.".into());
        }
        if caller || !Self::can_be_done(session.read(cx)) {
            session.update(cx, |s, _| s.settle_at_end = true);
            return Ok(json!("Done when its turn ends"));
        }
        self.mark_done(session, window, cx);
        Ok(json!("Done"))
    }

    /// `open_session`: a draft with no pane starts as the user's own would, with the caller's
    /// agent, folder and mode; `reply` gets the new session's id once it exists, or the error.
    fn open_for_agent(
        &mut self,
        caller: &Entity<ChatSession>,
        args: &Value,
        reply: Sender<Result<Value, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim);
        let Some(prompt) = text("prompt").filter(|p| !p.is_empty()) else {
            return Err("The prompt is empty.".into());
        };
        let (mut above, mut at) = (0, caller.clone());
        while let Some(opener) = at.read(cx).opened_by.clone() {
            let found = self.sessions.iter().find(|s| s.read(cx).id == opener);
            let Some(found) = found else {
                break;
            };
            (above, at) = (above + 1, found.clone());
            if above == 3 {
                return Err(DEPTH.into());
            }
        }
        let (agent, folder, mode) = {
            let s = caller.read(cx);
            (s.agent.clone(), s.cwd.clone(), mode_of(s))
        };
        let by = Opener {
            session: caller.read(cx).id.clone(),
            mode,
            title: text("title").filter(|t| !t.is_empty()).map(str::to_string),
            reply,
        };
        let worktree = args.get("worktree").and_then(Value::as_bool) == Some(true);
        let data = self.draft_data(cx);
        let prompt = prompt.to_string();
        let draft = cx.new(|cx| DraftView::new(agent, folder, data, Some(prompt), window, cx));
        draft.update(cx, |d, _| d.by = Some(by));
        self.drafts.push(draft.clone());
        cx.spawn_in(window, async move |this, cx| {
            // ponytail: polls every 20 ms; the repository read has no end event of its own.
            while draft.read_with(cx, |d, _| d.reading) {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
            }
            this.update_in(cx, |this, window, cx| {
                if worktree {
                    draft.update(cx, |d, cx| d.set_worktree(true, cx));
                    let (on, blocked) = {
                        let d = draft.read(cx);
                        (d.worktree, d.worktree_blocked())
                    };
                    if !on {
                        let error =
                            blocked.unwrap_or("This session's folder is not in a Git repository.");
                        return this.drop_draft(&draft, error.into(), cx);
                    }
                }
                this.send_draft(draft.clone(), window, cx);
                // Nothing started: the draft could not be sent (its agent is not installed).
                if this.drafts.contains(&draft) && draft.read(cx).starting.is_none() {
                    this.drop_draft(&draft, "wai could not start the new session.".into(), cx);
                }
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// `link_pr`: reads the pull request off the UI thread, then links it and answers on `reply`.
    fn link_for_agent(
        &mut self,
        session: Entity<ChatSession>,
        args: &Value,
        reply: Sender<Result<Value, String>>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let given = match args.get("pr") {
            Some(Value::Number(n)) => n.as_u64().map(|n| (None, n)),
            Some(Value::String(text)) => crate::pr::parse_ref(text),
            _ => None,
        };
        let url = matches!(args.get("pr"), Some(Value::String(t)) if t.contains("://"));
        if given.is_none() && !url {
            return Err("The pull request is not a number or a pull request URL.".into());
        }
        let Some(gh) = self.gh.clone() else {
            return Err("Install gh to link a pull request.".into());
        };
        let root = {
            let s = session.read(cx);
            match &s.source_control {
                Some(sc) => sc.read(cx).root.clone(),
                None => s.cwd.clone(),
            }
        };
        let fetch = cx.background_executor().spawn(async move {
            let Some((named, number)) = given else {
                let repo = crate::pr::repo_name(&gh, &root)?;
                return Err(format!("That is not a pull request of {repo}."));
            };
            if let Some(named) = &named {
                let repo = crate::pr::repo_name(&gh, &root)?;
                if !repo.eq_ignore_ascii_case(named) {
                    return Err(format!("That is not a pull request of {repo}."));
                }
            }
            crate::pr::read(&gh, &root, number)
        });
        cx.spawn(async move |this, cx| {
            let answer = match fetch.await {
                Ok(read) => this
                    .update(cx, |this, cx| {
                        let pr = wai_settings::PullRequest {
                            number: read.number,
                            url: read.url,
                            title: read.title,
                            head: read.head,
                            base: read.base,
                            watching: true,
                            ..Default::default()
                        };
                        this.set_pr(&session, Some(pr), cx);
                        json!(format!("Linked #{}", read.number))
                    })
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e),
            };
            reply.try_send(answer).ok();
        })
        .detach();
        Ok(())
    }

    /// `read_session`: as `sessions/read` pages the transcript.
    fn read_for_agent(
        &self,
        target: &Entity<ChatSession>,
        from: Option<usize>,
        limit: Option<usize>,
        cx: &App,
    ) -> Result<Value, String> {
        let (agent, id) = {
            let s = target.read(cx);
            (s.agent.clone(), s.id.clone())
        };
        self.read_session(&agent, &id, from, limit, cx)
    }

    /// Answers `read_session` once the session's replay ended.
    fn read_after_load(
        &self,
        target: Entity<ChatSession>,
        from: Option<usize>,
        limit: Option<usize>,
        reply: Sender<Result<Value, String>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            // ponytail: polls every 20 ms; the load has no end event of its own.
            while target.read_with(cx, |s, _| s.is_loading()) {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
            }
            let answer = this.update(cx, |this, cx| this.read_for_agent(&target, from, limit, cx));
            reply
                .try_send(answer.unwrap_or_else(|e| Err(e.to_string())))
                .ok();
        })
        .detach();
    }

    /// `list_sessions`: the sessions the sidebar lists.
    fn list_for_agent(&self, cx: &App) -> Value {
        let sessions: Vec<_> = (self.visible_sessions())
            .map(|session| {
                let s = session.read(cx);
                let branch = (s.head.as_ref())
                    .filter(|h| h.worktree)
                    .and_then(|h| h.branch.clone());
                json!({
                    "session": s.id,
                    "agent": s.agent,
                    "title": s.model.named_title(),
                    "state": crate::workspace::state_name(s.status()),
                    "lifecycle": crate::lifecycle::name(&s.model.lifecycle),
                    "folder": s.cwd,
                    "branch": branch,
                    "pr": s.pr.as_ref().map(crate::pr::ext_json),
                    "opened_by": s.opened_by,
                })
            })
            .collect();
        json!({"sessions": sessions})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    use crate::chat::ChatSession;
    #[cfg(unix)]
    use crate::workspace::Workspace;
    #[cfg(unix)]
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    #[cfg(unix)]
    use wai_settings::AppState;

    #[cfg(unix)]
    use crate::chat::model::ScriptChoice;
    #[cfg(unix)]
    use crate::chat::{ChatItem, TurnState};
    #[cfg(unix)]
    use crate::workspace::tests::{
        fake_settings, launch, open, open_at, saved, start_now, wait_until,
    };
    #[cfg(unix)]
    use gpui_kit::test::TestWindowExt as _;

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

    /// A workspace serving the tools, the switch `on` or off.
    #[cfg(unix)]
    fn serving<'a>(
        flags: &str,
        on: bool,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let mut settings = fake_settings(flags);
        settings.agent_tools = on;
        let (workspace, cx) = open(cx, settings);
        serve_tools(&workspace, cx);
        (workspace, cx)
    }

    #[cfg(unix)]
    fn serve_tools(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.serve_agent_tools(window, cx)));
    }

    #[cfg(unix)]
    fn token_of(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
        session.read_with(cx, |s, _| s.browser_token.clone())
    }

    /// Prompts `session` and waits for the agent's answer to it.
    #[cfg(unix)]
    fn reply_to(session: &Entity<ChatSession>, text: &str, cx: &mut VisualTestContext) -> String {
        assert!(session.update(cx, |s, cx| s.send_settled(text, cx)));
        let last = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| match (&s.model.state, s.model.items.last()) {
                (TurnState::Idle, Some(ChatItem::Agent { text })) => Some(text.clone()),
                _ => None,
            })
        };
        wait_until(cx, "the answer", |cx| last(cx).is_some());
        last(cx).unwrap()
    }

    #[cfg(unix)]
    fn wai_list() -> String {
        format!("mcp:wai={}", std::env::current_exe().unwrap().display())
    }

    /// A draft's start, an extension's start, a restored session once loaded and a fork each hand
    /// the agent the server; its address and token are in the environment, not the arguments.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_sessions_get_the_wai_server_when_on(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        let state = AppState {
            open_sessions: vec![saved("fake", "abc", 0)],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        cx.executor().allow_parking(); // the fake agent is a real process
        let mut settings = fake_settings("--echo-mcp");
        settings.agent_tools = true;
        let (workspace, cx) = open_at(cx, settings, Some(path));
        serve_tools(&workspace, cx);
        launch(&workspace, cx);

        cx.simulate_keystrokes("secondary-n");
        cx.simulate_input("hi");
        cx.simulate_keystrokes("enter");
        wait_until(cx, "the draft's session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 2)
        });
        let drafted = workspace.read_with(cx, |w, _| w.sessions[1].clone());
        wait_until(cx, "its answer", |cx| {
            drafted.read_with(cx, |s, _| {
                matches!(s.model.items.last(), Some(ChatItem::Agent { .. }))
            })
        });
        let answer = drafted.read_with(cx, |s, _| s.model.items.last().cloned());
        assert_eq!(answer, Some(ChatItem::Agent { text: wai_list() }));

        let restored = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        wait_until(cx, "the replay", |cx| {
            restored.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && !s.model.items.is_empty()
            })
        });
        assert_eq!(reply_to(&restored, "again", cx), wai_list());

        let ext = wai_ext::ExtId::new("opener").unwrap();
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.start_session(
                    "fake".into(),
                    None,
                    false,
                    Some((ext, None, true)),
                    window,
                    cx,
                )
            })
        });
        wait_until(cx, "the extension's session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 3)
        });
        let by_ext = workspace.read_with(cx, |w, _| w.sessions[2].clone());
        assert_eq!(reply_to(&by_ext, "hi", cx), wai_list());

        let (id, cwd) = drafted.read_with(cx, |s, _| (s.id.clone(), s.cwd.clone()));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.fork("fake".into(), id, None, cwd, window, cx))
        });
        wait_until(cx, "the fork", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 4)
        });
        let fork = workspace.read_with(cx, |w, _| w.sessions[3].clone());
        wait_until(cx, "the fork's replay", |cx| {
            fork.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && !s.model.items.is_empty()
            })
        });
        assert_eq!(reply_to(&fork, "hi", cx), wai_list());

        let token = token_of(&drafted, cx);
        let (servers, addr) = cx.update(|_, cx| {
            let mut servers = Vec::new();
            with_tools(&mut servers, &token, cx);
            (servers, cx.global::<AgentTools>().addr.clone())
        });
        let [server] = servers.as_slice() else {
            panic!("one server: {servers:?}")
        };
        assert_eq!(server.args, ["--agent-tools"]);
        assert_eq!(
            server.env,
            [("WAI_AGENT_TOOLS".to_string(), format!("{addr}/{token}"))]
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_no_wai_server_when_off(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--echo-mcp", false, cx);
        let session = start_now(&workspace, cx);
        assert_eq!(reply_to(&session, "hi", cx), "mcp:");
        let token = token_of(&session, cx);
        let servers = cx.update(|_, cx| {
            let mut servers = Vec::new();
            with_tools(&mut servers, &token, cx);
            servers
        });
        assert!(servers.is_empty(), "{servers:?}");
    }

    /// A tool call the app's way: over the real server, from a thread, as the relay does. The
    /// answer comes on the channel.
    #[cfg(unix)]
    fn tool_later(
        token: &str,
        name: &str,
        args: Value,
        cx: &mut VisualTestContext,
    ) -> std::sync::mpsc::Receiver<Result<Value, String>> {
        let addr = cx.update(|_, cx| cx.global::<AgentTools>().addr.clone());
        let (at, owned) = (format!("{addr}/{token}"), name.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(call(&at, &owned, args)).ok());
        rx
    }

    /// A tool call the app's way, waited for.
    #[cfg(unix)]
    pub(crate) fn tool(
        _workspace: &Entity<Workspace>,
        token: &str,
        name: &str,
        args: Value,
        cx: &mut VisualTestContext,
    ) -> Result<Value, String> {
        let rx = tool_later(token, name, args, cx);
        let mut answer = None;
        wait_until(cx, name, |_| {
            answer = answer.take().or(rx.try_recv().ok());
            answer.is_some()
        });
        answer.unwrap()
    }

    #[cfg(unix)]
    fn ids(list: &Value) -> Vec<&str> {
        list["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["session"].as_str().unwrap())
            .collect()
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_calls_are_refused_when_off(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let session = start_now(&workspace, cx);
        let token = token_of(&session, cx);
        assert!(tool(&workspace, &token, "list_sessions", json!({}), cx).is_ok());
        workspace.update(cx, |w, _| w.settings.agent_tools = false);
        assert_eq!(
            tool(&workspace, &token, "list_sessions", json!({}), cx),
            Err("Tools for agents are off in wai's settings.".to_string())
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_unknown_token_is_refused(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        start_now(&workspace, cx);
        assert_eq!(
            tool(&workspace, "no-such-token", "list_sessions", json!({}), cx),
            Err("This session is not open in wai.".to_string())
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_list_sessions_has_every_listed_session(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let first = start_now(&workspace, cx);
        let second = start_now(&workspace, cx);
        let third = start_now(&workspace, cx);
        let id_of = |s: &Entity<ChatSession>, cx: &mut VisualTestContext| {
            s.read_with(cx, |s, _| s.id.clone())
        };
        let (first_id, second_id, third_id) =
            (id_of(&first, cx), id_of(&second, cx), id_of(&third, cx));
        let folder = std::env::temp_dir().join("wai-r06-worktree");
        second.update(cx, |s, cx| {
            s.rename(Some("Fix the build".into()), cx);
            s.head = Some(crate::git::Head {
                root: folder.clone(),
                folder: std::env::temp_dir(),
                branch: Some("feat/fix-build".into()),
                worktree: true,
            });
            s.pr = Some(wai_settings::PullRequest {
                number: 42,
                url: "https://github.com/acme/app/pull/42".into(),
                title: "Fix the build".into(),
                ..Default::default()
            });
            s.opened_by = Some(first_id.clone());
            s.cwd = folder.clone();
        });
        let token = token_of(&second, cx);
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        assert_eq!(ids(&list), [&first_id, &second_id, &third_id]);
        let entries = list["sessions"].as_array().unwrap();
        assert_eq!(entries[1]["agent"], "fake");
        assert_eq!(entries[1]["title"], "Fix the build");
        assert_eq!(entries[1]["state"], "idle");
        assert_eq!(entries[1]["lifecycle"], "active");
        assert_eq!(entries[1]["folder"], folder.to_str().unwrap());
        assert_eq!(entries[1]["branch"], "feat/fix-build");
        assert_eq!(entries[1]["pr"]["number"], 42);
        assert_eq!(
            entries[1]["pr"]["url"],
            "https://github.com/acme/app/pull/42"
        );
        assert_eq!(entries[1]["opened_by"], first_id);
        for plain in [&entries[0], &entries[2]] {
            assert_eq!(plain["agent"], "fake");
            assert_eq!(plain["state"], "idle");
            assert_eq!(plain["lifecycle"], "active");
            assert_eq!(
                plain["folder"],
                crate::sidebar::canonical(&std::env::temp_dir())
                    .to_str()
                    .unwrap()
            );
            assert!(plain["branch"].is_null() && plain["pr"].is_null());
            assert!(plain["opened_by"].is_null());
        }

        use crate::lifecycle::Lifecycle;
        for (state, lifecycle, words) in [
            (TurnState::Working, Lifecycle::Active, ("working", "active")),
            (
                TurnState::NeedsYou,
                Lifecycle::Active,
                ("needs_you", "active"),
            ),
            (
                TurnState::Error("x".into()),
                Lifecycle::Active,
                ("error", "active"),
            ),
            (
                TurnState::Idle,
                Lifecycle::Snoozed {
                    until: i64::MAX,
                    at: 0,
                },
                ("idle", "snoozed"),
            ),
            (TurnState::Idle, Lifecycle::Done, ("idle", "done")),
        ] {
            third.update(cx, |s, _| {
                s.model.state = state;
                s.model.lifecycle = lifecycle;
            });
            let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
            let entry = listed(&list, &third_id);
            assert_eq!(
                (entry["state"].clone(), entry["lifecycle"].clone()),
                (json!(words.0), json!(words.1))
            );
        }
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_hidden_session_is_neither_listed_nor_reached(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let hidden = start_now(&workspace, cx);
        let id = hidden.read_with(cx, |s, _| s.id.clone());
        let ext = wai_ext::ExtId::new("opener").unwrap();
        workspace.update(cx, |w, _| {
            w.hidden.insert(hidden.entity_id(), ext);
        });
        let token = token_of(&caller, cx);
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        assert_eq!(list["sessions"].as_array().unwrap().len(), 1);
        assert!(!ids(&list).contains(&id.as_str()));
        for name in [
            "read_session",
            "prompt_session",
            "cancel_session",
            "close_session",
            "settle_session",
            "link_pr",
        ] {
            let args = json!({"session": id, "text": "hi", "pr": "1"});
            assert_eq!(
                tool(&workspace, &token, name, args, cx),
                Err(format!("No session {id} is open in wai.")),
                "{name}"
            );
        }
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_unknown_session_is_refused(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let session = start_now(&workspace, cx);
        let token = token_of(&session, cx);
        assert_eq!(
            tool(
                &workspace,
                &token,
                "read_session",
                json!({"session": "s9"}),
                cx
            ),
            Err("No session s9 is open in wai.".to_string())
        );
    }

    /// `abc` on screen and `def` saved but not loaded, with tools on.
    #[cfg(unix)]
    fn restored<'a>(
        flags: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        &'a mut VisualTestContext,
        String,
        tempfile::TempDir,
    ) {
        restored_as(["abc", "def"], flags, cx)
    }

    /// `restored` with the saved sessions' ids chosen.
    #[cfg(unix)]
    fn restored_as<'a>(
        ids: [&str; 2],
        flags: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        &'a mut VisualTestContext,
        String,
        tempfile::TempDir,
    ) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let state = AppState {
            open_sessions: vec![
                saved("fake", ids[0], 0),
                saved("fake", ids[1], crate::workspace::MAX_PANES),
            ],
            ..AppState::default()
        };
        state.save(&path).unwrap();
        let mut settings = fake_settings(flags);
        settings.agent_tools = true;
        let (workspace, cx) = open_at(cx, settings, Some(path));
        serve_tools(&workspace, cx);
        launch(&workspace, cx);
        let shown = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        wait_until(cx, "the replay", |cx| {
            shown.read_with(cx, |s, _| {
                s.model.state == TurnState::Idle && !s.model.items.is_empty()
            })
        });
        let token = token_of(&shown, cx);
        (workspace, cx, token, dir)
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_read_session_pages_the_transcript(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let reader = start_now(&workspace, cx);
        let read = start_now(&workspace, cx);
        reply_to(&read, "one", cx);
        reply_to(&read, "two", cx);
        let id = read.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&reader, cx);

        let all = tool(
            &workspace,
            &token,
            "read_session",
            json!({"session": id}),
            cx,
        )
        .unwrap();
        assert_eq!(all["total"], 4);
        let texts: Vec<_> = all["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["text"].as_str().unwrap())
            .collect();
        assert_eq!(
            texts,
            [
                "one",
                "Hello from fake agent",
                "two",
                "Hello from fake agent"
            ]
        );

        let args = json!({"session": id, "from": 2, "limit": 1});
        let page = tool(&workspace, &token, "read_session", args, cx).unwrap();
        assert_eq!(page["total"], 4);
        assert_eq!(page["items"], json!([{"kind": "user", "text": "two"}]));
        let args = json!({"session": id, "from": 0, "limit": 1});
        let first = tool(&workspace, &token, "read_session", args, cx).unwrap();
        assert_eq!(first["items"], json!([{"kind": "user", "text": "one"}]));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_read_session_loads_an_unloaded_session(cx: &mut TestAppContext) {
        let (workspace, cx, token, _dir) = restored("", cx);
        let off = workspace.read_with(cx, |w, _| w.sessions[1].clone());
        assert!(off.read_with(cx, |s, _| s.unloaded));
        let page = tool(
            &workspace,
            &token,
            "read_session",
            json!({"session": "def"}),
            cx,
        )
        .unwrap();
        assert_eq!(page["total"], 2);
        assert_eq!(
            page["items"][0],
            json!({"kind": "user", "text": "previous prompt"})
        );
        assert_eq!(
            page["items"][1],
            json!({"kind": "agent", "text": "previous answer"})
        );
        assert!(!off.read_with(cx, |s, _| s.unloaded));
    }

    #[cfg(unix)]
    fn prompts(file: &std::path::Path) -> Vec<String> {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        text.lines().map(str::to_string).collect()
    }

    #[cfg(unix)]
    fn prompt_flags(dir: &tempfile::TempDir, more: &str) -> (String, std::path::PathBuf) {
        let file = dir.path().join("prompts");
        let flags = format!("{more} --prompt-file {}", wai_agent::quote(&file));
        (flags, file)
    }

    #[cfg(unix)]
    fn working(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
        assert!(session.update(cx, |s, cx| s.send_settled("first", cx)));
        wait_until(cx, "the turn", |cx| {
            session.read_with(cx, |s, _| s.model.in_turn)
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_prompt_idle_session_sends(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "");
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);

        let answer = tool(
            &workspace,
            &token,
            "prompt_session",
            json!({"session": id, "text": "do the thing"}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Sent")));
        wait_until(cx, "the prompt", |_| !prompts(&file).is_empty());
        assert_eq!(prompts(&file), ["do the thing"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_prompt_busy_session_queues(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "--chunk-delay-ms 300");
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);
        working(&target, cx);

        let answer = tool(
            &workspace,
            &token,
            "prompt_session",
            json!({"session": id, "text": "after that"}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Queued")));
        assert_eq!(prompts(&file), ["first"]);
        wait_until(cx, "the queued prompt", |_| prompts(&file).len() == 2);
        assert_eq!(prompts(&file), ["first", "after that"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_prompt_waiting_session_queues(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "--ask-permission");
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);
        assert!(target.update(cx, |s, cx| s.send_settled("first", cx)));
        wait_until(cx, "the request", |cx| {
            target.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });

        let answer = tool(
            &workspace,
            &token,
            "prompt_session",
            json!({"session": id, "text": "after that"}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Queued")));
        assert_eq!(prompts(&file), ["first"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_prompt_unloaded_session_loads_then_sends(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "");
        let (workspace, cx, token, _dir) = restored(&flags, cx);
        let off = workspace.read_with(cx, |w, _| w.sessions[1].clone());
        assert!(off.read_with(cx, |s, _| s.unloaded));

        let answer = tool(
            &workspace,
            &token,
            "prompt_session",
            json!({"session": "def", "text": "later"}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Sent")));
        wait_until(cx, "the prompt", |_| !prompts(&file).is_empty());
        assert_eq!(prompts(&file), ["later"]);
        assert!(!off.read_with(cx, |s, _| s.unloaded));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_session_cannot_target_itself(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let session = start_now(&workspace, cx);
        let id = session.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&session, cx);
        for name in ["prompt_session", "cancel_session", "close_session"] {
            let answer = tool(
                &workspace,
                &token,
                name,
                json!({"session": id, "text": "hi"}),
                cx,
            );
            assert_eq!(
                answer,
                Err("A session cannot do this to itself.".to_string()),
                "{name}"
            );
        }
        workspace.read_with(cx, |w, _| assert_eq!(w.sessions.len(), 1));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_queued_prompt_stays_when_the_agent_exits(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "--chunk-delay-ms 1500 --crash-after 1");
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);
        working(&target, cx);

        let answer = tool(
            &workspace,
            &token,
            "prompt_session",
            json!({"session": id, "text": "after that"}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Queued")));
        wait_until(cx, "the exit", |cx| {
            target.read_with(cx, |s, cx| s.unsent_text(cx).is_some())
        });
        assert_eq!(
            target.read_with(cx, |s, cx| s.unsent_text(cx)),
            Some("after that".to_string())
        );
        assert_eq!(prompts(&file), ["first"]);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_cancel_stops_the_turn(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--chunk-delay-ms 1500", true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);
        working(&target, cx);

        let answer = tool(
            &workspace,
            &token,
            "cancel_session",
            json!({"session": id}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Cancelled")));
        wait_until(cx, "the turn to stop", |cx| {
            target.read_with(cx, |s, _| s.model.state == TurnState::Idle)
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_close_archives_like_the_row(cx: &mut TestAppContext) {
        let cwd = wai_agent::quote(std::env::temp_dir());
        let flags = format!("--sessions 2 --sessions-cwd {cwd}");
        let (workspace, cx, token, dir) = restored_as(["session-0", "session-1"], &flags, cx);
        let listed = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, _| {
                w.history_rows().iter().any(|r| r.id == "session-1")
            })
        };
        workspace.update(cx, |w, _| w.history.retain(|(_, r)| r.id != "session-1"));
        assert!(!listed(&workspace, cx));

        let answer = tool(
            &workspace,
            &token,
            "close_session",
            json!({"session": "session-1"}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Closed")));
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        assert_eq!(ids(&list), ["session-0"]);
        workspace.update(cx, |w, cx| w.refresh_history(cx));
        wait_until(cx, "the history", |cx| listed(&workspace, cx));
        let kept = AppState::load(&dir.path().join("state.json")).open_sessions;
        assert_eq!(
            kept.iter()
                .map(|s| s.session_id.as_str())
                .collect::<Vec<_>>(),
            ["session-0"]
        );
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_close_refuses_the_session_on_screen(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);
        workspace.read_with(cx, |w, _| {
            assert!(w.panes.iter().any(|p| p.session() == Some(&target)))
        });

        let answer = tool(
            &workspace,
            &token,
            "close_session",
            json!({"session": id}),
            cx,
        );
        assert_eq!(
            answer,
            Err("The user is looking at that session, so it stays open.".to_string())
        );
        workspace.read_with(cx, |w, _| assert_eq!(w.sessions.len(), 2));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_close_refuses_a_working_session(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--chunk-delay-ms 1500", true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);
        working(&target, cx);

        let answer = tool(
            &workspace,
            &token,
            "close_session",
            json!({"session": id}),
            cx,
        );
        assert_eq!(
            answer,
            Err("That session is working. Cancel its turn first.".to_string())
        );
        workspace.read_with(cx, |w, _| assert_eq!(w.sessions.len(), 2));
    }

    #[cfg(unix)]
    fn lifecycle(
        session: &Entity<ChatSession>,
        cx: &mut VisualTestContext,
    ) -> crate::lifecycle::Lifecycle {
        session.read_with(cx, |s, _| s.model.lifecycle)
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_settle_self_at_turn_end(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--chunk-delay-ms 600", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        working(&caller, cx);

        let answer = tool(&workspace, &token, "settle_session", json!({}), cx);
        assert_eq!(answer, Ok(json!("Done when its turn ends")));
        assert_eq!(lifecycle(&caller, cx), crate::lifecycle::Lifecycle::Active);
        wait_until(cx, "the turn end", |cx| {
            lifecycle(&caller, cx) == crate::lifecycle::Lifecycle::Done
        });
        assert!(caller.read_with(cx, |s, _| s.model.state == TurnState::Idle));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_settle_other_now_or_at_turn_end(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--chunk-delay-ms 600", true, cx);
        let caller = start_now(&workspace, cx);
        let idle = start_now(&workspace, cx);
        let busy = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        working(&busy, cx);
        let id = |s: &Entity<ChatSession>, cx: &mut VisualTestContext| {
            s.read_with(cx, |s, _| s.id.clone())
        };

        let (idle_id, busy_id) = (id(&idle, cx), id(&busy, cx));
        tool(
            &workspace,
            &token,
            "settle_session",
            json!({"session": idle_id}),
            cx,
        )
        .unwrap();
        assert_eq!(lifecycle(&idle, cx), crate::lifecycle::Lifecycle::Done);

        let answer = tool(
            &workspace,
            &token,
            "settle_session",
            json!({"session": busy_id}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Done when its turn ends")));
        assert_eq!(lifecycle(&busy, cx), crate::lifecycle::Lifecycle::Active);
        wait_until(cx, "the turn end", |cx| {
            lifecycle(&busy, cx) == crate::lifecycle::Lifecycle::Done
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_settle_waiting_session_at_turn_end(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--ask-permission", true, cx);
        let caller = start_now(&workspace, cx);
        let waiting = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        assert!(waiting.update(cx, |s, cx| s.send_settled("edit", cx)));
        wait_until(cx, "the request", |cx| {
            waiting.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
        });
        let id = waiting.read_with(cx, |s, _| s.id.clone());

        let answer = tool(
            &workspace,
            &token,
            "settle_session",
            json!({"session": id}),
            cx,
        );
        assert_eq!(answer, Ok(json!("Done when its turn ends")));
        assert_eq!(lifecycle(&waiting, cx), crate::lifecycle::Lifecycle::Active);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_settle_done_session_changes_nothing(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        target.update(cx, |s, cx| {
            s.set_lifecycle(crate::lifecycle::Lifecycle::Done, cx)
        });
        let rev = target.read_with(cx, |s, _| s.model.lifecycle_rev);

        let answer = tool(
            &workspace,
            &token,
            "settle_session",
            json!({"session": id}),
            cx,
        );
        assert_eq!(answer, Err("That session is already done.".to_string()));
        assert_eq!(lifecycle(&target, cx), crate::lifecycle::Lifecycle::Done);
        assert_eq!(target.read_with(cx, |s, _| s.model.lifecycle_rev), rev);
        assert!(!target.read_with(cx, |s, _| s.settle_at_end));
    }

    #[cfg(unix)]
    fn pr_gh(dir: &std::path::Path) -> std::path::PathBuf {
        let gh = crate::pr::tests::fake_gh(dir);
        let view = r#"{"number":41,"url":"https://github.com/o/r/pull/41","title":"Retry","state":"OPEN","headRefName":"feat/x","baseRefName":"main","headRefOid":"abc","mergeable":"MERGEABLE","reviewDecision":"","statusCheckRollup":[],"reviews":[],"comments":[]}"#;
        crate::pr::tests::answer(dir, "pr_view", view, "", 0);
        crate::pr::tests::answer(dir, "api", "[]", "", 0);
        crate::pr::tests::answer(dir, "repo_view", "o/r\n", "", 0);
        gh
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_link_pr_links_and_tags_the_row(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let gh = pr_gh(dir.path());
        let (workspace, cx) = serving("", true, cx);
        workspace.update(cx, |w, _| w.gh = Some(gh));
        let caller = start_now(&workspace, cx);
        let target = start_now(&workspace, cx);
        let id = target.read_with(cx, |s, _| s.id.clone());
        let token = token_of(&caller, cx);

        tool(
            &workspace,
            &token,
            "link_pr",
            json!({"session": id, "pr": 41}),
            cx,
        )
        .unwrap();
        let pr = target.read_with(cx, |s, _| s.pr.clone().unwrap());
        assert_eq!((pr.number, pr.watching), (41, true));
        assert_eq!(crate::pr::row(&pr).tag, "#41");
        assert!(caller.read_with(cx, |s, _| s.pr.is_none()));

        tool(
            &workspace,
            &token,
            "link_pr",
            json!({"pr": "https://github.com/o/r/pull/41"}),
            cx,
        )
        .unwrap();
        let pr = caller.read_with(cx, |s, _| s.pr.clone().unwrap());
        assert_eq!(pr.number, 41);
        assert_eq!(crate::pr::row(&pr).tag, "#41");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_link_pr_refuses_another_repo(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let gh = pr_gh(dir.path());
        let (workspace, cx) = serving("", true, cx);
        workspace.update(cx, |w, _| w.gh = Some(gh));
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);

        let answer = tool(
            &workspace,
            &token,
            "link_pr",
            json!({"pr": "https://github.com/other/thing/pull/41"}),
            cx,
        );
        assert_eq!(
            answer,
            Err("That is not a pull request of o/r.".to_string())
        );
        for url in [
            "https://github.com/other/thing/pull/41/files",
            "https://github.com/o/r/issues/41",
            "https://gitlab.com/o/r/-/merge_requests/41",
        ] {
            let answer = tool(&workspace, &token, "link_pr", json!({"pr": url}), cx);
            assert_eq!(
                answer,
                Err("That is not a pull request of o/r.".to_string()),
                "{url}"
            );
        }
        assert!(caller.read_with(cx, |s, _| s.pr.is_none()));
    }

    #[cfg(unix)]
    fn listed<'a>(list: &'a Value, id: &str) -> &'a Value {
        let all = list["sessions"].as_array().unwrap();
        all.iter().find(|e| e["session"] == id).expect("listed")
    }

    #[cfg(unix)]
    fn opened_id(answer: Result<Value, String>) -> String {
        answer.unwrap()["session"].as_str().unwrap().to_string()
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_open_session_starts_with_the_callers_agent_and_folder(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "");
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        let (agent, folder, caller_id) =
            caller.read_with(cx, |s, _| (s.agent.clone(), s.cwd.clone(), s.id.clone()));

        let id = opened_id(tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "look into it"}),
            cx,
        ));
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        let child = listed(&list, &id);
        assert_eq!(child["agent"], json!(agent));
        assert_eq!(child["folder"], json!(folder));
        assert_eq!(child["opened_by"], json!(caller_id));
        wait_until(cx, "the prompt", |_| !prompts(&file).is_empty());
        assert_eq!(prompts(&file), ["look into it"]);
        workspace.read_with(cx, |w, _| assert!(w.drafts.is_empty()));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_open_session_takes_the_title(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);

        let id = opened_id(tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "go", "title": "Check the logs"}),
            cx,
        ));
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        assert_eq!(listed(&list, &id)["title"], json!("Check the logs"));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_open_session_keeps_the_screen(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        let screen = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
            let panes = workspace.read_with(cx, |w, _| {
                let shown: Vec<_> = w.panes.iter().map(|p| p.session().cloned()).collect();
                (shown, w.focused_pane)
            });
            (panes, cx.update(|window, cx| window.focused(cx)))
        };
        let before = screen(&workspace, cx);

        opened_id(tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "go"}),
            cx,
        ));
        assert_eq!(screen(&workspace, cx), before);
        workspace.read_with(cx, |w, _| assert_eq!(w.sessions.len(), 2));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_two_open_sessions_at_once(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        let addr = cx.update(|_, cx| cx.global::<AgentTools>().addr.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        for prompt in ["one", "two"] {
            let (at, tx) = (format!("{addr}/{token}"), tx.clone());
            std::thread::spawn(move || {
                tx.send(call(&at, "open_session", json!({"prompt": prompt})))
                    .ok();
            });
        }
        let mut answers = Vec::new();
        wait_until(cx, "both answers", |_| {
            answers.extend(rx.try_iter());
            answers.len() == 2
        });
        let opened: Vec<_> = answers.into_iter().map(opened_id).collect();
        assert_ne!(opened[0], opened[1]);
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        assert!(opened.iter().all(|id| ids(&list).contains(&id.as_str())));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_failed_open_answers_the_error_and_leaves_no_draft(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        let gone = std::env::temp_dir().join("wai-r06-no-such-folder");
        caller.update(cx, |s, _| s.cwd = gone.clone());

        let answer = tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "go"}),
            cx,
        );
        assert_eq!(
            answer,
            Err(format!(
                "The folder {} no longer exists.",
                wai_settings::shown(&gone)
            ))
        );
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert_eq!(w.sessions.len(), 1);
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_child_runs_in_the_openers_mode(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (flags, file) = prompt_flags(&dir, "");
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        caller.update(cx, |s, cx| s.set_mode("plan".into(), cx));
        wait_until(cx, "the mode", |cx| {
            caller.read_with(cx, |s, _| s.mode_settled())
        });
        assert_eq!(caller.read_with(cx, |s, _| mode_of(s)), Some("plan".into()));

        let id = opened_id(tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "plan it"}),
            cx,
        ));
        wait_until(cx, "the prompt", |_| !prompts(&file).is_empty());
        let child = workspace.read_with(cx, |w, cx| {
            (w.sessions.iter())
                .find(|c| c.read(cx).id == id)
                .cloned()
                .expect("the child")
        });
        assert_eq!(child.read_with(cx, |s, _| mode_of(s)), Some("plan".into()));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_refused_mode_ends_the_child(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let reject = dir.path().join("reject");
        let (flags, file) = prompt_flags(
            &dir,
            &format!("--reject-mode-file {}", wai_agent::quote(&reject)),
        );
        let (workspace, cx) = serving(&flags, true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        caller.update(cx, |s, cx| s.set_mode("plan".into(), cx));
        wait_until(cx, "the mode", |cx| {
            caller.read_with(cx, |s, _| s.mode_settled())
        });
        std::fs::write(&reject, "").unwrap();

        let answer = tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "plan it"}),
            cx,
        );
        assert_eq!(
            answer,
            Err("wai could not start the new session in this session's mode.".to_string())
        );
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert_eq!(w.sessions.len(), 1);
        });
        assert!(prompts(&file).is_empty());
    }

    #[cfg(unix)]
    fn child_of(
        workspace: &Entity<Workspace>,
        id: &str,
        cx: &mut VisualTestContext,
    ) -> Entity<ChatSession> {
        workspace.read_with(cx, |w, cx| {
            (w.sessions.iter())
                .find(|c| c.read(cx).id == id)
                .cloned()
                .expect("the child")
        })
    }

    #[cfg(unix)]
    fn git_in(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_open_session_in_a_new_worktree(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::git::tests::repo_with(&dir.path().join("r"), &[]);
        std::fs::create_dir_all(root.join(".wai")).unwrap();
        std::fs::write(
            root.join(".wai/settings.toml"),
            "[worktree]\nsetup = \"touch ready\"\n",
        )
        .unwrap();
        git_in(&root, &["add", "-A"]);
        git_in(&root, &["commit", "-m", "config"]);
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        caller.update(cx, |s, _| s.cwd = root.clone());

        let answer = tool_later(
            &token,
            "open_session",
            json!({"prompt": "build it", "worktree": true}),
            cx,
        );
        let starting = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.drafts.iter().find_map(|d| d.read(cx).starting.clone())
            })
        };
        wait_until(cx, "the approval card", |cx| {
            starting(cx).is_some_and(|chat| {
                chat.read_with(cx, |c, _| {
                    c.model
                        .waiting
                        .iter()
                        .any(|i| matches!(i, ChatItem::ScriptAsk(_)))
                })
            })
        });
        assert!(answer.try_recv().is_err(), "the child waits for you");
        assert!(
            !root
                .join(".worktrees")
                .read_dir()
                .unwrap()
                .any(|e| { e.unwrap().path().join("ready").exists() })
        );

        let chat = starting(cx).unwrap();
        chat.update(cx, |c, cx| c.answer_script(ScriptChoice::RunOnce, cx));
        let mut got = None;
        wait_until(cx, "the answer", |_| {
            got = got.take().or(answer.try_recv().ok());
            got.is_some()
        });
        let id = opened_id(got.unwrap());
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        let folder = listed(&list, &id)["folder"].as_str().unwrap().to_string();
        let worktrees = root.join(".worktrees");
        assert!(
            std::path::Path::new(&folder).starts_with(&worktrees),
            "{folder} is not under {worktrees:?}"
        );
        assert!(std::path::Path::new(&folder).join("ready").exists());
        workspace.read_with(cx, |w, _| assert!(w.drafts.is_empty()));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_worktree_outside_git_is_refused(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        caller.update(cx, |s, _| s.cwd = dir.path().to_path_buf());

        let answer = tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "go", "worktree": true}),
            cx,
        );
        assert_eq!(
            answer,
            Err("This session's folder is not in a Git repository.".to_string())
        );
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert_eq!(w.sessions.len(), 1);
        });
    }

    /// Opens a child of `opener` and waits until its first turn ended.
    #[cfg(unix)]
    fn open_child(
        workspace: &Entity<Workspace>,
        opener: &Entity<ChatSession>,
        cx: &mut VisualTestContext,
    ) -> Result<Entity<ChatSession>, String> {
        let token = token_of(opener, cx);
        let answer = tool(
            workspace,
            &token,
            "open_session",
            json!({"prompt": "go"}),
            cx,
        )?;
        let child = child_of(workspace, answer["session"].as_str().unwrap(), cx);
        wait_until(cx, "the child's turn", |cx| {
            child.read_with(cx, |s, _| {
                matches!(s.model.state, TurnState::Idle) && !s.model.items.is_empty()
            })
        });
        Ok(child)
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_fifth_level_is_refused(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let mut at = start_now(&workspace, cx);
        for _ in 0..3 {
            at = open_child(&workspace, &at, cx).unwrap();
        }
        let before = workspace.read_with(cx, |w, _| w.sessions.len());
        assert_eq!(
            open_child(&workspace, &at, cx).err(),
            Some(
                "Sessions nest at most four levels deep, and this session is on the fourth."
                    .to_string()
            )
        );
        workspace.read_with(cx, |w, _| {
            assert!(w.drafts.is_empty());
            assert_eq!(w.sessions.len(), before);
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_closed_opener_frees_a_level(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("", true, cx);
        let first = start_now(&workspace, cx);
        let second = open_child(&workspace, &first, cx).unwrap();
        let third = open_child(&workspace, &second, cx).unwrap();
        let fourth = open_child(&workspace, &third, cx).unwrap();
        assert!(open_child(&workspace, &fourth, cx).is_err());

        let (token, closing) = (
            token_of(&first, cx),
            second.read_with(cx, |s, _| s.id.clone()),
        );
        tool(
            &workspace,
            &token,
            "close_session",
            json!({"session": closing}),
            cx,
        )
        .unwrap();
        workspace.read_with(cx, |w, _| assert!(!w.sessions.contains(&second)));
        assert!(open_child(&workspace, &fourth, cx).is_ok());
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_child_requests_reach_the_user(cx: &mut TestAppContext) {
        let (workspace, cx) = serving("--ask-permission", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        let id = opened_id(tool(
            &workspace,
            &token,
            "open_session",
            json!({"prompt": "edit"}),
            cx,
        ));
        let child = child_of(&workspace, &id, cx);
        wait_until(cx, "the request", |cx| {
            child.read_with(cx, |s, _| matches!(s.model.state, TurnState::NeedsYou))
        });
        let list = tool(&workspace, &token, "list_sessions", json!({}), cx).unwrap();
        assert_eq!(listed(&list, &id)["state"], json!("needs_you"));

        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.show(child.clone(), false, window, cx))
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .within("waiting")
                    .try_find("perm-allow_once")
                    .is_some()
            );
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn r06_switch_off_while_a_child_starts(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::git::tests::repo_with(&dir.path().join("r"), &[]);
        std::fs::create_dir_all(root.join(".wai")).unwrap();
        std::fs::write(
            root.join(".wai/settings.toml"),
            "[worktree]\nsetup = \"touch ready\"\n",
        )
        .unwrap();
        git_in(&root, &["add", "-A"]);
        git_in(&root, &["commit", "-m", "config"]);
        let (workspace, cx) = serving("", true, cx);
        let caller = start_now(&workspace, cx);
        let token = token_of(&caller, cx);
        caller.update(cx, |s, _| s.cwd = root.clone());
        // The setup card holds the child in its start until it is answered.
        let answer = tool_later(
            &token,
            "open_session",
            json!({"prompt": "go", "worktree": true}),
            cx,
        );
        let starting = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.drafts.iter().find_map(|d| d.read(cx).starting.clone())
            })
        };
        wait_until(cx, "the approval card", |cx| {
            starting(cx).is_some_and(|chat| chat.read_with(cx, |c, _| !c.model.waiting.is_empty()))
        });
        workspace.update(cx, |w, _| w.settings.agent_tools = false);
        let chat = starting(cx).unwrap();
        chat.update(cx, |c, cx| c.answer_script(ScriptChoice::RunOnce, cx));

        let mut got = None;
        wait_until(cx, "the answer", |_| {
            got = got.take().or(answer.try_recv().ok());
            got.is_some()
        });
        let id = opened_id(got.unwrap());
        let child = child_of(&workspace, &id, cx);
        let child_token = token_of(&child, cx);
        assert_eq!(
            tool(&workspace, &child_token, "list_sessions", json!({}), cx),
            Err("Tools for agents are off in wai's settings.".to_string())
        );
    }
}
