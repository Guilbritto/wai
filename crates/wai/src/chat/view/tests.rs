//! The chat's tests, a module for each part of it, and the helpers that more than one uses.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Entity, VisualTestContext};
use wai_agent::{
    ChoiceKind, PermissionChoice, PermissionRequest, SessionEvent, SubagentPatch, SubagentState,
};
use wai_settings::{Processing, Settings};

use crate::chat::ChatSession;
use crate::chat::model::{ChatItem, TurnState};
use crate::lifecycle::Lifecycle;
use crate::workspace::Workspace;
use crate::workspace::tests::{fake_settings, start_now, wait_until};

mod agents;
mod cards;
mod composer;
mod session;
mod transcript;

/// The session that lands in pane 0.
fn start_session(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<ChatSession> {
    start_now(workspace, cx)
}

fn send(prompt: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(prompt);
    cx.simulate_keystrokes("enter");
}

fn last_agent_text(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Option<String> {
    session.read_with(cx, |s, _| {
        s.model.items.iter().rev().find_map(|item| match item {
            ChatItem::Agent { text } => Some(text.clone()),
            _ => None,
        })
    })
}

fn state(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> TurnState {
    session.read_with(cx, |s, _| s.model.state.clone())
}

/// The fake agent's flags for a reply of `n` words, one every `delay` ms: the turn runs that
/// long.
fn slow_reply(n: usize, delay: u32) -> String {
    let words: Vec<String> = (0..n).map(|i| format!("w{i}")).collect();
    format!("--reply '{}' --chunk-delay-ms {delay}", words.join(" "))
}

fn user_texts(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Vec<String> {
    session.read_with(cx, |s, _| {
        (s.model.items.iter())
            .filter_map(|item| match item {
                ChatItem::User { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    })
}

fn patch(id: &str, state: SubagentState) -> SessionEvent {
    SessionEvent::Subagent(SubagentPatch {
        id: id.into(),
        title: Some(id.into()),
        state: Some(state),
        ..Default::default()
    })
}

/// What the next frame's `id` is called.
fn label(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Option<String> {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id)?.label().map(str::to_owned)
    })
}

fn agents_at(
    session: &Entity<ChatSession>,
    cx: &mut VisualTestContext,
) -> (Option<usize>, Option<String>) {
    session.read_with(cx, |s, _| (s.agent_cursor, s.drawer.clone()))
}

/// Puts a request with `options` on `session`'s stack.
fn ask(
    session: &Entity<ChatSession>,
    id: u64,
    options: &[(ChoiceKind, &str)],
    cx: &mut VisualTestContext,
) {
    let options = options.iter().map(|&(kind, name)| PermissionChoice {
        id: name.into(),
        name: name.into(),
        kind,
    });
    let request = |session: String| PermissionRequest {
        id,
        session,
        tool_call_id: "t".into(),
        title: format!("Run {id}"),
        diff: None,
        subagent: None,
        options: options.collect(),
    };
    session.update(cx, |s, cx| s.handle_permission(request(s.id.clone()), cx));
    cx.run_until_parked();
    // The pane's width counts from the next frame.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
    });
}

const THREE: [(ChoiceKind, &str); 3] = [
    (ChoiceKind::AllowAlways, "Always Allow"),
    (ChoiceKind::AllowOnce, "Allow"),
    (ChoiceKind::RejectOnce, "Reject"),
];

/// Clicks `id` in the Edits block at row `ix` (or anywhere with `None`), then lets it settle.
fn click_edits(ix: Option<usize>, id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        match ix {
            Some(ix) => window.within(("edits", ix)).click(id, cx),
            None => window.click(id, cx),
        }
    });
    cx.run_until_parked();
}

/// The fake agent with `flag`, its steps shown as `processing` says.
fn processing_settings(flag: &str, processing: Processing) -> Settings {
    let mut settings = fake_settings(flag);
    settings.conversation.processing = processing;
    settings
}

/// Sends a prompt and waits for the turn's reply.
fn turn(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
    send("go", cx);
    wait_until(cx, "the reply", |cx| {
        state(session, cx) == TurnState::Idle && last_agent_text(session, cx).is_some()
    });
}

/// Whether the next frame draws `id`.
fn shows(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> bool {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
}

fn typed(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> String {
    session.read_with(cx, |s, cx| s.input.read(cx).value().to_string())
}

/// Stops the project's watcher before its folder goes.
fn leave(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
    });
}

fn pill(id: &'static str, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .try_find(id)
            .and_then(|e| e.label().map(str::to_owned))
    })
}

fn snooze_for(session: &Entity<ChatSession>, secs: i64, cx: &mut VisualTestContext) -> i64 {
    let at = crate::lifecycle::unix_now();
    let until = at + secs;
    session.update(cx, |s, cx| {
        s.set_lifecycle(Lifecycle::Snoozed { until, at }, cx)
    });
    cx.run_until_parked();
    until
}
