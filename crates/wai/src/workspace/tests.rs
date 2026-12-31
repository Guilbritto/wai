//! Helpers the workspace's tests share, with each other and with other modules' tests.

mod home;
mod pages;
mod projects;
mod sessions;
mod settings;
mod shell;
mod state;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, ElementId, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, point, px, size,
};
use wai_agent::{AgentError, PromptBlock, SessionEvent, SessionSummary};
use wai_settings::{
    AgentConfig, AppState, Change, OpenSession, Settings, ThemeChoice, ThemeSettings, shown,
    unapproved,
};

use serde_json::{Value, json};
use wai_ext::HostEvent;

use super::{Pane, Workspace};
use crate::agents::{AgentStatus, RegistryEvent};
use crate::app::{self, ToggleAgents, ToggleTerminal};
use crate::campo;
use crate::chat::{ChatEvent, ChatItem, ChatSession, NoticeKind, TurnState, signed_out};
use crate::ext_sessions;
use crate::lifecycle::{Lifecycle, unix_now};
use crate::notify;
use crate::sidebar::canonical;
use crate::sidebar::tests::label;

pub(crate) fn open(
    cx: &mut TestAppContext,
    settings: Settings,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    open_at(cx, settings, None)
}

/// `open`, keeping the state in `state_path` (never the real `~/.config/wai/state.json`).
pub(crate) fn open_at(
    cx: &mut TestAppContext,
    settings: Settings,
    state_path: Option<PathBuf>,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    open_in(cx, settings, state_path, std::env::temp_dir())
}

/// `open_at`, launched in `project`.
fn open_in(
    cx: &mut TestAppContext,
    mut settings: Settings,
    state_path: Option<PathBuf>,
    project: PathBuf,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    // The terminal never loads the developer's shell or its rc files.
    let shell = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
    settings.terminal.shell = Some(shell.into());
    cx.update(|cx| app::init(&settings, cx));
    // Under a `Root`, like the app's window: notifications need its state.
    let (_, workspace) = cx
        .update(|cx| {
            gpui_kit::open_window(Default::default(), cx, |window, cx| {
                // No global git excludes: they come from the developer's ~/.gitconfig.
                cx.new(|cx| Workspace::new(project, settings, state_path, false, window, cx))
            })
        })
        .expect("open window");
    // set_project re-reads the user's templates: never the developer's.
    workspace.update(cx, |w, _| {
        w.user_dir = std::env::temp_dir().join("wai-no-config");
        w.claude_home = std::env::temp_dir().join("wai-no-claude");
        w.claude_program = Some(std::env::temp_dir().join("wai-no-claude/claude"));
        w.gh = None; // never the developer's `gh`: a test that needs one sets the fake
    });
    let window = cx.update(|cx| cx.windows()[0]);
    let cx = Box::leak(Box::new(VisualTestContext::from_window(window, cx)));
    (workspace, cx)
}

/// Opens Summary beside the chat, where the user put it: one column for every session.
pub(crate) fn summary_beside(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.beside.insert("wai.agents-toggle".into(), true);
            w.open_tool(crate::tools::Tool::Summary, window, cx)
        })
    });
}

/// Settings whose default agent `fake` is `wai-fake-agent <flag>`.
pub(crate) fn fake_settings(flag: &str) -> Settings {
    // `target/<profile>/wai-fake-agent`, next to the test binary's `deps/`.
    let name = format!("wai-fake-agent{}", std::env::consts::EXE_SUFFIX);
    let fake: PathBuf = std::env::current_exe()
        .unwrap()
        .ancestors()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
        .expect("run `cargo build -p wai-agent --bin wai-fake-agent` first");
    let command = format!("{} {flag}", wai_agent::quote(&fake));
    Settings {
        default_agent: Some("fake".into()),
        agents: [("fake".into(), AgentConfig { command })].into(),
        ..Default::default()
    }
}

/// `fake_settings` whose `session/new` waits for the returned gate file to exist.
pub(crate) fn gated(flags: &str, dir: &Path) -> (Settings, PathBuf) {
    let gate = dir.join("gate");
    let flags = format!("{flags} --new-session-gate {}", wai_agent::quote(&gate));
    (fake_settings(&flags), gate)
}

/// Starts a session with the default agent, without the ⌘N entry point or any wait.
pub(crate) fn start_unwaited(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            let agent = w.default_agent().unwrap();
            w.start_session(agent, None, false, None, window, cx)
        })
    });
}

/// Starts a session with the default agent, without the ⌘N entry point, and waits for it.
pub(crate) fn start_now(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Entity<ChatSession> {
    let before = workspace.read_with(cx, |w, _| w.sessions.len());
    start_unwaited(workspace, cx);
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() > before)
    });
    workspace.read_with(cx, |w, _| w.sessions[before].clone())
}

/// Real agent I/O runs outside the test scheduler: sleep, run, check, for up to 10 s
/// (30 s on Windows, whose runner starts the fake agents slower under the full suite's load).
pub(crate) fn wait_until(
    cx: &mut VisualTestContext,
    what: &str,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(if cfg!(windows) { 30 } else { 10 });
    while !done(cx) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
        // Test timers run on a fake clock: keep it in step with the real one.
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
}

/// The fake agent with `n` history sessions, all in the test project (the temp dir).
pub(crate) fn history_settings(n: usize) -> Settings {
    let cwd = std::env::temp_dir();
    fake_settings(&format!(
        "--sessions {n} --sessions-cwd {}",
        wai_agent::quote(&cwd)
    ))
}

fn history_rows(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    workspace.read_with(cx, |w, _| w.history_rows().len())
}

/// Starts the agent and waits for its `n` history rows; returns them.
pub(crate) fn load_history(
    workspace: &Entity<Workspace>,
    n: usize,
    cx: &mut VisualTestContext,
) -> Vec<SessionSummary> {
    workspace.update(cx, |w, cx| w.start_agent(cx));
    wait_until(cx, "the history", |cx| history_rows(workspace, cx) == n);
    workspace.read_with(cx, |w, _| w.history_rows().into_iter().cloned().collect())
}

/// Draws a frame and returns `id`'s bounds, if it is drawn.
fn drawn(id: &'static str, cx: &mut VisualTestContext) -> Option<gpui_kit::Bounds<Pixels>> {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.debug_bounds(id)
}

/// Drags from `from` to `x` of the way across pane `ix`, at its middle. Each event has its
/// own update, as on a real window (`window.drag` sends them all in one): a pane's
/// mouse-down focus, deferred, lands before the drop. The drag brings the panes on screen.
pub(crate) fn drag_to_pane(from: Point<Pixels>, ix: usize, x: f32, cx: &mut VisualTestContext) {
    let none = Modifiers::none();
    let drag = |at: Point<Pixels>, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, MouseButton::Left, none);
        cx.update(|window, cx| window.render_frame(cx));
    };
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    drag(from + point(px(8.), px(0.)), cx);
    let pane = cx
        .debug_bounds(format!("pane-{ix}").leak())
        .expect("pane drawn");
    let to = point(pane.left() + pane.size.width * x, pane.center().y);
    drag(to, cx);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
}

fn tmp_project(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("wai-tpl-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// What `app::run` does once the window is open, but the watcher.
pub(crate) fn launch(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            let pending = unapproved(&Settings::default(), &w.settings, &w.approved);
            w.ask_approval(pending, window, cx);
            w.start_agent(cx);
            w.restore(window, cx);
        })
    });
}

pub(crate) fn saved(agent: &str, id: &str, pane: usize) -> OpenSession {
    OpenSession {
        agent: agent.into(),
        session_id: id.into(),
        cwd: std::env::temp_dir(),
        pane,
        name: None,
        hidden_by: None,
        terminal: false,
        title: None,
        done: false,
        snoozed_until: None,
        snoozed_at: None,
        review_comments: Vec::new(),
        pr: None,
        opened_by: None,
    }
}

pub(crate) fn pane_session(
    workspace: &Entity<Workspace>,
    ix: usize,
    cx: &mut VisualTestContext,
) -> Entity<crate::chat::ChatSession> {
    workspace.read_with(cx, |w, _| {
        w.panes[ix].session().cloned().expect("a session")
    })
}

/// A launch with `abc` in pane 0 and `def` in no pane, as `restore_reopens_sessions`.
fn launch_one_on_screen(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![
            saved("fake", "abc", 0),
            saved("fake", "def", super::MAX_PANES),
        ],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
    launch(&workspace, cx);
    (workspace, cx)
}

fn replayed(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> bool {
    let previous = ChatItem::User {
        text: "previous prompt".into(),
    };
    session.read_with(cx, |s, _| {
        s.model.state == TurnState::Idle && s.model.items.contains(&previous)
    })
}

/// A state whose one session is hidden by `opener`, with `installed` extensions: launched.
#[cfg(unix)]
fn launch_hidden<'a>(
    opener: Option<&str>,
    installed: bool,
    flags: &str,
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    &'a mut VisualTestContext,
    tempfile::TempDir,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    if installed {
        let manifest = "id = \"opener\"\nname = \"Opener\"\nversion = \"1.0.0\"\napi = \"1.16\"\n\
            permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n";
        crate::ext_host::tests::install(tmp.path(), &config, manifest, flags, "");
    }
    let path = tmp.path().join("state.json");
    let mut session = saved("fake", "abc", super::MAX_PANES);
    session.hidden_by = opener.map(str::to_string);
    let state = AppState {
        open_sessions: vec![session],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
    workspace.update(cx, |w, cx| {
        w.user_dir = config;
        w.start_extensions(cx);
    });
    launch(&workspace, cx);
    (workspace, cx, tmp)
}

/// Once `session` is idle, sends "hi": the `--echo-meta` fake's reply, `meta:<json>`.
pub(crate) fn meta_reply(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
    let idle =
        |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.model.state == TurnState::Idle);
    wait_until(cx, "the load", idle);
    assert!(session.update(cx, |s, cx| s.send_settled("hi", cx)));
    let echoed = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let idle = s.model.state == TurnState::Idle;
            let reply = s.model.items.iter().find_map(|item| match item {
                ChatItem::Agent { text } if text.starts_with("meta:") => Some(text.clone()),
                _ => None,
            });
            reply.filter(|_| idle)
        })
    };
    wait_until(cx, "the reply", |cx| echoed(cx).is_some());
    echoed(cx).unwrap()
}

pub(crate) const ONE_MILLION: &str = r#""CLAUDE_CODE_DISABLE_1M_CONTEXT":"0""#;

/// A window whose settings watcher looks at a fresh user dir holding `file`.
pub(crate) fn live<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    file: Option<&str>,
) -> (
    Entity<Workspace>,
    &'a mut VisualTestContext,
    tempfile::TempDir,
) {
    cx.executor().allow_parking(); // the watcher thread is real
    let dir = tempfile::tempdir().unwrap();
    if let Some(file) = file {
        std::fs::write(dir.path().join("settings.toml"), file).unwrap();
    }
    let (workspace, cx) = open(cx, settings);
    let user = dir.path().to_path_buf();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.user_dir = user;
            w.watch_settings(window, cx);
        })
    });
    (workspace, cx, dir)
}

/// `live` with the fake agent also in the settings file, so `set_project`'s reload keeps it.
pub(crate) fn fake_live<'a>(
    cx: &'a mut TestAppContext,
    flag: &str,
) -> (
    Entity<Workspace>,
    &'a mut VisualTestContext,
    tempfile::TempDir,
) {
    let settings = fake_settings(flag);
    let file = format!(
        "default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
        settings.agents["fake"].command
    );
    live(cx, settings, Some(&file))
}

/// Gives `session` a message, as if a turn had run: Claude has a transcript to resume.
pub(crate) fn said_hi(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
    let text = "hi".to_string();
    session.update(cx, |s, _| s.model.items.push(ChatItem::User { text }));
}

/// Right-clicks the element `target`, then clicks the item labelled `item` in its menu.
pub(crate) fn menu_item(target: impl Into<ElementId>, item: &str, cx: &mut VisualTestContext) {
    use gpui_kit::test::TestQueryExt as _;
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(target).bounds().center()
    });
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let item = cx.update(|window, cx| {
        window.render_frame(cx);
        let menu: Vec<_> = window.find_all_by_role(gpui_kit::Role::MenuItem);
        let found = window.find_all_by_label(item);
        let inside = |label: &&gpui_kit::test::ElementSnapshot| {
            menu.iter().any(|m| label.path().starts_with(m.path()))
        };
        found
            .iter()
            .find(inside)
            .expect("a menu item")
            .bounds()
            .center()
    });
    cx.simulate_mouse_move(item, None, Modifiers::none());
    cx.simulate_click(item, Modifiers::none());
    cx.run_until_parked();
}

/// The open menus' rows, top to bottom: the name of each, empty for a separator, and whether it is
/// off. A row is an item of the library's around one of wai's, which has the name.
pub(crate) fn menu_rows(cx: &mut VisualTestContext) -> Vec<(String, bool)> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut items = window.find_all_by_role(gpui_kit::Role::MenuItem);
        items.sort_by(|a, b| {
            let y = |i: &gpui_kit::test::ElementSnapshot| i.bounds().origin.y;
            y(a).partial_cmp(&y(b)).unwrap()
        });
        (items.iter())
            .filter(|around| {
                let holds = |i: &gpui_kit::test::ElementSnapshot| {
                    i.path() != around.path() && i.path().starts_with(around.path())
                };
                around.label().is_some() || !items.iter().any(holds)
            })
            .map(|row| {
                let off = row.description() == Some(campo::menu::OFF)
                    || (items.iter())
                        .any(|i| row.path().starts_with(i.path()) && i.disabled() == Some(true));
                (row.label().unwrap_or_default().to_string(), off)
            })
            .collect()
    })
}

pub(crate) fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    cx.run_until_parked();
}

/// Moves the mouse onto a row's hover button, which shows it, as before a click.
pub(crate) fn reveal(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    let id = id.into();
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds().center()
    });
    cx.simulate_mouse_move(at, None, Modifiers::none());
}

/// Rests the mouse on session `ix`'s row until its card shows, as before a click in it.
pub(crate) fn reveal_card(ix: usize, cx: &mut VisualTestContext) {
    // Off it first: a card closed by a click comes back only to a pointer that left.
    cx.simulate_mouse_move(gpui_kit::point(px(0.), px(0.)), None, Modifiers::none());
    reveal(("open", ix), cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(240));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

/// The approval dialog's text while it is open.
pub(crate) fn question(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    let open = cx.update(|window, cx| {
        window.render_frame(cx);
        window.has_active_dialog(cx)
    });
    let titled = cx.debug_bounds("approval-title").is_some();
    let text = workspace.read_with(cx, |w, _| w.asking.first().map(approval_line));
    text.filter(|_| open && titled)
}

/// An approval's parts on one line: "what: old → new", or "what (new): new".
fn approval_line(approval: &wai_settings::Approval) -> String {
    match super::settings::approval_parts(approval) {
        (what, new, Some(old)) => format!("{what}: {old} → {new}"),
        (what, new, None) => format!("{what} (new): {new}"),
    }
}

fn asked(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.render_frame(cx));
    cx.debug_bounds("confirm-title").is_some()
}

fn working(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    open(
        cx,
        fake_settings("--reply 'a b c d e f g h i j' --chunk-delay-ms 1000"),
    )
}

fn work(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
    session.update(cx, |s, cx| s.send_text("go", cx));
    cx.run_until_parked();
}

fn staged(file: &Path, sha256: &str) -> crate::update::UpdateStatus {
    crate::update::UpdateStatus::Ready(crate::update::Staged {
        tag: "v9.0.0".into(),
        file: file.into(),
        sha256: sha256.into(),
    })
}

/// A workspace whose default agent `claude` is the fake one, its terminal `cat`: the resume
/// command it runs echoes, and no real Claude Code starts.
#[cfg(unix)]
pub(crate) fn fake_claude<'a>(
    cx: &'a mut TestAppContext,
    flag: &str,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    fake_claude_at(cx, flag, None)
}

/// `fake_claude`, saving its state at `state`.
#[cfg(unix)]
fn fake_claude_at<'a>(
    cx: &'a mut TestAppContext,
    flag: &str,
    state: Option<PathBuf>,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let mut settings = fake_settings(flag);
    let fake = settings.agents.remove("fake").unwrap();
    settings.agents = [("claude".into(), fake)].into();
    settings.default_agent = Some("claude".into());
    let (workspace, cx) = open_at(cx, settings, state);
    workspace.update(cx, |w, _| w.shell = Some("/bin/cat".into()));
    (workspace, cx)
}

/// The rows of `session`'s terminal that show `text`, drawn first: the grid fits the pane.
#[cfg(unix)]
fn terminal_lines(session: &Entity<ChatSession>, text: &str, cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.render_frame(cx));
    let Some(terminal) = session.read_with(cx, |s, _| s.terminal_view().cloned()) else {
        return 0;
    };
    terminal.read_with(cx, |t, _| {
        (t.grid().rows.iter())
            .filter(|row| {
                let row: String = row.iter().map(|run| run.text.as_str()).collect();
                row.contains(text)
            })
            .count()
    })
}

fn lifecycle_of(workspace: &Entity<Workspace>, id: &str, cx: &mut VisualTestContext) -> Lifecycle {
    workspace.read_with(cx, |w, cx| {
        let session = w.session("fake", id, cx).expect("the session is open");
        session.read(cx).model.lifecycle
    })
}

/// Two sessions, `abc` in pane 0 and `def` in pane 1, replayed and idle, pane 1 focused.
fn two_idle_panes(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "abc", 0), saved("fake", "def", 1)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path));
    launch(&workspace, cx);
    for ix in 0..2 {
        let session = pane_session(&workspace, ix, cx);
        wait_until(cx, "the replay", |cx| replayed(&session, cx));
    }
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(1, window, cx)));
    (workspace, cx)
}

/// Pane 1's session is named "Login fix"; ⌘E marks it done.
fn marked_done(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = two_idle_panes(cx);
    let session = pane_session(&workspace, 1, cx);
    session.update(cx, |s, _| s.model.name = Some("Login fix".into()));
    cx.simulate_keystrokes("secondary-e");
    (workspace, cx)
}

fn pass_ms(ms: u64, cx: &mut VisualTestContext) {
    for _ in 0..ms / 50 {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
    }
}

fn toast_shows(id: &str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id.to_string()).is_some()
    })
}

/// The first `n` history rows resumed: the first in pane 0, each other in a new pane to
/// the right.
pub(crate) fn review_sessions(
    n: usize,
    cx: &mut TestAppContext,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(n));
    let rows = load_history(&workspace, n, cx);
    for (i, row) in rows.iter().enumerate() {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, i > 0, window, cx)));
    }
    cx.run_until_parked();
    (workspace, cx)
}

pub(crate) fn toggle_review_pane(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| match w.review_pane() {
            Some(ix) => w.close_pane(ix, window, cx),
            None => {
                w.review_beside(window, cx);
            }
        })
    });
    cx.run_until_parked();
}

fn disk_event(workspace: &Entity<Workspace>, paths: Vec<PathBuf>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.disk_changed(&[wai_project::FsChange::Changed(paths)], window, cx)
        })
    });
}

/// Lets background work that should not happen have its chance to.
#[cfg(unix)]
fn idle(cx: &mut VisualTestContext) {
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
}
