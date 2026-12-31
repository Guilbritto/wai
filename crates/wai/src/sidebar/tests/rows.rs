//! Tests of the rows: what each says and draws, and what a click on it does.

use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{ElementId, TestAppContext, VisualTestContext, px};
#[cfg(unix)]
use gpui_kit::{Entity, size};
#[cfg(unix)]
use wai_agent::SessionEvent;
use wai_agent::{ChoiceKind, PermissionChoice, PermissionRequest};

use super::{
    asking, bounds_of, center_of, chain, label, link_pr, open_row, park, press, request, row_words,
    snoozed, with_idle,
};
#[cfg(unix)]
use super::{drawer_of, opened_by, patch, sub_row, tab_to_row, with_subagents};
#[cfg(unix)]
use crate::chat::ChatSession;
use crate::chat::{ChatModel, TurnState};
use crate::lifecycle::Lifecycle;
use crate::sidebar::rows::waits;
use crate::sidebar::{Detail, detail, words};
#[cfg(unix)]
use crate::workspace::Workspace;
use crate::workspace::tests::{
    click, drag_to_pane, fake_settings, open, reveal, start_now, wait_until,
};

#[test]
fn detail_says_what_the_session_does() {
    let mut m = ChatModel::default();
    assert_eq!(detail(&m, 0), Detail::Idle);
    m.done = true;
    assert_eq!(detail(&m, 0), Detail::Finished(0));
    m.state = TurnState::Working;
    assert_eq!(detail(&m, 0), Detail::Doing("Thinking…".into()));
    m.on_permission(PermissionRequest {
        id: 1,
        session: "s".into(),
        tool_call_id: "t".into(),
        title: "Write notes.md".into(),
        diff: None,
        options: vec![PermissionChoice {
            id: "y".into(),
            name: "Yes".into(),
            kind: ChoiceKind::AllowOnce,
        }],
        subagent: None,
    });
    let approval = Detail::Approval {
        who: None,
        title: "Write notes.md".into(),
    };
    assert_eq!(detail(&m, 0), approval);
    assert_eq!(words(&approval), "Wants approval: Write notes.md");
    m.waiting.clear();
    assert_eq!(detail(&m, 0), Detail::Doing("Waiting for you…".into()));
    m.state = TurnState::Error("exit 1".into());
    assert_eq!(detail(&m, 0), Detail::Exited);
}

#[gpui_kit::test]
fn draft_row_shows_and_discards(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let dialog = |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
    cx.simulate_keystrokes("secondary-n");
    assert_eq!(label(("draft", 0usize), cx).as_deref(), Some("New session"));

    start_now(&workspace, cx);
    workspace.read_with(cx, |w, _| assert!(w.panes[0].draft().is_none()));
    press(("draft", 0usize), cx);
    workspace.read_with(cx, |w, _| assert!(w.panes[0].draft().is_some()));

    reveal(("draft-close", 0usize), cx);
    press(("draft-close", 0usize), cx);
    workspace.read_with(cx, |w, _| assert!(w.drafts.is_empty()));
    assert!(!dialog(cx));

    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("x");
    reveal(("draft-close", 0usize), cx);
    press(("draft-close", 0usize), cx);
    cx.update(|window, _| window.find_by_label("Discard this draft?"));
    press("cancel", cx);
    workspace.read_with(cx, |w, _| assert_eq!(w.drafts.len(), 1));

    reveal(("draft-close", 0usize), cx);
    press(("draft-close", 0usize), cx);
    press("confirm", cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.drafts.is_empty());
        assert!(w.panes[0].draft().is_none());
    });
}

#[gpui_kit::test]
fn draft_drags_to_the_right_edge(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_keystrokes("secondary-n secondary-n");
    let from = center_of(("draft", 0usize), cx);
    drag_to_pane(from, 0, 0.9, cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 2);
        assert_eq!(w.panes[1].draft(), Some(&w.drafts[0]));
        assert_eq!(w.focused_pane, 1);
    });
}

/// A row's second line follows the running tool, then says Done; its time shows once the
/// state first changed.
#[gpui_kit::test]
fn rows_say_what_sessions_do(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steps 1 --chunk-delay-ms 300"));
    let session = start_now(&workspace, cx);
    assert_eq!(label(("open-age", 0usize), cx), None);
    assert_eq!(label(("open-detail", 0usize), cx).as_deref(), Some("Idle"));
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    let doing = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.model.activity().unwrap_or_default())
    };
    wait_until(cx, "the tool", |cx| doing(cx).starts_with("Read"));
    let (detail, doing) = cx.update(|window, cx| {
        window.render_frame(cx);
        let detail = window
            .find(("open-detail", 0usize))
            .label()
            .map(str::to_string);
        (detail.unwrap(), session.read(cx).model.activity().unwrap())
    });
    assert!(detail.starts_with(&doing), "{detail:?} for {doing:?}");
    assert!(label(("open-age", 0usize), cx).is_some());
    wait_until(cx, "the turn's end", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
    });
    assert_eq!(
        label(("open-detail", 0usize), cx).as_deref(),
        Some("Finished")
    );
}

/// Tab reaches a row, Enter opens it, and Shift+F10 opens its menu, which gives the focus back.
#[gpui_kit::test]
fn a_row_works_from_the_keyboard(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(open_row(0)).focused() == Some(true)
        })
    };
    cx.simulate_keystrokes("secondary-shift-k");
    for _ in 0..100 {
        if focused(cx) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    assert!(focused(cx), "Tab reaches the row");
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
    let archive = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label("Archive").is_some()
        })
    };
    assert!(archive(cx), "its menu is open");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!archive(cx) && focused(cx));
    cx.update(|window, cx| window.press("enter", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes[0].session(), Some(&w.sessions[0]))
    });
}

#[test]
fn inbox_row_status_follows_the_ladder() {
    let mut m = ChatModel::default();
    assert_eq!(detail(&m, 0), Detail::Idle);
    m.done = true;
    assert_eq!(detail(&m, 3), Detail::Finished(3));
    m.plan_written = true;
    assert_eq!(detail(&m, 3), Detail::PlanWritten);
    m.state = TurnState::Working;
    assert!(matches!(detail(&m, 3), Detail::Doing(_)));
    m.state = TurnState::Error("exit 1".into());
    assert_eq!(detail(&m, 3), Detail::Exited);
    m.state = TurnState::Idle;
    m.on_question(asking("Which one?"));
    assert!(matches!(detail(&m, 3), Detail::Question { .. }));
    m.on_permission(request("Run ls", false, None));
    assert!(
        matches!(detail(&m, 3), Detail::Approval { .. }),
        "approval first"
    );
    m.state = TurnState::Idle;
    m.lifecycle = Lifecycle::Snoozed { until: 1, at: 0 };
    assert!(matches!(detail(&m, 3), Detail::Until(_)));
    m.lifecycle = Lifecycle::Done;
    assert_eq!(detail(&m, 3), Detail::MarkedDone);
}

#[gpui_kit::test]
fn inbox_row_reads_wants_to_edit_file(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    let session = start_now(&workspace, cx);
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "needs you", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    assert_eq!(row_words(0, cx), "Wants to edit notes.md");
}

#[test]
fn inbox_row_reads_wants_to_edit_n_files() {
    use crate::chat::{ChatItem, ToolItem};
    use wai_agent::ToolStatus;
    let diff = |path: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: None,
        new_text: String::new(),
    };
    let tool = |diffs: Vec<wai_agent::FileDiff>| {
        ChatItem::Tool(ToolItem {
            id: "t".into(),
            title: "Edit".into(),
            kind: "edit".into(),
            status: ToolStatus::InProgress,
            text: String::new(),
            diffs,
            locations: vec![],
            first_sight: vec![],
            expanded: false,
            subagent: None,
        })
    };
    let mut m = ChatModel::default();
    m.items.push(tool(vec![diff("a.rs"), diff("b.rs")]));
    m.on_permission(request("Edit", true, None));
    assert_eq!(words(&detail(&m, 0)), "Wants to edit 2 files");
    m.waiting.clear();
    m.items = vec![tool(vec![diff("src/notes.md")])];
    m.on_permission(request("Edit", true, None));
    assert_eq!(words(&detail(&m, 0)), "Wants to edit notes.md");
}

#[test]
fn inbox_row_reads_wants_approval_title() {
    let mut m = ChatModel::default();
    m.on_permission(request("Run ls", false, None));
    assert_eq!(words(&detail(&m, 0)), "Wants approval: Run ls");
}

#[gpui_kit::test]
fn inbox_row_reads_asks_question(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-question"));
    let session = start_now(&workspace, cx);
    let question = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| match s.model.waiting.first() {
            Some(crate::chat::ChatItem::Question { request, .. }) => Some(request.message.clone()),
            _ => None,
        })
    };
    cx.simulate_input("ask");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the question", |cx| question(cx).is_some());
    let asked = question(cx).unwrap();
    assert_eq!(
        row_words(0, cx),
        format!("Asks: {}", asked.replace('\n', " "))
    );
}

#[gpui_kit::test]
fn inbox_row_leads_with_the_subagent(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--subagent --ask-permission"));
    let session = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the subagent's request", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    let row = row_words(0, cx);
    assert!(
        row.starts_with("Explore the code wants to edit "),
        "{row:?}"
    );

    let who = Some("Explore".to_string());
    let approval = Detail::Approval {
        who: who.clone(),
        title: "Run ls".into(),
    };
    let question = Detail::Question {
        who,
        text: "Which?".into(),
    };
    assert_eq!(words(&approval), "Explore wants approval: Run ls");
    assert_eq!(words(&question), "Explore asks: Which?");
}

/// The pull request takes the time's place.
#[gpui_kit::test]
fn cpr_row_shows_the_pr_tag_in_place_of_the_time(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    workspace.update(cx, |w, cx| {
        for session in &w.sessions {
            session.update(cx, |s, _| s.since = Some(Instant::now()));
        }
        cx.notify();
    });
    assert!(label(("open-age", 0usize), cx).is_some());
    link_pr(&workspace, 0, 42, |_| {}, cx);
    assert_eq!(label(("open-pr-grey", 0usize), cx).as_deref(), Some("#42"));
    assert_eq!(label(("open-age", 0usize), cx), None, "in place of");
    assert!(label(("open-age", 1usize), cx).is_some(), "one without");
}

#[gpui_kit::test]
fn cpr_row_tag_takes_its_tone(cx: &mut TestAppContext) {
    use wai_settings::{Check, CheckStatus, PrState};
    let (workspace, cx) = with_idle(4, cx);
    let check = |status| Check {
        name: "ci".into(),
        status,
        started: None,
        finished: None,
        link: String::new(),
    };
    link_pr(
        &workspace,
        0,
        1,
        |p| p.checks = vec![check(CheckStatus::Failed)],
        cx,
    );
    link_pr(&workspace, 1, 2, |p| p.conflict = true, cx);
    link_pr(&workspace, 2, 3, |p| p.state = PrState::Merged, cx);
    link_pr(&workspace, 3, 4, |p| p.state = PrState::Closed, cx);
    assert_eq!(label(("open-pr-red", 0usize), cx).as_deref(), Some("#1"));
    assert_eq!(label(("open-pr-red", 1usize), cx).as_deref(), Some("#2"));
    assert_eq!(
        label(("open-pr-green", 2usize), cx).as_deref(),
        Some("#3, merged")
    );
    assert_eq!(label(("open-pr-grey", 3usize), cx).as_deref(), Some("#4"));
}

#[gpui_kit::test]
fn cpr_active_row_reads_the_pr_subtitle(cx: &mut TestAppContext) {
    use wai_settings::{Check, CheckStatus, PrReview};
    let (workspace, cx) = with_idle(5, cx);
    let check = |status| Check {
        name: "ci".into(),
        status,
        started: None,
        finished: None,
        link: String::new(),
    };
    link_pr(&workspace, 0, 10, |p| p.conflict = true, cx);
    link_pr(
        &workspace,
        1,
        11,
        |p| p.checks = vec![check(CheckStatus::Failed)],
        cx,
    );
    link_pr(
        &workspace,
        2,
        12,
        |p| p.review = PrReview::ChangesRequested { by: "ana".into() },
        cx,
    );
    link_pr(
        &workspace,
        3,
        13,
        |p| p.checks = vec![check(CheckStatus::Running)],
        cx,
    );
    link_pr(&workspace, 4, 14, |_| {}, cx);
    let words: Vec<_> = (0..5).map(|ix| row_words(ix, cx)).collect();
    assert_eq!(
        words,
        [
            "Conflict on #10",
            "Checks failed on #11",
            "Changes requested on #12",
            "Checks running on #13",
            "Waiting on review"
        ]
    );
}

#[gpui_kit::test]
fn cpr_working_or_needs_you_keep_their_subtitle(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    link_pr(&workspace, 0, 10, |p| p.conflict = true, cx);
    link_pr(&workspace, 1, 11, |p| p.conflict = true, cx);
    let session = |ix: usize, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.sessions[ix].clone())
    };
    session(0, cx).update(cx, |s, cx| {
        s.model.state = TurnState::Working;
        cx.notify();
    });
    session(1, cx).update(cx, |s, cx| {
        s.model.state = TurnState::Error("boom".into());
        cx.notify();
    });
    cx.run_until_parked();
    let (a, b) = (row_words(0, cx), row_words(1, cx));
    assert_eq!(a, "Thinking…", "working keeps R-01's words");
    assert_eq!(b, "Agent exited, restart to continue");
}

#[gpui_kit::test]
fn cpr_done_row_reads_merged_or_closed(cx: &mut TestAppContext) {
    use wai_settings::PrState;
    let (workspace, cx) = with_idle(2, cx);
    link_pr(&workspace, 0, 40, |p| p.state = PrState::Merged, cx);
    link_pr(&workspace, 1, 41, |p| p.state = PrState::Closed, cx);
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    park(&workspace, 1, Lifecycle::Done, TurnState::Idle, cx);
    let mut words = vec![row_words(0, cx), row_words(1, cx)];
    words.sort();
    assert_eq!(words, ["Closed #41", "Merged in #40"]);
}

#[gpui_kit::test]
fn inbox_row_reads_agent_exited(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(
        &workspace,
        0,
        Lifecycle::Active,
        TurnState::Error("exit 1".into()),
        cx,
    );
    assert_eq!(row_words(0, cx), "Agent exited, restart to continue");
}

#[gpui_kit::test]
fn inbox_row_reads_finished_with_files(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
    let flags = |files: &[&std::path::Path]| {
        let edits = files.iter().map(|f| format!("--edit {}", f.display()));
        edits.collect::<Vec<_>>().join(" ")
    };
    let (workspace, cx) = open(cx, fake_settings(&flags(&[&a, &b])));
    let session = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the first request", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    while session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou) {
        click("perm-allow_once", cx);
        wait_until(cx, "the next step", |cx| {
            session.read_with(cx, |s, _| s.model.state != TurnState::NeedsYou)
                || !session.read_with(cx, |s, _| s.model.waiting.is_empty())
        });
    }
    wait_until(cx, "the turn's end", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
    });
    assert_eq!(row_words(0, cx), "Finished, 2 files changed");
    assert_eq!(words(&Detail::Finished(1)), "Finished, 1 file changed");
    assert_eq!(words(&Detail::Finished(2)), "Finished, 2 files changed");
}

#[gpui_kit::test]
fn inbox_row_reads_finished(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the turn's end", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::Idle && s.model.done)
    });
    assert_eq!(row_words(0, cx), "Finished");
}

#[gpui_kit::test]
fn inbox_row_reads_plan_written(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    session.update(cx, |s, cx| {
        s.model.done = true;
        s.model.plan_written = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(row_words(0, cx), "Plan written");
}

#[gpui_kit::test]
fn inbox_row_reads_what_the_agent_does(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--steps 1 --chunk-delay-ms 300"));
    let session = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the tool", |cx| {
        let doing = session.read_with(cx, |s, _| s.model.activity().unwrap_or_default());
        doing.starts_with("Read")
    });
    let doing = session.read_with(cx, |s, _| s.model.activity().unwrap());
    assert!(row_words(0, cx).starts_with(&doing));
}

#[gpui_kit::test]
fn inbox_row_reads_idle(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(1, cx);
    assert_eq!(row_words(0, cx), "Idle");
}

#[gpui_kit::test]
fn inbox_done_row_reads_marked_as_done(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    assert_eq!(row_words(0, cx), "Marked as done");
}

#[gpui_kit::test]
fn inbox_snoozed_row_reads_until(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    let until = crate::lifecycle::unix_now() + 3600;
    park(&workspace, 0, snoozed(until), TurnState::Idle, cx);
    let want = crate::lifecycle::row_until(until, chrono::Local::now());
    assert_eq!(row_words(0, cx), want);
    assert!(want.starts_with("Until "));
}

#[gpui_kit::test]
fn inbox_each_status_has_its_glyph(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    let glyph = |cx: &mut VisualTestContext| label(("open-glyph", 0usize), cx).unwrap();
    let flags = |done: bool, plan: bool, cx: &mut VisualTestContext| {
        session.update(cx, |s, _| {
            s.model.done = done;
            s.model.plan_written = plan;
        });
    };
    for (state, name) in [
        (TurnState::Working, "Working"),
        (TurnState::NeedsYou, "Needs you"),
        (TurnState::Error("exit 1".into()), "Error"),
        (TurnState::Idle, "Idle"),
    ] {
        park(&workspace, 0, Lifecycle::Active, state, cx);
        assert_eq!(glyph(cx), name);
    }
    flags(true, false, cx);
    park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
    assert_eq!(glyph(cx), "Finished");
    flags(true, true, cx);
    park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
    assert_eq!(glyph(cx), "Plan written");
    flags(false, false, cx);
    session.update(cx, |s, _| {
        s.model.on_permission(request("Run ls", false, None))
    });
    park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
    assert_eq!(glyph(cx), "Needs you", "an approval keeps the hand");
    session.update(cx, |s, _| {
        s.model.waiting.clear();
        s.model.on_question(asking("Which?"));
    });
    park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
    assert_eq!(glyph(cx), "Question", "a question has its own glyph");
    session.update(cx, |s, _| s.model.waiting.clear());
    park(&workspace, 0, snoozed(i64::MAX), TurnState::Idle, cx);
    assert_eq!(glyph(cx), "Snoozed");
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    assert_eq!(glyph(cx), "Done");
}

#[test]
fn inbox_only_waiting_titles_are_semibold() {
    let mut waiting = ChatModel::default();
    waiting.on_permission(request("Run ls", false, None));
    let mut edit = ChatModel::default();
    edit.on_permission(request("Write", true, None));
    let mut asking_model = ChatModel::default();
    asking_model.on_question(asking("Which?"));
    for m in [&waiting, &edit, &asking_model] {
        assert!(waits(&detail(m, 0)));
    }
    let with = |f: &dyn Fn(&mut ChatModel)| {
        let mut m = ChatModel::default();
        f(&mut m);
        m
    };
    let errored = with(&|m| m.state = TurnState::Error("exit 1".into()));
    let working = with(&|m| m.state = TurnState::Working);
    let finished = with(&|m| m.done = true);
    let snoozed_model = with(&|m| m.lifecycle = Lifecycle::Snoozed { until: 1, at: 0 });
    let done = with(&|m| m.lifecycle = Lifecycle::Done);
    for m in [
        &errored,
        &working,
        &finished,
        &snoozed_model,
        &done,
        &ChatModel::default(),
    ] {
        assert!(!waits(&detail(m, 0)));
    }
}

#[gpui_kit::test]
fn r06_nested_rows_step_in_with_lines(cx: &mut TestAppContext) {
    let (_workspace, cx) = chain(cx);
    let x =
        |ix: usize, cx: &mut VisualTestContext| bounds_of(("open-glyph", ix), cx).unwrap().origin.x;
    let root = x(0, cx);
    assert_eq!(x(1, cx) - root, px(22.), "a child, one level in");
    assert_eq!(x(2, cx) - root, px(44.), "a grandchild, two levels in");

    let row = |ix: usize, cx: &mut VisualTestContext| bounds_of(("open-row", ix), cx).unwrap();
    let (r0, r1, r2) = (row(0, cx), row(1, cx), row(2, cx));
    let stem = bounds_of(("row-stem", 0usize), cx).unwrap();
    assert_eq!(
        stem.origin.x - r0.origin.x,
        px(25.),
        "the stem under the middle of the face"
    );
    assert_eq!(stem.origin.y - r0.origin.y, px(42.));
    assert_eq!(stem.size.width, px(1.));
    assert_eq!(stem.bottom(), r0.bottom(), "down to the next row");
    assert!(
        bounds_of(("row-stem", 2usize), cx).is_none(),
        "no children, no stem"
    );

    let tick = bounds_of(("row-tick", 1usize), cx).unwrap();
    assert_eq!(tick.origin.x - r1.origin.x, px(25.));
    assert_eq!(tick.origin.y - r1.origin.y, px(25.), "at mid-height");
    assert_eq!((tick.size.width, tick.size.height), (px(5.), px(1.)));

    // Row 1 is the last child of 0, row 2 the last of 1.
    let rail = bounds_of(("row-rail", 8usize + 1), cx).unwrap();
    assert_eq!(rail.origin.x - r1.origin.x, px(25.), "the level 1 rail");
    assert_eq!(rail.size.height, px(25.), "the last child's rail is short");
    assert!(
        bounds_of(("row-rail", 2usize * 8 + 1), cx).is_none(),
        "no line past a last child"
    );
    let rail = bounds_of(("row-rail", 2usize * 8 + 2), cx).unwrap();
    assert_eq!(rail.origin.x - r2.origin.x, px(47.), "the level 2 rail");
    assert_eq!(rail.size.height, px(25.));
    let tick = bounds_of(("row-tick", 2usize), cx).unwrap();
    assert_eq!(tick.origin.x - r2.origin.x, px(47.));
    assert!(
        bounds_of(("row-tick", 0usize), cx).is_none(),
        "a root has no tick"
    );
}

#[gpui_kit::test]
fn r06_child_row_keeps_its_parts(cx: &mut TestAppContext) {
    let (workspace, cx) = chain(cx);
    workspace.update(cx, |w, cx| {
        w.sessions[1].update(cx, |s, _| s.since = Some(std::time::Instant::now()));
        cx.notify();
    });
    assert_eq!(label(("open", 1usize), cx).as_deref(), Some("Session 1"));
    assert!(label(("open-glyph", 1usize), cx).is_some(), "its glyph");
    assert!(label(("open-detail", 1usize), cx).is_some(), "its subtitle");
    assert!(label(("open-age", 1usize), cx).is_some(), "its time");
}

#[gpui_kit::test]
fn r06_child_row_hover_names_its_opener(cx: &mut TestAppContext) {
    let (_workspace, cx) = chain(cx);
    let tip = |ix: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let row = window.find(("open", ix));
            row.description().map(|d| d.to_string())
        })
    };
    assert_eq!(tip(1, cx).as_deref(), Some("Started by Session 0"));
    assert_eq!(tip(2, cx).as_deref(), Some("Started by Session 1"));
    assert_eq!(tip(0, cx), None, "a session nobody opened has none");
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_subtitle_has_no_subagent_extra(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    let before = label(("open-detail", 0usize), cx);
    for id in ["a", "b"] {
        session.update(cx, |s, cx| {
            s.handle_event(
                &SessionEvent::Subagent(wai_agent::SubagentPatch {
                    id: id.into(),
                    title: Some(id.into()),
                    state: Some(wai_agent::SubagentState::Running),
                    ..Default::default()
                }),
                cx,
            )
        });
    }
    cx.run_until_parked();
    let after = label(("open-detail", 0usize), cx);
    assert!(before.is_some());
    assert_eq!(after, before, "no \"2 subagents\" in the line's name");
    assert!(!after.unwrap().contains("subagent"));
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_running_subagents_get_child_rows(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::{Done, NeedsYou, Running};
    let (_workspace, session, cx) =
        with_subagents(&[("a", Running), ("b", NeedsYou), ("c", Done)], cx);
    assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
    assert_eq!(label(sub_row(1), cx).as_deref(), Some("B"));
    assert_eq!(label(sub_row(2), cx), None, "a Done subagent has no row");
    patch(&session, "a", Done, cx);
    assert_eq!(label(sub_row(0), cx).as_deref(), Some("B"), "its row left");
    assert_eq!(label(sub_row(1), cx), None);
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_child_rows_step_in_with_a_line(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (_workspace, _session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
    let x = |id: (&'static str, usize), cx: &mut VisualTestContext| {
        bounds_of(id, cx).expect("drawn").origin.x
    };
    assert_eq!(
        x(("sub-glyph", 0usize), cx) - x(("open-glyph", 0), cx),
        px(22.),
        "one step in"
    );
    assert!(
        bounds_of(("row-stem", 0usize), cx).is_some(),
        "hangs from the session"
    );
    assert!(bounds_of(("sub-tick", 0usize), cx).is_some());
    assert!(bounds_of(("sub-tick", 1usize), cx).is_some());
    // The first row's line goes on to the next row; the last ends at its tick.
    let h = |ix: usize, cx: &mut VisualTestContext| {
        bounds_of(("sub-rail", ix * 8 + 1), cx).map(|b| b.size.height)
    };
    assert_eq!(h(0, cx), Some(px(24.)), "goes on");
    assert_eq!(h(1, cx), Some(px(12.)), "ends at its tick");
    let stem = bounds_of(("row-stem", 0usize), cx).unwrap();
    let first = bounds_of(sub_row(0), cx).unwrap();
    assert_eq!(stem.bottom(), first.top(), "the stem meets the first row");
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_child_row_is_one_24pt_line(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (_workspace, _session, cx) = with_subagents(&[("a", Running)], cx);
    assert_eq!(bounds_of(sub_row(0), cx).unwrap().size.height, px(24.));
    assert!(
        label(("open-detail", 1usize), cx).is_none(),
        "no second line"
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_running_glyph_spins_and_needs_you_shows_the_hand(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::{NeedsYou, Running};
    let (_workspace, _session, cx) = with_subagents(&[("a", Running), ("b", NeedsYou)], cx);
    assert_eq!(label(("sub-glyph", 0usize), cx).as_deref(), Some("Running"));
    assert_eq!(
        label(("sub-glyph", 1usize), cx).as_deref(),
        Some("Needs you")
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_glyph_mapping_is_one_table(cx: &mut TestAppContext) {
    use crate::sidebar::glyphs::SubGlyph::{self, *};
    use wai_agent::SubagentState::{NeedsYou, Running};
    let (_workspace, cx) = open(cx, fake_settings(""));
    cx.update(|_, cx| {
        let look = |g: SubGlyph| (g.name(), g.opacity(), g.tone(cx));
        assert_eq!(SubGlyph::of(Running, false), Spinner);
        assert_eq!(SubGlyph::of(NeedsYou, false), Hand);
        assert_eq!(SubGlyph::of(NeedsYou, true), Hand, "needing you beats idle");
        assert_eq!(SubGlyph::of(Running, true), Idle);
        assert_eq!(look(Spinner), ("Running", 1., crate::aurora::ceu(cx)));
        assert_eq!(look(Hand), ("Needs you", 1., crate::aurora::brasa(cx)));
        assert_eq!(look(Idle), ("Idle", 1., crate::aurora::borda_forte(cx)));
        assert_eq!(look(Fold), ("Idle", 0.6, crate::aurora::borda_forte(cx)));
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_each_state_draws_its_own_glyph(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::{NeedsYou, Running};
    let (workspace, session, cx) = with_subagents(
        &[
            ("a", Running),
            ("b", NeedsYou),
            ("c", Running),
            ("d", Running),
        ],
        cx,
    );
    go_quiet(&workspace, &session, &["c", "d"], cx);
    let drawn = |id: (&'static str, usize), cx: &mut VisualTestContext| bounds_of(id, cx);
    assert!(
        drawn(("sub-glyph-spinner", 0), cx).is_some(),
        "running spins"
    );
    assert!(drawn(("sub-glyph-dot", 0), cx).is_none());
    assert!(
        drawn(("sub-glyph-spinner", 1), cx).is_none(),
        "the hand is no spinner"
    );
    assert!(drawn(("sub-glyph-dot", 1), cx).is_none());
    assert_eq!(
        label(("sub-glyph", 1usize), cx).as_deref(),
        Some("Needs you")
    );
    let fold = drawn(("sub-fold-glyph", 2), cx).unwrap();
    let dot = drawn(("sub-glyph-dot", 2), cx).expect("the fold's glyph has a centre dot");
    assert_eq!(dot.size, size(px(7.), px(7.)));
    assert_eq!(dot.center(), fold.center(), "the dot sits at the centre");
    assert!(drawn(("sub-glyph-spinner", 2), cx).is_none());
}

#[test]
fn r15_age_counts_from_start() {
    let t = Instant::now();
    let at = |s: u64| crate::sidebar::rows::sub_age(t, t + Duration::from_secs(s));
    assert_eq!(
        [0, 42, 65, 130, 3599, 3600].map(at),
        ["0:00", "0:42", "1:05", "2:10", "59:59", "1h"]
    );
}

/// With no turn running its time still goes on, second by second, as the one in the agent
/// list under the prompt box.
#[cfg(unix)]
#[gpui_kit::test]
fn r15_age_goes_on_between_turns(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::{Done, Running};
    let (_workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    assert!(!session.read_with(cx, |s, _| s.model.in_turn));
    let now = cx.executor().now();
    session.update(cx, |s, _| {
        s.model.subagents[0].started = now - Duration::from_secs(125);
    });
    let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = seen.clone();
    cx.update(|_, cx| {
        cx.observe(&line, move |_, _| count.set(count.get() + 1))
            .detach()
    });
    let age = line.read_with(cx, |l, _| l.element("age"));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(seen.get(), 2, "once a second");
    assert_eq!(label(age, cx).as_deref(), Some("2:07"));
    // Once it ends nothing ticks.
    patch(&session, "a", Done, cx);
    seen.set(0);
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(seen.get(), 0);
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_child_row_tooltips(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (_workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    session.update(cx, |s, cx| {
        let said = SessionEvent::SubagentSaid {
            id: "a".into(),
            thought: false,
            text: "first\nlooking at the sidebar".into(),
        };
        s.handle_event(&said, cx);
    });
    cx.run_until_parked();
    let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
    let id = line.read_with(cx, |l, _| l.element("line"));
    let tip = |id: ElementId, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).description().map(|d| d.to_string())
        })
    };
    assert_eq!(
        tip(id.into(), cx).as_deref(),
        Some("A - looking at the sidebar"),
        "the whole line"
    );
    assert_eq!(
        tip(("sub-glyph", 0usize).into(), cx).as_deref(),
        Some("Running")
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_started_by_tooltip_stays(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, cx) = with_idle(2, cx);
    opened_by(&workspace, 1, 0, cx);
    let parent = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    parent.update(cx, |s, _| s.subagents_open = true);
    patch(&parent, "a", Running, cx);
    assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
    let tip = cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .find(("open", 1usize))
            .description()
            .map(|d| d.to_string())
    });
    assert_eq!(tip.as_deref(), Some("Started by Session 0"));
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_detail_and_age_are_a_view_of_their_own(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
    let (sidebar, own) = (
        std::rc::Rc::new(std::cell::Cell::new(0)),
        std::rc::Rc::new(std::cell::Cell::new(0)),
    );
    let (a, b) = (sidebar.clone(), own.clone());
    cx.update(|_, cx| {
        cx.observe(&workspace, move |_, _| a.set(a.get() + 1))
            .detach();
        cx.observe(&line, move |_, _| b.set(b.get() + 1)).detach();
    });
    session.update(cx, |s, cx| {
        let said = SessionEvent::SubagentSaid {
            id: "a".into(),
            thought: false,
            text: "reading".into(),
        };
        s.handle_event(&said, cx);
    });
    cx.run_until_parked();
    assert_eq!(sidebar.get(), 0, "the sidebar is not rebuilt");
    assert!(own.get() >= 1, "the row's own view repaints");
    let id = line.read_with(cx, |l, _| l.element("line"));
    assert_eq!(label(id, cx).as_deref(), Some("A - reading"));
}
/// Makes subagent `ids` of `session` silent for two minutes, and has the sidebar rebuilt.
#[cfg(unix)]
fn go_quiet(
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    ids: &[&str],
    cx: &mut VisualTestContext,
) {
    let now = cx.executor().now();
    session.update(cx, |s, _| {
        for sub in s
            .model
            .subagents
            .iter_mut()
            .filter(|a| ids.contains(&&*a.id))
        {
            sub.last_event = now - Duration::from_secs(120);
        }
    });
    workspace.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_fold_click_toggles_and_is_remembered(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) =
        with_subagents(&[("a", Running), ("b", Running), ("c", Running)], cx);
    go_quiet(&workspace, &session, &["b", "c"], cx);
    // a, then the fold (key 1); b and c stay folded.
    assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
    assert_eq!(
        label(("sub-fold", 1usize), cx).as_deref(),
        Some("Show 2 idle subagents")
    );
    assert_eq!(label(sub_row(2), cx), None, "folded");
    press(("sub-fold", 1usize), cx);
    assert_eq!(
        label(("sub-fold", 1usize), cx).as_deref(),
        Some("Hide 2 idle subagents")
    );
    assert_eq!(label(sub_row(2), cx).as_deref(), Some("B"));
    assert_eq!(label(sub_row(3), cx).as_deref(), Some("C"));
    assert_eq!(label(("sub-glyph", 2usize), cx).as_deref(), Some("Idle"));
    // Hiding the session's rows and showing them again keeps the fold open.
    press(("open-chip", 0usize), cx);
    assert_eq!(label(sub_row(0), cx), None);
    press(("open-chip", 0usize), cx);
    assert_eq!(label(sub_row(2), cx).as_deref(), Some("B"), "remembered");
    // Another session has its own.
    let other = start_now(&workspace, cx);
    assert!(!other.read_with(cx, |s, _| s.idle_open));
    assert!(session.read_with(cx, |s, _| s.idle_open));
    press(("sub-fold", 1usize), cx);
    assert_eq!(label(sub_row(2), cx), None, "folded again");
}

/// SR-12, SR-32, SR-33: the executor's clock alone folds a silent subagent: its row leaves,
/// the fold row comes, and nothing back-dates an event or notifies by hand.
#[cfg(unix)]
#[gpui_kit::test]
fn r15_the_timer_alone_folds_a_silent_subagent(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (_workspace, _session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
    assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
    assert_eq!(label(sub_row(1), cx).as_deref(), Some("B"));
    assert_eq!(label(("sub-fold", 0usize), cx), None, "nothing is idle yet");
    cx.executor().advance_clock(Duration::from_secs(59));
    cx.run_until_parked();
    assert_eq!(label(("sub-fold", 0usize), cx), None, "59 s is not 60");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(
        label(("sub-fold", 0usize), cx).as_deref(),
        Some("Show 2 idle subagents")
    );
    assert_eq!(label(sub_row(1), cx), None, "the rows left for the fold");
}

/// SR-23, SR-33: a folded or hidden subagent has no line and no age timer.
#[cfg(unix)]
#[gpui_kit::test]
fn r15_only_shown_rows_have_a_line(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (_workspace, session, cx) =
        with_subagents(&[("a", Running), ("b", Running), ("c", Running)], cx);
    let lines = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let mut ids: Vec<_> = s.sub_lines.keys().cloned().collect();
            ids.sort();
            ids
        })
    };
    assert_eq!(lines(cx), ["a", "b", "c"]);
    cx.executor().advance_clock(Duration::from_secs(59));
    patch(&session, "a", Running, cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(lines(cx), ["a"], "b and c are folded");
    press(("sub-fold", 1usize), cx);
    assert_eq!(lines(cx), ["a", "b", "c"], "unfolding shows them");
    press(("sub-fold", 1usize), cx);
    assert_eq!(lines(cx), ["a"], "folding drops it");
    press(("open-chip", 0usize), cx);
    assert_eq!(lines(cx), Vec::<String>::new(), "hidden: none");
    press(("open-chip", 0usize), cx);
    assert_eq!(lines(cx), ["a"]);
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_fold_row_look(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
    go_quiet(&workspace, &session, &["a", "b"], cx);
    assert_eq!(
        bounds_of(("sub-fold", 0usize), cx).unwrap().size.height,
        px(24.)
    );
    let row = bounds_of(("sub-fold", 0usize), cx).unwrap();
    let glyph = bounds_of(("sub-fold-glyph", 0usize), cx).unwrap();
    let chevron = bounds_of(("sub-fold-chevron", 0usize), cx).unwrap();
    assert_eq!(
        glyph.origin.x - row.origin.x,
        px(8. + 22. + 1.),
        "one step in"
    );
    assert!(
        chevron.right() > row.right() - px(24.),
        "the chevron is at the right"
    );
    assert_eq!(
        crate::sidebar::glyphs::IDLE_GLYPH_OPACITY,
        0.6,
        "a muted glyph at 60%"
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_parent_chip_shows_chevron_and_count(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::{NeedsYou, Running};
    let (workspace, session, cx) = with_subagents(&[("a", Running), ("b", NeedsYou)], cx);
    session.update(cx, |s, _| s.subagents_open = false);
    workspace.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let chip = ("open-chip", 0usize);
    assert_eq!(label(chip, cx).as_deref(), Some("Show 2 subagents"));
    assert_eq!(label(("open-more", 0usize), cx).as_deref(), Some("+2"));
    assert_eq!(
        label(("open-dot", 0usize), cx).as_deref(),
        Some("Needs you")
    );
    let x =
        |id: (&'static str, usize), cx: &mut VisualTestContext| bounds_of(id, cx).unwrap().origin.x;
    assert!(
        x(("open-chevron", 0), cx) < x(("open-dot", 0), cx)
            && x(("open-dot", 0), cx) < x(("open-more", 0), cx),
        "chevron, dot, +N"
    );
    press(chip, cx);
    assert_eq!(label(chip, cx).as_deref(), Some("Hide 2 subagents"));
    assert_eq!(
        label(("open-more", 0usize), cx),
        None,
        "no count while shown"
    );
    assert_eq!(label(("open-dot", 0usize), cx), None, "no dot while shown");
    // Only a subagent's chip: a session with none has no chip.
    let plain = start_now(&workspace, cx);
    assert!(plain.read_with(cx, |s, _| s.model.subagents.is_empty()));
    assert_eq!(label(("open-chip", 1usize), cx), None);
    // The dot shows nothing when every child is idle.
    patch(&session, "b", Running, cx);
    go_quiet(&workspace, &session, &["a", "b"], cx);
    press(chip, cx);
    assert_eq!(label(("open-more", 0usize), cx).as_deref(), Some("+2"));
    assert_eq!(label(("open-dot", 0usize), cx), None, "every child is idle");
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_rows_start_hidden_and_chevron_toggles(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    patch(&session, "a", Running, cx);
    assert!(!session.read_with(cx, |s, _| s.subagents_open));
    assert_eq!(label(sub_row(0), cx), None, "hidden at first");
    assert_eq!(label(("open-more", 0usize), cx).as_deref(), Some("+1"));
    press(("open-chip", 0usize), cx);
    assert_eq!(label(sub_row(0), cx).as_deref(), Some("A"));
    press(("open-chip", 0usize), cx);
    assert_eq!(label(sub_row(0), cx), None);
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_hidden_rows_are_not_built(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    let line = session.read_with(cx, |s, _| s.sub_lines["a"].clone());
    let id = line.read_with(cx, |l, _| l.element("line"));
    assert!(label(id.clone(), cx).is_some(), "built while shown");
    session.update(cx, |s, _| s.subagents_open = false);
    workspace.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(label(sub_row(0), cx), None);
    assert_eq!(label(id, cx), None, "its view is not drawn either");
    assert_eq!(label(("sub-glyph", 0usize), cx), None);
}

/// The session the focused pane shows, and each pane's session, for the open-the-subagent tests.
#[cfg(unix)]
fn shown(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Vec<Option<gpui_kit::EntityId>> {
    workspace.read_with(cx, |w, _| {
        (w.panes.iter())
            .map(|p| p.session().map(|s| s.entity_id()))
            .collect()
    })
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_click_enter_space_open_the_subagent(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running), ("b", Running)], cx);
    let other = start_now(&workspace, cx);
    let on_screen =
        |cx: &mut VisualTestContext| shown(&workspace, cx).contains(&Some(session.entity_id()));
    assert!(!on_screen(cx), "another session is open");
    let reset = |cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| s.open_drawer(None, cx));
        workspace.update(cx, |w, cx| {
            let pane = w.focused_pane;
            w.panes[pane] = crate::workspace::Pane::Session(other.clone());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(!on_screen(cx));
    };
    for (key, id) in [("space", "b"), ("enter", "a")] {
        tab_to_row(&workspace, if id == "a" { 0 } else { 1 }, cx);
        cx.update(|window, cx| window.press(key, cx));
        cx.run_until_parked();
        assert!(on_screen(cx), "{key} opens the session");
        assert_eq!(drawer_of(&session, cx).as_deref(), Some(id), "{key}");
        reset(cx);
    }
    press(sub_row(1), cx);
    assert!(on_screen(cx), "click opens the session");
    assert_eq!(drawer_of(&session, cx).as_deref(), Some("b"));
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_session_on_screen_only_opens_the_drawer(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::Running;
    let (workspace, session, cx) = with_subagents(&[("a", Running)], cx);
    let other = start_now(&workspace, cx);
    workspace.update(cx, |w, cx| {
        w.panes
            .push(crate::workspace::Pane::Session(session.clone()));
        cx.notify();
    });
    cx.run_until_parked();
    let before = (
        shown(&workspace, cx),
        workspace.read_with(cx, |w, _| w.focused_pane),
    );
    assert!(before.0.contains(&Some(other.entity_id())));
    assert!(before.0.contains(&Some(session.entity_id())));
    press(sub_row(0), cx);
    let after = (
        shown(&workspace, cx),
        workspace.read_with(cx, |w, _| w.focused_pane),
    );
    assert_eq!(after, before, "the panes stay as they were");
    assert_eq!(drawer_of(&session, cx).as_deref(), Some("a"));
}
