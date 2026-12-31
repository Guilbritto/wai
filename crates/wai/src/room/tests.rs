//! Room's columns, its picked session and its keys.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Pixels, TestAppContext, VisualTestContext, px, size};
use wai_settings::{PrState, PullRequest};

use super::ShowSession;
use crate::chat::{ChatItem, ChatSession, TurnState};
use crate::sidebar::tests::{label, with_sessions};
use crate::workspace::tests::{click, fake_live, fake_settings, open, start_now, wait_until};
use crate::workspace::{Place, Workspace};

fn room(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let show = |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
        workspace.update(cx, |w, cx| w.show_place(Place::Room, window, cx))
    };
    cx.update(show);
    cx.run_until_parked();
}

fn session(
    workspace: &Entity<Workspace>,
    ix: usize,
    cx: &mut VisualTestContext,
) -> Entity<ChatSession> {
    workspace.read_with(cx, |w, _| w.sessions[ix].clone())
}

/// Waits until the `n` sessions are at rest, so no event of theirs changes what a test sets.
fn at_rest(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    wait_until(cx, "the sessions at rest", |cx| {
        workspace.read_with(cx, |w, cx| {
            let mut sessions = w.sessions.iter();
            sessions.all(|s| s.read(cx).model.state == TurnState::Idle)
        })
    });
}

fn set_state(session: &Entity<ChatSession>, state: TurnState, cx: &mut VisualTestContext) {
    session.update(cx, |s, cx| {
        s.model.state = state;
        cx.notify();
    });
}

fn left(id: &'static str, cx: &mut VisualTestContext) -> Pixels {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds().left()
    })
}

fn card(ix: usize, cx: &mut VisualTestContext) -> gpui_kit::Bounds<Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("agent-card", ix)).bounds()
    })
}

const COLUMNS: [&str; 4] = ["Waiting for you", "Working", "To review", "Ready"];

/// Each session stands in the column of its state, whose heading counts it; one with an open pull
/// request, or done with a plan, is to review.
#[gpui_kit::test]
fn cards_stand_in_the_column_of_their_state(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(5, cx);
    cx.simulate_resize(size(px(1512.), px(982.)));
    at_rest(&workspace, cx);
    let all: Vec<_> = (0..5).map(|ix| session(&workspace, ix, cx)).collect();
    set_state(&all[0], TurnState::NeedsYou, cx);
    set_state(&all[1], TurnState::Working, cx);
    all[2].update(cx, |s, cx| {
        let pr = PullRequest {
            number: 7,
            state: PrState::Open,
            ..Default::default()
        };
        s.set_pr(Some(pr), cx)
    });
    all[3].update(cx, |s, cx| {
        s.model.plan_written = true;
        cx.notify();
    });
    room(&workspace, cx);
    for (name, n) in COLUMNS.into_iter().zip([1, 1, 2, 1]) {
        assert_eq!(label(name, cx), Some(format!("{name}, {n}")));
    }
    for (ix, column) in [0, 1, 2, 2, 3].into_iter().enumerate() {
        assert_eq!(card(ix, cx).left(), left(COLUMNS[column], cx), "card {ix}");
    }
    assert!(card(3, cx).top() > card(2, cx).bottom());
    assert_eq!(
        label(("agent-doing", 2usize), cx).as_deref(),
        Some("Waiting on review")
    );
    // A merged one asks for nothing more.
    all[2].update(cx, |s, cx| {
        let pr = PullRequest {
            number: 7,
            state: PrState::Merged,
            ..Default::default()
        };
        s.set_pr(Some(pr), cx)
    });
    assert_eq!(card(2, cx).left(), left("Ready", cx));
}

/// A column that would get less than 186 px goes under the others.
#[gpui_kit::test]
fn a_narrow_room_wraps_its_columns(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(1, cx);
    room(&workspace, cx);
    let row = |width: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(width), px(800.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let at = COLUMNS.map(|name| window.find(name).bounds());
            assert!(at.iter().all(|b| b.size.width >= px(186.)), "{at:?}");
            at.iter().filter(|b| b.top() == at[0].top()).count()
        })
    };
    assert_eq!(row(1512., cx), 4);
    assert_eq!(row(760., cx), 3);
    // The panel takes its room from them.
    click(("agent-card", 0usize), cx);
    assert_eq!(row(760., cx), 2);
}

/// The switch shows all the open projects' sessions, or one's; those of a closed one go.
#[gpui_kit::test]
fn the_switch_shows_one_project(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");
    for name in ["a", "b"] {
        let dir = tmp.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(dir, window, cx)));
        cx.run_until_parked();
        start_now(&workspace, cx);
    }
    room(&workspace, cx);
    let cards =
        |cx: &mut VisualTestContext| [0usize, 1].map(|ix| label(("agent-card", ix), cx).is_some());
    let names = workspace.read_with(cx, |w, _| w.open_folders());
    let b = names.iter().position(|f| f.ends_with("b")).unwrap();
    assert_eq!(cards(cx), [true, true]);
    assert_eq!(label(("room-project", b), cx).as_deref(), Some("b"));
    click(("room-project", b), cx);
    assert_eq!(cards(cx), [false, true]);
    click("room-all", cx);
    assert_eq!(cards(cx), [true, true]);
    click(("room-project", b), cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_tab(b, window, cx)));
    cx.run_until_parked();
    assert_eq!(cards(cx), [true, false], "all, without the closed one's");
}

/// An edit is read in the chat first: the panel names the file and has no answers.
#[gpui_kit::test]
fn an_edit_is_answered_in_the_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let asking = start_now(&workspace, cx);
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the question", |cx| {
        asking.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    room(&workspace, cx);
    click(("agent-card", 0usize), cx);
    assert!(label("room-question", cx).is_some() && label("room-stop", cx).is_some());
    // It would change a file: the change is read in the chat first.
    assert!(label(("room-answer", 0usize), cx).is_none() && label("room-note", cx).is_some());
    // What it says is the file, not only "Edit".
    let says = label("room-question", cx).unwrap();
    assert_eq!(says, "notes.md: +1");
}

/// The panel answers a command, as its card in the chat does.
#[gpui_kit::test]
fn a_command_is_answered_from_the_panel(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-command"));
    let asking = start_now(&workspace, cx);
    cx.simulate_input("test");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the question", |cx| {
        asking.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    room(&workspace, cx);
    click(("agent-card", 0usize), cx);
    assert!(label("room-question", cx).is_some() && label("room-stop", cx).is_some());
    assert!(label("room-note", cx).is_none());
    let allow = asking.read_with(cx, |s, _| {
        let ask = crate::sidebar::asks(s).unwrap();
        ask.answers.iter().position(|a| a.allows_once())
    });
    click(("room-answer", allow.unwrap()), cx);
    assert!(asking.read_with(cx, |s, _| s.model.waiting.is_empty()));
    wait_until(cx, "the end of the turn", |cx| {
        asking.read_with(cx, |s, _| s.model.state == TurnState::Idle)
    });
    assert!(label("room-question", cx).is_none());
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Room);
}

/// A question of several fields is answered in the session.
#[gpui_kit::test]
fn a_form_is_answered_in_the_session(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(1, cx);
    at_rest(&workspace, cx);
    let asking = session(&workspace, 0, cx);
    let request = crate::sidebar::tests::asking("Which files?");
    asking.update(cx, |s, cx| {
        s.model.on_question(request);
        cx.notify();
    });
    room(&workspace, cx);
    click(("agent-card", 0usize), cx);
    assert_eq!(label("room-question", cx).as_deref(), Some("Which files?"));
    assert!(label(("room-answer", 0usize), cx).is_none());
    click("room-open", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Project);
}

/// Claude's question is a choice with a free text beside it, nothing required: the choice is
/// answered from the panel, the text in the session, and the keys stay in Room. The second click of
/// a double click answers nothing more.
#[gpui_kit::test]
fn a_choice_is_answered_from_the_panel(cx: &mut TestAppContext) {
    use wai_agent::{Choice, FieldKind, QuestionField};
    let (workspace, cx) = with_sessions(1, cx);
    at_rest(&workspace, cx);
    let asking = session(&workspace, 0, cx);
    let field = |key: &str, title: &str, kind| QuestionField {
        key: key.into(),
        title: title.into(),
        description: None,
        required: false,
        kind,
    };
    let choice = |name: &str| Choice {
        value: name.into(),
        label: name.into(),
        description: Some(format!("About {name}")),
    };
    let names = ["Postgres", "Redis", "SQLite", "None"];
    asking.update(cx, |s, cx| {
        for id in [7, 8] {
            let mut request = crate::sidebar::tests::asking("Answer this.");
            request.id = id;
            let choices = FieldKind::SingleChoice(names.map(choice).into());
            request.fields = vec![
                field("question_0", "Which database?", choices),
                field("question_0_custom", "Other", FieldKind::Text),
            ];
            s.model.on_question(request);
        }
        cx.notify();
    });
    room(&workspace, cx);
    click(("agent-card", 0usize), cx);
    let asks = label("room-question", cx);
    assert_eq!(asks.as_deref(), Some("Answer this. Which database?"));
    assert!(
        label("room-note", cx).is_some(),
        "the text is in the session"
    );
    for (n, name) in names.iter().enumerate() {
        assert_eq!(label(("room-answer", n), cx).as_deref(), Some(*name));
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click(("room-answer", 1usize), cx)
    });
    cx.run_until_parked();
    let waits = asking.read_with(cx, |s, _| s.model.waiting.len());
    assert_eq!(waits, 1, "one click, one answer");
    cx.simulate_keystrokes("escape");
    assert!(label("room-preview", cx).is_none(), "the keys are Room's");
}

/// The answer reaches the agent, with only the choice in it.
#[gpui_kit::test]
fn a_choice_reaches_the_agent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-question"));
    let asking = start_now(&workspace, cx);
    cx.simulate_input("ask");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the question", |cx| {
        asking.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    room(&workspace, cx);
    click(("agent-card", 0usize), cx);
    assert_eq!(label(("room-answer", 1usize), cx).as_deref(), Some("Blue"));
    click(("room-answer", 1usize), cx);
    wait_until(cx, "the agent's reply", |cx| {
        asking.read_with(cx, |s, _| {
            let reply = |i: &ChatItem| matches!(i, ChatItem::Agent { text } if text.contains(r#"{"color":"blue"}"#));
            s.model.items.iter().any(reply)
        })
    });
}

/// Tab reaches a card, and Space picks it; Return then opens it.
#[gpui_kit::test]
fn a_card_works_from_tab(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(1, cx);
    at_rest(&workspace, cx);
    let picked = (1..20).find(|tabs| {
        room(&workspace, cx);
        cx.simulate_keystrokes(vec!["tab"; *tabs].join(" ").as_str());
        cx.update(|window, cx| window.press("space", cx));
        cx.run_until_parked();
        label("room-preview", cx).is_some()
    });
    assert!(picked.is_some());
    cx.simulate_keystrokes("enter");
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Project);
}

/// The arrows go from card to card, over the empty columns; Return opens the picked one and Esc
/// lets it go.
#[gpui_kit::test]
fn the_keys_pick_and_open_a_card(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    cx.simulate_resize(size(px(1512.), px(982.)));
    at_rest(&workspace, cx);
    let waits = session(&workspace, 1, cx);
    set_state(&waits, TurnState::NeedsYou, cx);
    room(&workspace, cx);
    let agents = workspace.read_with(cx, |w, _| w.agents.clone());
    let picked = |cx: &mut VisualTestContext| {
        agents.read_with(cx, |room, _| {
            let mut sessions = room.sessions.iter();
            sessions.position(|s| Some(s.entity_id()) == room.picked)
        })
    };
    // Session 1 waits; 0 and 2 are ready.
    for (key, card) in [
        ("down", Some(1)),
        ("right", Some(0)),
        ("down", Some(2)),
        ("down", Some(2)),
        ("up", Some(0)),
        ("left", Some(1)),
        ("escape", None),
        ("right", Some(1)),
        ("right", Some(0)),
    ] {
        cx.simulate_keystrokes(key);
        assert_eq!(picked(cx), card, "after {key}");
        assert_eq!(label("room-preview", cx).is_some(), card.is_some());
    }
    let opened = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen = opened.clone();
    let _watch = cx.update(|_, cx| {
        cx.subscribe(&agents, move |_, ShowSession(session), _| {
            *seen.borrow_mut() = Some(session.clone())
        })
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(*opened.borrow(), Some(session(&workspace, 0, cx)));
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Project);
}
