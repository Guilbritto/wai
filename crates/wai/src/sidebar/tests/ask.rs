//! Tests of the question under a row: when it shows, and what its buttons do.
#![cfg(unix)]

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px};
use wai_agent::{Choice, FieldKind, QuestionField};

use super::{asking, bounds_of, label, open_row, park, press, request, row_words, with_idle};
use crate::chat::{ChatItem, ChatSession, TurnState};
use crate::lifecycle::Lifecycle;
use crate::workspace::Workspace;
use crate::workspace::tests::{fake_settings, open, start_now, wait_until};

/// Session 0 waits for the agent's own request, an edit when `diff`, else a command, and session 1
/// is the one on screen.
fn waiting(
    diff: bool,
    cx: &mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    &mut VisualTestContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let flag = match diff {
        true => "--ask-permission",
        false => "--ask-command",
    };
    let (workspace, cx) = open(cx, fake_settings(flag));
    let session = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the request", |cx| {
        session.read_with(cx, |s, _| !s.model.waiting.is_empty())
    });
    assert_eq!(label(("ask", 0usize), cx), None, "its card is on screen");
    start_now(&workspace, cx);
    (workspace, session, cx)
}

/// The names of the buttons under row 0, in their order.
fn choices(cx: &mut VisualTestContext) -> Vec<String> {
    (0..4usize)
        .filter_map(|n| label(("ask-choice", n), cx))
        .collect()
}

/// The answer reaches the agent, closes the question here and in the chat, and the turn goes on.
#[gpui_kit::test]
fn an_answer_in_the_list_answers_in_the_chat(cx: &mut TestAppContext) {
    let (_workspace, session, cx) = waiting(false, cx);
    let names = session.read_with(cx, |s, _| match s.model.waiting.first() {
        Some(ChatItem::Permission { request, .. }) => {
            (request.options.iter().map(|o| o.name.clone())).collect::<Vec<_>>()
        }
        other => unreachable!("{other:?}"),
    });
    let shown = choices(cx);
    assert_eq!(shown.len(), names.len());
    assert!(shown.iter().all(|name| names.contains(name)));
    assert_eq!(row_words(0, cx), "Wants approval", "it is not said twice");
    // Yes is the last one.
    press(("ask-choice", shown.len() - 1), cx);
    assert_eq!(label(("ask", 0usize), cx), None);
    session.read_with(cx, |s, _| {
        assert!(s.model.waiting.is_empty());
        let answered = s.model.items.iter().find_map(|item| match item {
            ChatItem::Permission { answered, .. } => answered.clone(),
            _ => None,
        });
        assert_eq!(answered.as_ref(), shown.last());
    });
    wait_until(cx, "the turn's end", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
    });
}

/// The second click of a double click lands on what took the question's place: it neither
/// answers the next question nor renames the row.
#[gpui_kit::test]
fn a_second_click_does_nothing(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(3, cx);
    for ix in [0, 1] {
        let session = workspace.read_with(cx, |w, _| w.sessions[ix].clone());
        session.update(cx, |s, _| {
            s.model.on_permission(with_options("Run ls", ix as u64 + 1))
        });
        park(&workspace, ix, Lifecycle::Active, TurnState::NeedsYou, cx);
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click(("ask-choice", 1usize), cx);
    });
    cx.run_until_parked();
    workspace.read_with(cx, |w, cx| {
        let waits = |ix: usize| w.sessions[ix].read(cx).model.waiting.len();
        assert_eq!((waits(0), waits(1)), (0, 1));
        assert!(w.renaming.is_none());
    });
}

fn with_options(title: &str, id: u64) -> wai_agent::PermissionRequest {
    use wai_agent::{ChoiceKind, PermissionChoice};
    let option = |id: &str, name: &str, kind| PermissionChoice {
        id: id.into(),
        name: name.into(),
        kind,
    };
    wai_agent::PermissionRequest {
        id,
        options: vec![
            option("y", "Yes", ChoiceKind::AllowOnce),
            option("n", "No", ChoiceKind::RejectOnce),
        ],
        ..request(title, false, None)
    }
}

/// A diff, a form, four choices or a text that two lines do not hold are read in the chat: "Open"
/// is the one button, and it shows the session.
#[gpui_kit::test]
fn what_takes_reading_only_opens(cx: &mut TestAppContext) {
    let (workspace, session, cx) = waiting(true, cx);
    assert!(choices(cx).is_empty(), "a diff to read");
    assert_eq!(label(("ask-open", 0usize), cx).as_deref(), Some("Open"));
    // The row says what is wanted, the line under it where and how much.
    assert_eq!(row_words(0, cx), "Wants to edit a file");
    assert_eq!(
        label(("ask-text", 0usize), cx).as_deref(),
        Some("notes.md: +1")
    );
    let field = |kind| QuestionField {
        key: "k".into(),
        title: String::new(),
        description: None,
        required: true,
        kind,
    };
    let pick = |n: usize| {
        let choice = |n: usize| Choice {
            value: n.to_string(),
            label: format!("Choice {n}"),
            description: None,
        };
        field(FieldKind::SingleChoice((0..n).map(choice).collect()))
    };
    let ask = |request: Vec<QuestionField>, text: &str, cx: &mut VisualTestContext| {
        session.update(cx, |s, _| {
            s.model.waiting.clear();
            let mut question = asking(text);
            question.fields = request;
            s.model.on_question(question);
        });
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        choices(cx).len()
    };
    assert_eq!(ask(vec![pick(3)], "Which one?", cx), 3);
    assert_eq!(ask(vec![pick(4)], "Which one?", cx), 0);
    assert_eq!(ask(vec![pick(2), pick(2)], "Which one?", cx), 0);
    assert_eq!(ask(vec![field(FieldKind::Text)], "Which one?", cx), 0);
    assert_eq!(ask(vec![pick(2)], &"rather long ".repeat(12), cx), 0);
    press(("ask-open", 0usize), cx);
    assert_eq!(label(("ask", 0usize), cx), None, "its card is on screen");
    workspace.read_with(cx, |w, _| assert_eq!(w.panes[0].session(), Some(&session)));
}

/// A question's line is as high as its text needs, up to two lines, and starts under the title.
#[gpui_kit::test]
fn a_question_takes_the_height_of_its_text(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    let height = |text: &str, cx: &mut VisualTestContext| {
        session.update(cx, |s, _| {
            s.model.waiting.clear();
            s.model.on_permission(with_options(text, 1));
        });
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        let ask = bounds_of(("ask", 0usize), cx).unwrap();
        let row = bounds_of(("open-row", 0usize), cx).unwrap();
        let text = bounds_of(("ask-text", 0usize), cx).unwrap();
        assert_eq!(ask.top(), row.bottom());
        assert_eq!(text.left() - row.left(), px(52.));
        ask.size.height
    };
    assert_eq!(height("Run ls", cx), px(64.));
    assert_eq!(height("Run the tests of the whole crate now?", cx), px(82.));
    // One session, one question: not again under its row in another section.
    assert!(label(open_row(0), cx).is_some());
}

/// Answers are read before they are given: those that do not fit side by side go under each other,
/// whole, and one wider than the list is given in the chat.
#[gpui_kit::test]
fn an_answer_is_never_cut_short(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    let ask = |names: [&str; 3], cx: &mut VisualTestContext| {
        let choice = |name: &str| Choice {
            value: name.into(),
            label: name.into(),
            description: None,
        };
        session.update(cx, |s, _| {
            s.model.waiting.clear();
            let mut question = asking("Which one?");
            question.fields = vec![QuestionField {
                key: "k".into(),
                title: String::new(),
                description: None,
                required: true,
                kind: FieldKind::SingleChoice(names.map(choice).to_vec()),
            }];
            s.model.on_question(question);
        });
        park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
        bounds_of(("ask", 0usize), cx).unwrap()
    };
    assert_eq!(ask(["A", "B", "C"], cx).size.height, px(64.));

    let long = ["Keep a Changelog", "GitHub release notes", "Same as 0.33"];
    let line = ask(long, cx);
    assert_eq!(choices(cx), long);
    let last = bounds_of(("ask-choice", 2usize), cx).unwrap();
    assert!(
        last.bottom() + px(10.) <= line.bottom(),
        "{last:?} {line:?}"
    );
    for n in 0..3usize {
        let button = bounds_of(("ask-choice", n), cx).unwrap();
        assert!(button.right() <= line.right());
        assert_eq!(button.size.height, px(28.));
    }

    ask(["Yes", "No", &"rather long ".repeat(6)], cx);
    assert!(choices(cx).is_empty());
    assert_eq!(label(("ask-open", 0usize), cx).as_deref(), Some("Open"));
}
