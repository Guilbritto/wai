//! The helpers the sidebar's tests share; the tests are in a module per file they cover.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    ElementId, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
    point, px,
};
use wai_agent::PermissionRequest;
#[cfg(unix)]
use wai_agent::SessionEvent;
use wai_settings::{SessionGroup, WorkArea};

use crate::chat::{ChatSession, TurnState};
use crate::lifecycle::Lifecycle;
use crate::workspace::Workspace;
#[cfg(unix)]
use crate::workspace::tests::{fake_settings, start_now};
use crate::workspace::tests::{history_settings, load_history, open, wait_until};

mod ask;
mod fold;
mod groups;
mod history;
mod keys;
mod list;
mod menus;
mod rows;

thread_local! {
    pub(super) static CLOCK: std::cell::Cell<Option<chrono::DateTime<chrono::Local>>> =
        const { std::cell::Cell::new(None) };
}

/// Pins the clock the menus and words read to Wed 2030-07-17 at `h:m`, local time.
pub(crate) fn pin_clock(h: u32, m: u32) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone as _;
    let at = chrono::Local
        .with_ymd_and_hms(2030, 7, 17, h, m, 0)
        .unwrap();
    CLOCK.with(|c| c.set(Some(at)));
    at
}

/// A workspace with `n` sessions open, resumed from the history: "Session 0", "Session 1"…
pub(crate) fn with_sessions(
    n: usize,
    cx: &mut TestAppContext,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(n));
    for row in load_history(&workspace, n, cx) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&row, false, window, cx)));
    }
    cx.run_until_parked();
    (workspace, cx)
}

fn press(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    cx.run_until_parked();
}

/// "New group" and "New work area" of the project's menu.
fn add(what: &str, w: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        w.update(cx, |w, cx| match what {
            "New group" => w.add_group(window, cx),
            _ => w.add_work_area(window, cx),
        })
    });
    cx.run_until_parked();
}

/// Types `text` over what the focused input holds (a rename selects it all), then `key`.
fn type_name(text: &str, key: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("backspace");
    cx.simulate_input(text);
    cx.simulate_keystrokes(key);
    cx.run_until_parked();
}

pub(crate) fn label(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Option<String> {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let found = window.try_find(id)?;
        Some(found.label().unwrap_or_default().to_string())
    })
}

pub(crate) fn center_of(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds().center()
    })
}

/// Drags the element `from` onto the element `to`, each event in its own update.
pub(crate) fn drag(
    from: impl Into<ElementId>,
    to: impl Into<ElementId>,
    cx: &mut VisualTestContext,
) {
    let (from, to) = (center_of(from, cx), center_of(to, cx));
    let none = Modifiers::none();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    for at in [from + point(px(8.), px(0.)), to] {
        cx.simulate_mouse_move(at, MouseButton::Left, none);
        cx.update(|window, cx| window.render_frame(cx));
    }
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
}

fn open_row(ix: usize) -> ElementId {
    ("open", ix).into()
}

fn group(ix: usize) -> ElementId {
    ("group", ix).into()
}

fn work_area(ix: usize) -> ElementId {
    ("work-area", ix).into()
}

fn area(name: &str, panes: &[&Entity<ChatSession>], cx: &mut VisualTestContext) -> WorkArea {
    WorkArea {
        name: name.into(),
        panes: panes
            .iter()
            .map(|s| s.read_with(cx, |s, _| s.id.clone()))
            .collect(),
        ..Default::default()
    }
}

fn set_areas(w: &Entity<Workspace>, areas: Vec<WorkArea>, cx: &mut VisualTestContext) {
    w.update(cx, |w, cx| {
        w.work_areas = areas;
        cx.notify()
    });
}

fn areas(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<WorkArea> {
    w.read_with(cx, |w, _| w.work_areas.clone())
}

fn y_of(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Pixels {
    center_of(id, cx).y
}

/// Each group's name, collapsed state and sessions (its colour left at 0).
fn groups(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<SessionGroup> {
    let groups = workspace.read_with(cx, |w, _| w.groups.clone());
    groups
        .into_iter()
        .map(|g| SessionGroup { color: 0, ..g })
        .collect()
}

fn colors(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<u8> {
    workspace.read_with(cx, |w, _| w.groups.iter().map(|g| g.color).collect())
}

fn named(name: &str, sessions: &[&str]) -> SessionGroup {
    SessionGroup {
        name: name.into(),
        collapsed: false,
        sessions: sessions.iter().map(|s| s.to_string()).collect(),
        color: 0,
    }
}

/// `n` resumed sessions, once their resume turns are over.
fn with_idle(n: usize, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = with_sessions(n, cx);
    wait_until(cx, "the resumes to end", |cx| {
        workspace.read_with(cx, |w, cx| {
            (w.sessions.iter()).all(|s| s.read(cx).model.state == TurnState::Idle)
        })
    });
    (workspace, cx)
}

fn snoozed(until: i64) -> Lifecycle {
    Lifecycle::Snoozed { until, at: 0 }
}

/// Puts session `ix` in `lifecycle` with the turn in `state`.
fn park(
    workspace: &Entity<Workspace>,
    ix: usize,
    lifecycle: Lifecycle,
    state: TurnState,
    cx: &mut VisualTestContext,
) {
    let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
    session.update(cx, |s, cx| {
        s.model.state = state;
        s.set_lifecycle(lifecycle, cx);
    });
    cx.run_until_parked();
}

const SECTIONS: [&str; 5] = [
    "sec-needs",
    "sec-working",
    "sec-active",
    "sec-snoozed",
    "sec-done",
];

/// The section holding session `ix`'s row: the last heading above it.
fn section_of(ix: usize, cx: &mut VisualTestContext) -> &'static str {
    let row = y_of(open_row(ix), cx);
    let mut above = Vec::new();
    for id in SECTIONS {
        if label(id, cx).is_some() {
            let y = y_of(id, cx);
            if y < row {
                above.push((y, id));
            }
        }
    }
    above.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    above.last().unwrap().1
}

pub(crate) fn request(title: &str, diff: bool, subagent: Option<&str>) -> PermissionRequest {
    PermissionRequest {
        id: 1,
        session: "s".into(),
        tool_call_id: "t".into(),
        title: title.into(),
        diff: diff.then(|| wai_agent::FileDiff {
            path: "src/notes.md".into(),
            old_text: None,
            new_text: String::new(),
        }),
        options: vec![],
        subagent: subagent.map(str::to_string),
    }
}

pub(crate) fn asking(message: &str) -> wai_agent::QuestionRequest {
    wai_agent::QuestionRequest {
        id: 2,
        session: "s".into(),
        message: message.into(),
        fields: vec![],
        subagent: None,
    }
}

pub(crate) fn row_words(ix: usize, cx: &mut VisualTestContext) -> String {
    label(("open-detail", ix), cx).unwrap()
}

/// Links session `ix` to a pull request #`number` after `edit`.
fn link_pr(
    workspace: &Entity<Workspace>,
    ix: usize,
    number: u64,
    edit: impl FnOnce(&mut wai_settings::PullRequest),
    cx: &mut VisualTestContext,
) {
    let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
    let mut pr = wai_settings::PullRequest {
        number,
        ..Default::default()
    };
    edit(&mut pr);
    session.update(cx, |s, cx| s.set_pr(Some(pr), cx));
    cx.run_until_parked();
}

/// Session `child` was opened by session `opener`.
fn opened_by(
    workspace: &Entity<Workspace>,
    child: usize,
    opener: usize,
    cx: &mut VisualTestContext,
) {
    workspace.update(cx, |w, cx| {
        let id = w.sessions[opener].read(cx).id.clone();
        w.sessions[child].update(cx, |s, _| s.opened_by = Some(id));
        cx.notify();
    });
    cx.run_until_parked();
}

fn bounds_of(
    id: impl Into<ElementId>,
    cx: &mut VisualTestContext,
) -> Option<gpui_kit::Bounds<Pixels>> {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).map(|found| found.bounds())
    })
}

/// Three working sessions: 0 opened 1, and 1 opened 2.
fn chain(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = with_idle(3, cx);
    for ix in 0..3 {
        park(&workspace, ix, Lifecycle::Active, TurnState::Working, cx);
    }
    opened_by(&workspace, 1, 0, cx);
    opened_by(&workspace, 2, 1, cx);
    (workspace, cx)
}

/// A started session whose subagent rows are shown, with `subs` announced.
#[cfg(unix)]
fn with_subagents<'a>(
    subs: &[(&str, wai_agent::SubagentState)],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    &'a mut VisualTestContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    session.update(cx, |s, _| s.subagents_open = true);
    for (id, state) in subs {
        patch(&session, id, *state, cx);
    }
    (workspace, session, cx)
}

#[cfg(unix)]
fn patch(
    session: &Entity<ChatSession>,
    id: &str,
    state: wai_agent::SubagentState,
    cx: &mut VisualTestContext,
) {
    let event = SessionEvent::Subagent(wai_agent::SubagentPatch {
        id: id.into(),
        title: Some(id.to_uppercase()),
        state: Some(state),
        ..Default::default()
    });
    session.update(cx, |s, cx| s.handle_event(&event, cx));
    cx.run_until_parked();
}

#[cfg(unix)]
fn sub_row(n: usize) -> (&'static str, usize) {
    ("sub-row", n)
}

#[cfg(unix)]
fn drawer_of(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
    session.read_with(cx, |s, _| s.drawer.clone())
}

/// Moves the focus to the subagent row of `id` in `session`, as Tab would.
#[cfg(unix)]
/// Puts the caret in the sessions filter (⌘⇧K) and Tabs to subagent row `n`, as a person
/// without a mouse.
#[cfg(unix)]
fn tab_to_row(workspace: &Entity<Workspace>, n: usize, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.filter_sessions(&crate::app::FilterSessions, window, cx)
        })
    });
    cx.run_until_parked();
    for _ in 0..100 {
        let on_it = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(sub_row(n)).focused() == Some(true)
        });
        if on_it {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!("Tab never reached the subagent row {n}");
}
