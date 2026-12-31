//! The Agents view's tests: its cards and the inspector, source control and pull request included.

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    Bounds, ElementId, Entity, Pixels, SharedString, TestAppContext, VisualTestContext, point, px,
    size,
};
use wai_settings::{AppState, Settings};

use super::{
    PlanEntry, context_fraction, line_counts, plan_progress, status_label, subagent_line, summary,
    usage_text,
};
use crate::aurora;
use crate::chat::TurnState;
use crate::chat::model::Subagent;
use crate::review::tests::{button_fill, fill, label_width, painted, quad_on, tip_on};
use crate::source_control::SourceControl;
use std::time::{Duration, Instant};
use wai_agent::SubagentState;

use crate::workspace::Pane;
use crate::workspace::Workspace;
use crate::workspace::tests::{
    click, fake_settings, open, open_at, start_now, summary_beside, wait_until,
};

#[test]
fn plan_rows_are_capped() {
    let entry = |i: usize| PlanEntry {
        content: format!("step {i}"),
        status: "pending".into(),
    };
    let plan: Vec<_> = (0..11).map(entry).collect();
    let text = summary("t", None, &plan, &[], None);
    assert!(
        text.contains("step 7") && !text.contains("step 8"),
        "{text}"
    );
    assert!(text.ends_with("; +3 more"), "{text}");
    assert!(!summary("t", None, &plan[..8], &[], None).contains("more"));
}

/// Only a live subagent has a line. Its state is the transcript's: one silent for a minute is
/// idle, whatever tool it has.
#[test]
fn subagent_lines_show_only_live_ones() {
    use SubagentState as S;
    let now = Instant::now();
    let line = |state, quiet, tool| {
        let sub = Subagent {
            id: "a".into(),
            title: "Explore".into(),
            kind: None,
            state,
            used: None,
            started: now,
            ended: None,
            turn: 1,
            said: Vec::new(),
            plan: Vec::new(),
            can_stop: false,
            last_event: now - Duration::from_secs(quiet),
        };
        subagent_line(&sub, tool, now)
    };
    let is = |state, line: &str| Some((state, line.to_string()));
    assert_eq!(
        line(S::Running, 59, Some("Read lib.rs")),
        is(TurnState::Working, "Explore, Running, Read lib.rs")
    );
    assert_eq!(
        line(S::Running, 60, Some("Read lib.rs")),
        is(TurnState::Idle, "Explore, Idle, Read lib.rs")
    );
    assert_eq!(
        line(S::NeedsYou, 60, None),
        is(TurnState::NeedsYou, "Explore, Needs you")
    );
    for state in [S::Done, S::Stopped, S::Failed, S::Ended, S::Unknown] {
        assert_eq!(line(state, 0, Some("Read")), None, "{state:?}");
    }
    assert_eq!(
        summary("t", None, &[], &["a, Idle".into()], None),
        "t; a, Idle"
    );
}

#[test]
fn labels_and_usage() {
    let err = TurnState::Error("x".into());
    assert_eq!(status_label(&TurnState::Working, true), Some("Working"));
    assert_eq!(status_label(&TurnState::NeedsYou, true), Some("Needs you"));
    assert_eq!(status_label(&err, false), Some("Error"));
    assert_eq!(status_label(&TurnState::Idle, true), Some("Finished"));
    assert_eq!(status_label(&TurnState::Idle, false), None);
    assert_eq!(status_label(&err, true), Some("Error"));
    assert_eq!(usage_text(12_300, 200_000), "12.3k / 200k (6%)");
    assert_eq!(usage_text(0, 0), "0 / 0 (0%)");
}

#[test]
fn context_fraction_clamps() {
    assert_eq!(context_fraction(82_000, 200_000), 0.41);
    assert_eq!(context_fraction(300, 200), 1.0);
    assert_eq!(context_fraction(5, 0), 0.0);
}

/// The steps of a plan, `done` first, then the one in hand, then the rest.
fn plan(done: usize, of: usize) -> Vec<PlanEntry> {
    let status = |ix| match ix {
        _ if ix < done => "completed",
        _ if ix == done => "in_progress",
        _ => "pending",
    };
    (0..of)
        .map(|ix| PlanEntry {
            content: format!("Step {}", ix + 1),
            status: status(ix).into(),
        })
        .collect()
}

/// What the session's header counts: the done steps, and the lines not committed yet. Neither is
/// there with nothing to count.
#[gpui_kit::test]
fn the_header_counts_steps_and_lines(cx: &mut TestAppContext) {
    use crate::source_control::tests::{in_repo, settle};
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, sc, cx) = in_repo(&repo, cx);
    assert_eq!(session.read_with(cx, |s, _| plan_progress(s)), None);
    session.update(cx, |s, _| s.model.plan = plan(3, 5));
    assert_eq!(session.read_with(cx, |s, _| plan_progress(s)), Some((3, 5)));

    // One line changed, three staged, one in a file Git does not track.
    assert_eq!(session.read_with(cx, line_counts), Some((5, 1)));
    crate::git::tests::commit_all(&repo, 5, "all");
    sc.update(cx, |sc, cx| sc.refresh(cx));
    settle(100, &sc, cx);
    assert_eq!(session.read_with(cx, line_counts), None, "all committed");
    let unread = unread(&session, &repo, cx);
    assert!(unread.read_with(cx, |sc, _| sc.status.is_none()));
    assert_eq!(session.read_with(cx, line_counts), None, "nothing read");
}

fn new_session(workspace: &Entity<Workspace>, n: usize, cx: &mut VisualTestContext) {
    start_now(workspace, cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), n);
}

#[gpui_kit::test]
fn agents_tab_shows_needs_you_and_plan(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-command --plan"));
    new_session(&workspace, 1, cx);
    let first = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    new_session(&workspace, 2, cx);
    let second = workspace.read_with(cx, |w, _| w.sessions[1].clone());

    // The focused pane holds the second session; the first needs the user, with a plan.
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(first.clone(), false, window, cx)));
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "needs you", |cx| {
        first.read_with(cx, |s, _| {
            s.model.state == TurnState::NeedsYou && s.model.plan.len() == 3
        })
    });
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.show(second.clone(), false, window, cx));
        window.render_frame(cx);
        window.click("place-room", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("agent-card", 1usize));
        let card = window.find(("agent-card", 0usize));
        let label = card.label().unwrap_or_default();
        for text in [
            ", Needs you",
            "; Read the code (completed)",
            "; Write the change (in_progress)",
            "; Run the tests (pending)",
        ] {
            assert!(label.contains(text), "{text:?} not in {label:?}");
        }
    });
    // A click shows it at the right, a double click opens it.
    click(("agent-card", 0usize), cx);
    assert!(found("room-preview", cx) && found(("room-answer", 0usize), cx));
    let at = place(("agent-card", 0usize), cx).center();
    cx.simulate_event(gpui_kit::MouseDownEvent {
        position: at,
        button: gpui_kit::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(gpui_kit::MouseUpEvent {
        position: at,
        button: gpui_kit::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes[w.focused_pane].session(), Some(&first));
    });
}

/// A background subagent waiting on its card, after the turn, has a line in the session's
/// panel; the line goes once it finishes.
#[gpui_kit::test]
fn agents_tab_lists_running_subagents(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(
        cx,
        fake_settings("--subagent --background --ask-permission"),
    );
    new_session(&workspace, 1, cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the subagent to need the user after the turn", |cx| {
        session.read_with(cx, |s, _| {
            s.model.done
                && s.model
                    .subagents
                    .iter()
                    .any(|a| a.state == SubagentState::NeedsYou)
        })
    });
    let label = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let card = window.find(("agent-card", 0usize));
            card.label().unwrap_or_default().to_string()
        })
    };
    click("place-room", cx);
    let text = label(cx);
    assert!(
        text.contains("; Explore the code, Needs you, Write notes.md"),
        "{text:?}"
    );
    assert!(!text.contains("running Explore the code"), "{text:?}");
    click(("agent-card", 0usize), cx);
    let row = crate::sidebar::tests::label(("agent-subagent", 0usize), cx);
    assert_eq!(
        row.as_deref(),
        Some("Explore the code, Needs you, Write notes.md")
    );

    click("place-room", cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("perm-allow_once", cx);
    });
    wait_until(cx, "the subagent to finish", |cx| {
        session.read_with(cx, |s, _| {
            s.model
                .subagents
                .iter()
                .any(|a| a.state == SubagentState::Done)
        })
    });
    click("place-room", cx);
    let text = label(cx);
    assert!(!text.contains("Explore the code"), "{text:?}");
}

fn found(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
}

fn place(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds()
    })
}

/// Where the words of the pull request's row `row` are.
fn pr_words(row: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within(row).find("pr-row-text").bounds()
    })
}

/// Summary opens over the sheet by default, moves beside the chat as a column, and moves back.
#[gpui_kit::test]
fn agents_move_to_the_right_and_back(cx: &mut TestAppContext) {
    let (_workspace, cx) = open(cx, Settings::default());
    cx.simulate_resize(size(px(1400.), px(900.)));
    assert!(cx.debug_bounds("tool-panel").is_none() && cx.debug_bounds("tool-column").is_none());

    click("topbar-agents", cx);
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert!(cx.debug_bounds("tool-column").is_none());

    click("tool-place", cx);
    let column = cx.debug_bounds("tool-column").expect("column drawn");
    let pane = cx.debug_bounds("pane-0").expect("pane drawn");
    assert!(column.left() >= pane.right(), "{column:?} {pane:?}");
    assert_eq!(column.size.width, px(crate::tools::COLUMN[0]));

    click("tool-place", cx);
    assert!(cx.debug_bounds("tool-panel").is_some());
    assert!(cx.debug_bounds("tool-column").is_none());
    click("topbar-agents", cx);
    assert!(cx.debug_bounds("tool-panel").is_none());
}

/// The right bar's button and the shortcut show and hide Summary; its header closes, moves, and
/// widens it.
#[gpui_kit::test]
fn agents_panel_collapses(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    cx.simulate_resize(size(px(1400.), px(900.)));
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        let drawn = cx.debug_bounds("tool-panel").is_some();
        assert_eq!(
            drawn,
            workspace.read_with(cx, |w, cx| w.inspector_shown(cx))
        );
        drawn
    };
    assert!(!shown(cx));
    type Press = fn(&mut VisualTestContext);
    let ways: [(&str, Press); 2] = [
        ("the right bar", |cx| click("topbar-agents", cx)),
        ("the keys", |cx| cx.simulate_keystrokes("secondary-alt-b")),
    ];
    for (way, press) in ways {
        press(cx);
        assert!(shown(cx), "{way} shows it");
        assert!(found("topbar-agents", cx));
        press(cx);
        assert!(!shown(cx), "{way} hides it");
    }
}

/// Where Extensions or Settings covers the project, Summary's key uncovers it and shows it.
#[gpui_kit::test]
fn agents_toggle_uncovers_the_inspector(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    cx.simulate_resize(size(px(1400.), px(900.)));
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.debug_bounds("tool-panel").is_some()
    };
    for open_first in [false, true] {
        if open_first {
            click("topbar-agents", cx);
        }
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.show_extensions(window, cx);
            })
        });
        assert!(!shown(cx), "Extensions covers it");
        cx.simulate_keystrokes("secondary-alt-b");
        assert!(shown(cx), "it was open: {open_first}");
        click("topbar-agents", cx);
    }
    for open_first in [false, true] {
        if open_first {
            click("topbar-agents", cx);
        }
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_settings(crate::settings_view::Section::Ai, None, window, cx)
            })
        });
        assert!(!shown(cx), "Settings covers it");
        cx.simulate_keystrokes("secondary-alt-b");
        assert!(shown(cx), "it was open: {open_first}");
        click("topbar-agents", cx);
    }
}

/// A column stands beside the sheet from 1080 px up; narrower, it floats over the sheet instead.
#[gpui_kit::test]
fn narrow_window_shows_the_sidebar_or_the_inspector(cx: &mut TestAppContext) {
    let (_workspace, cx) = open(cx, Settings::default());
    cx.simulate_resize(size(px(1400.), px(900.)));
    click("topbar-agents", cx);
    click("tool-place", cx);
    assert!(cx.debug_bounds("tool-column").is_some());
    assert!(cx.debug_bounds("tool-panel").is_none());

    cx.simulate_resize(size(px(760.), px(640.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("tool-column").is_none());
    assert!(cx.debug_bounds("tool-panel").is_some());

    cx.simulate_resize(size(px(1400.), px(900.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.debug_bounds("tool-column").is_some());
    assert!(cx.debug_bounds("tool-panel").is_none());
}

/// Which tool is open, whether it stands beside the chat, and whether it is widened are saved and
/// restored.
#[gpui_kit::test]
fn agents_position_is_saved_and_restored(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_tool: Some("wai.agents-toggle".into()),
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, Settings::default(), Some(path.clone()));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |w, cx| w.inspector_shown(cx)));
    assert!(cx.debug_bounds("tool-panel").is_some());

    click("tool-place", cx);
    let state = AppState::load(&path);
    assert_eq!(state.column_tool.as_deref(), Some("wai.agents-toggle"));
    assert_eq!(state.beside.get("wai.agents-toggle"), Some(&true));
    click("topbar-agents", cx);
    assert_eq!(AppState::load(&path).column_tool, None);
}

/// On the right there are no session cards (the inspector lists the open session's agents),
/// and the right bar's button counts the sessions that need the user.
#[gpui_kit::test]
fn right_panel_card_shows_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    cx.simulate_resize(size(px(1400.), px(900.)));
    new_session(&workspace, 1, cx);
    let first = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    new_session(&workspace, 2, cx);
    let second = workspace.read_with(cx, |w, _| w.sessions[1].clone());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.show(first.clone(), false, window, cx);
            w.open_tool(crate::tools::Tool::Summary, window, cx);
        })
    });
    let label = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let button = window.find("topbar-agents");
            button.label().unwrap_or_default().to_string()
        })
    };
    assert_eq!(label(cx), "Hide summary (⌘⌥B)");
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "needs you", |cx| {
        first.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.show(second.clone(), false, window, cx);
            w.open_tool(crate::tools::Tool::Summary, window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(label(cx), "Hide summary (⌘⌥B). 1 needs you");

    // The inspector lists no other session's card.
    assert!(!found(("agent-card", 0usize), cx));
}

/// Opens the workspace with Summary beside the chat and a window wide enough for its column.
fn open_inspector<'a>(
    cx: &'a mut TestAppContext,
    flag: &str,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(flag));
    cx.simulate_resize(size(px(1400.), px(900.)));
    summary_beside(&workspace, cx);
    (workspace, cx)
}

fn why(cx: &mut VisualTestContext) -> Option<String> {
    crate::sidebar::tests::label("inspector-why-text", cx)
}

/// The Summary says what comes there without a session, and while its session has nothing to tell
/// yet; then what there is takes its place. A plan shows with the session at rest too, and only
/// that of the session in focus.
#[gpui_kit::test]
fn the_summary_shows_the_plan_of_the_session_in_focus(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "");
    let none = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        sc_label("inspector-none", cx).as_deref() == Some(super::NO_SESSION)
    };
    assert!(none(cx), "no session");
    let session = start_now(&workspace, cx);
    assert!(none(cx), "nothing yet");
    session.update(cx, |s, cx| {
        s.model.plan = plan(3, 5);
        cx.notify();
    });
    assert!(!none(cx));
    assert_eq!(sc_label("Plan-count", cx).as_deref(), Some("3 of 5"));
    let steps: Vec<_> = (0..5usize)
        .map(|ix| crate::sidebar::tests::label(("inspector-step", ix), cx).unwrap())
        .collect();
    assert_eq!(
        steps,
        [
            "Step 1, completed",
            "Step 2, completed",
            "Step 3, completed",
            "Step 4, in progress",
            "Step 5, not started",
        ]
    );
    for ix in 0..4usize {
        let [row, next] = [ix, ix + 1].map(|ix| place(("inspector-step", ix), cx));
        assert_eq!(row.size.height, px(28.));
        assert_eq!(next.top(), row.bottom());
    }

    start_now(&workspace, cx);
    assert!(none(cx), "the other session has no plan");
}

/// Review and a file have nothing to sum up: beside them the Summary keeps the session they are
/// next to.
#[gpui_kit::test]
fn inspector_keeps_the_session_beside_review_and_a_file(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (workspace, session, _sc, cx) = in_repo(&repo, cx);
    cx.simulate_resize(size(px(1900.), px(900.)));
    let kept = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let on = workspace.read_with(cx, |w, cx| w.inspector_session(cx));
        assert!(on == Some(session.clone()));
        assert!(found(("inspector-change", 0usize), cx));
    };
    let review = workspace.read_with(cx, |w, _| {
        (w.panes.iter())
            .position(|p| matches!(p, Pane::Review(_)))
            .expect("Review is open")
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(review, window, cx)));
    kept(cx);
    let file = repo.join("src/lib.rs");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(file, None, window, cx)));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |w, _| {
        matches!(w.panes[w.focused_pane], Pane::Editor(_))
    }));
    kept(cx);

    // With two sessions, it is the one the user was in, not the leftmost.
    let editor = workspace.read_with(cx, |w, _| w.focused_pane);
    let second = start_now(&workspace, cx);
    let other = workspace.update(cx, |w, _| {
        w.panes.insert(0, Pane::Session(second.clone()));
        w.focused_pane += 1;
        editor + 1
    });
    let at = |s: &Entity<crate::chat::ChatSession>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            (w.panes.iter())
                .rposition(|p| p.session() == Some(s))
                .expect("in a pane")
        })
    };
    for used in [&session, &second] {
        let pane = at(used, cx);
        for ix in [pane, other] {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(ix, window, cx)));
        }
        let on = workspace.read_with(cx, |w, cx| w.inspector_session(cx));
        assert!(on.as_ref() == Some(used));
    }
}

/// The words of the rows start on one line, 26 px past the headings: in the Summary the agents'
/// names, what they do and the files; in Review the branch, the pull request's title and branches,
/// its checks and its notes, and the files. The pull request's icon is centred on its title.
#[gpui_kit::test]
fn inspector_rows_share_one_left_edge(cx: &mut TestAppContext) {
    use wai_settings::{Check, CheckStatus, PrReview};
    let (_tmp, workspace, cx) = with_pr(cx, |pr| {
        let check = |name: &str, status| Check {
            name: name.into(),
            status,
            ..Default::default()
        };
        pr.checks = vec![
            check("clippy", CheckStatus::Failed),
            check("test", CheckStatus::Passed),
        ];
        pr.review = PrReview::ChangesRequested { by: "ana".into() };
    });
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    session.update(cx, |s, cx| {
        s.model.plan = plan(1, 2);
        s.handle_event(&running("a", false), cx);
        cx.notify();
    });
    cx.run_until_parked();
    let name = |id: &str| ElementId::from(SharedString::from(id.to_string()));
    let summary = [
        ("an agent", place(("inspector-agent-name", 0usize), cx)),
        ("its words", place(("inspector-agent-words", 0usize), cx)),
        ("a file", place(("inspector-change-name", 0usize), cx)),
    ];
    let review = [
        ("the branch", place("sc-branch-name", cx)),
        ("a file", place(name("sc-row-Changes-src/lib.rs-name"), cx)),
        ("the title", place("pr-title", cx)),
        ("the branches", place("pr-branches", cx)),
        ("a failed check", pr_words("pr-failed-clippy", cx)),
        ("the checks", pr_words("pr-checks", cx)),
        ("the review", pr_words("pr-review", cx)),
    ];
    let headings = [place("Plan", cx), place("Pull request", cx)];
    for (heading, rows) in headings.into_iter().zip([&summary[..], &review]) {
        for (what, at) in rows {
            let off = at.left() - heading.left() - px(26.);
            assert!(off.abs() < px(0.1), "{what} is {off:?} off the line");
        }
    }
    let (icon, title) = (place("pr-icon", cx), place("pr-title", cx));
    let off = icon.center().y - title.center().y;
    assert!(off.abs() < px(0.6), "the icon is {off:?} off the title");
}

/// What the Summary's width cuts is whole in a tooltip: a step, what an agent does, a file's
/// path; its count of files says the lines.
#[gpui_kit::test]
fn inspector_says_cut_words_in_a_tooltip(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, _sc, cx) = in_repo(&repo, cx);
    session.update(cx, |s, cx| {
        s.model.plan = plan(0, 1);
        s.handle_event(&running("a", false), cx);
        cx.notify();
    });
    cx.run_until_parked();
    let name = |id: &str| ElementId::from(SharedString::from(id.to_string()));
    for id in [
        ("inspector-step", 0usize).into(),
        ("inspector-agent-words", 0usize).into(),
        ("inspector-change", 0usize).into(),
        "inspector-changes-count".into(),
        name("sc-row-Changes-src/lib.rs-path"),
        name("sc-branch-name"),
    ] {
        assert!(tip_on(id.clone(), "Plan", cx), "{id:?}");
    }
}

/// A step in progress turns; a plan at rest asks for no frames.
#[gpui_kit::test]
fn plan_rows_turn_only_in_progress(cx: &mut TestAppContext) {
    use gpui_kit::{Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div};
    struct Plan(Vec<PlanEntry>);
    impl Render for Plan {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = self.0.iter().map(|e| super::plan_row(e, cx));
            div().size_full().children(rows)
        }
    }
    let entry = |content: &str, status: &str| PlanEntry {
        content: content.into(),
        status: status.into(),
    };
    cx.update(|cx| crate::app::init(&Settings::default(), cx));
    let steps = vec![entry("Read", "completed"), entry("Test", "pending")];
    let (plan, cx) = cx.add_window_view(|_, _| Plan(steps));
    let frames = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.simulate_next_frame(cx)
        })
    };
    assert_eq!(frames(cx), 0, "at rest");
    for said in ["Read, completed", "Test, not started"] {
        cx.update(|window, _| window.find_by_label(said));
    }
    // Two equal steps turn beside each other.
    plan.update(cx, |p, cx| {
        p.0.extend(["Write", "Check", "Check"].map(|step| entry(step, "in_progress")));
        cx.notify();
    });
    assert!(frames(cx) > 0, "the spinner turns");
    cx.update(|window, _| window.find_by_label("Write, in progress"));
}

fn ask_a_question(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open_inspector(cx, "--ask-question");
    let session = start_now(&workspace, cx);
    cx.simulate_input("ask");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the question", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    (workspace, cx)
}

#[gpui_kit::test]
fn inbox_why_it_needs_you_for_a_question(cx: &mut TestAppContext) {
    let (workspace, cx) = ask_a_question(cx);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    session.update(cx, |s, cx| {
        s.agent = "claude".into();
        cx.notify();
    });
    cx.run_until_parked();
    let asked = session.read_with(cx, |s, _| {
        let Some(crate::chat::ChatItem::Question { request, .. }) = s.model.waiting.first() else {
            panic!("no question");
        };
        request.message.replace('\n', " ")
    });
    let said = why(cx).expect("the section is shown");
    assert!(said.starts_with(&format!("Asks: {asked}")), "{said}");
    assert!(said.ends_with(" Claude waits for your answer."), "{said}");
}

#[gpui_kit::test]
fn inbox_why_it_needs_you_shows_the_error(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "");
    let session = start_now(&workspace, cx);
    session.update(cx, |s, cx| {
        s.model.state = TurnState::Error("the agent exited with status 1".into());
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(why(cx).as_deref(), Some("the agent exited with status 1"));
}

#[gpui_kit::test]
fn inbox_no_why_section_without_a_wait(cx: &mut TestAppContext) {
    let (workspace, cx) = ask_a_question(cx);
    assert!(why(cx).is_some());
    // Answering ends the wait; the section goes.
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    session.update(cx, |s, cx| {
        s.model.state = TurnState::Idle;
        s.model.waiting.clear();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(why(cx), None);
}

#[gpui_kit::test]
fn inbox_inspector_shows_the_snooze(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "");
    let session = start_now(&workspace, cx);
    let at = crate::lifecycle::unix_now();
    session.update(cx, |s, cx| {
        let l = crate::lifecycle::Lifecycle::Snoozed {
            until: at + 7200,
            at,
        };
        s.set_lifecycle(l, cx);
    });
    cx.run_until_parked();
    let label = |id: &'static str, cx: &mut VisualTestContext| crate::sidebar::tests::label(id, cx);
    let on = crate::lifecycle::snoozed_on(at, chrono::Local::now());
    assert!(on.starts_with("Today, "), "{on}");
    assert_eq!(label("inspector-snoozed-on", cx), Some(on));
    assert_eq!(
        label("inspector-snoozed-early", cx).as_deref(),
        Some("Approvals, questions, errors")
    );
    // A session that is not snoozed has no such section.
    session.update(cx, |s, cx| {
        s.set_lifecycle(crate::lifecycle::Lifecycle::Active, cx)
    });
    cx.run_until_parked();
    assert_eq!(label("inspector-snoozed-on", cx), None);
}

#[gpui_kit::test]
fn inbox_inspector_lists_only_this_sessions_agents(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "--subagent --ask-permission");
    let first = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the subagent's request", |cx| {
        first.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    first.update(cx, |s, cx| {
        s.agent = "claude".into();
        cx.notify();
    });
    // A second session, idle and in front: its Summary does not list the first one's.
    let _second = start_now(&workspace, cx);
    let agent = |k: usize, cx: &mut VisualTestContext| {
        crate::sidebar::tests::label(("inspector-agent", k), cx)
    };
    assert_eq!(agent(0, cx), None, "only this session's agents");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(first.clone(), false, window, cx)));
    cx.run_until_parked();
    let sub = agent(0, cx).expect("its subagent");
    assert!(sub.starts_with("Explore the code, Wants to edit "), "{sub}");
    assert_eq!(agent(1, cx), None);
    assert_eq!(sc_label("Agents-count", cx).as_deref(), Some("1"));
    assert!(!found(("agent-card", 0usize), cx));
}

/// The event that a subagent called `id` runs, which `can_stop` or not.
fn running(id: &str, can_stop: bool) -> wai_agent::SessionEvent {
    wai_agent::SessionEvent::Subagent(wai_agent::SubagentPatch {
        id: id.into(),
        title: Some(format!("Task {id}")),
        state: Some(SubagentState::Running),
        can_stop: Some(can_stop),
        ..Default::default()
    })
}

/// A click on a subagent's row opens its drawer in the chat, by mouse and by keyboard, and the row
/// says which one is open. Its menu is the list's, by a right click and by Shift+F10, which gives
/// the focus back.
#[gpui_kit::test]
fn a_subagents_row_opens_its_drawer_and_its_menu(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "");
    let session = start_now(&workspace, cx);
    session.update(cx, |s, cx| {
        for id in ["a", "b"] {
            s.handle_event(&running(id, false), cx);
        }
    });
    cx.run_until_parked();
    let drawer = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.drawer.clone());
    let open = |k: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("inspector-agent", k)).selected() == Some(true)
        })
    };
    click(("inspector-agent", 1usize), cx);
    assert_eq!(drawer(cx).as_deref(), Some("b"));
    assert!(open(1, cx) && !open(0, cx));

    let names = |cx: &mut VisualTestContext| {
        let rows = crate::workspace::tests::menu_rows(cx).into_iter();
        rows.map(|(name, _)| name).collect::<Vec<_>>()
    };
    crate::workspace::tests::menu_item(("inspector-agent", 0usize), "Open", cx);
    assert_eq!(drawer(cx).as_deref(), Some("a"));

    // Tab reaches the row; Shift+F10 opens the same menu, and Esc gives the focus back.
    let focused = |k: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("inspector-agent", k)).focused() == Some(true)
        })
    };
    let reached = (0..60).any(|_| {
        cx.update(|window, cx| window.press("tab", cx));
        cx.run_until_parked();
        focused(1, cx)
    });
    assert!(reached, "Tab reaches the row");
    assert!(names(cx).is_empty());
    cx.update(|window, cx| window.press("shift-f10", cx));
    cx.run_until_parked();
    assert_eq!(names(cx), ["Open", "Session"]);
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();
    assert!(names(cx).is_empty() && focused(1, cx));
    cx.update(|window, cx| window.press("enter", cx));
    cx.run_until_parked();
    assert_eq!(drawer(cx).as_deref(), Some("b"));
}

/// Stop on a subagent's row stops that one and opens no drawer. The times stay in one column,
/// whether their row has a Stop or not.
#[gpui_kit::test]
fn a_subagent_stops_from_the_summary(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "--subagent --background --ask-permission");
    let session = start_now(&workspace, cx);
    cx.simulate_input("edit");
    cx.simulate_keystrokes("enter");
    let sub = session.read_with(cx, |s, _| format!("{}-sub", s.id));
    wait_until(cx, "a stoppable subagent", |cx| {
        session.read_with(cx, |s, _| s.model.done && s.model.stoppable(&sub))
    });
    session.update(cx, |s, cx| s.handle_event(&running("b", false), cx));
    cx.run_until_parked();
    assert!(!found(("inspector-agent-stop", 1usize), cx));
    let [a, b] = [0usize, 1].map(|k| place(("inspector-agent-time", k), cx).right());
    assert!((a - b).abs() <= px(0.5), "{a:?} {b:?}");
    click(("inspector-agent-stop", 0usize), cx);
    wait_until(cx, "the subagent stopped", |cx| {
        session.read_with(cx, |s, _| {
            (s.model.subagents.iter()).any(|x| x.id == sub && x.state == SubagentState::Stopped)
        })
    });
    assert!(session.read_with(cx, |s, _| s.drawer.is_none()));
    assert!(!found(("inspector-agent-stop", 0usize), cx));
}

/// The first four files, then the way to all of them; with four or fewer, only the files. A click
/// on one opens Review at it.
#[gpui_kit::test]
fn the_summary_names_four_files_and_opens_review(cx: &mut TestAppContext) {
    use crate::source_control::tests::{in_repo, settle};
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (workspace, _s, sc, cx) = in_repo(&repo, cx);
    crate::workspace::tests::toggle_review_pane(&workspace, cx);
    let row = |ix: usize, cx: &mut VisualTestContext| {
        crate::sidebar::tests::label(("inspector-change", ix), cx)
    };
    assert_eq!(
        sc_label("inspector-changes-count", cx).as_deref(),
        Some("3 files")
    );
    assert!(row(2, cx).is_some() && !found("inspector-changes-all", cx));
    assert!((0..3).any(|ix| row(ix, cx).as_deref() == Some("src/lib.rs, 1 added, 1 removed")));

    for n in 0..4 {
        std::fs::write(repo.join(format!("more{n}.txt")), "x\n").unwrap();
    }
    sc.update(cx, |sc, cx| sc.refresh(cx));
    settle(600, &sc, cx);
    assert_eq!(
        sc_label("inspector-changes-count", cx).as_deref(),
        Some("7 files")
    );
    assert!(row(3, cx).is_some() && row(4, cx).is_none(), "four at most");
    assert_eq!(place(("inspector-change", 0usize), cx).size.height, px(30.));
    assert_eq!(
        sc_label("inspector-changes-all", cx).as_deref(),
        Some("See all 7 files")
    );
    let review = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.review().cloned());
    assert!(review(cx).is_none());
    click("inspector-changes-all", cx);
    assert!(review(cx).is_some(), "Review opens");
    click("inspector-changes-all", cx);
    assert!(review(cx).is_some(), "and stays open");
    crate::workspace::tests::toggle_review_pane(&workspace, cx);
    assert!(review(cx).is_none());
    click(("inspector-change", 0usize), cx);
    assert!(review(cx).is_some(), "a file opens it too");
}

/// The share of the context in the heading, on a bar 4 px high that is red over 80 %, and in
/// numbers beside what the session has cost.
#[gpui_kit::test]
fn the_summary_says_how_full_the_context_is(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "");
    let session = start_now(&workspace, cx);
    let used = |used: u64, cost_usd: Option<f64>, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| {
            s.model.usage = Some(crate::chat::UsageInfo {
                used,
                size: 200_000,
                cost_usd,
            });
            cx.notify();
        });
        cx.run_until_parked();
        let (bar, fill_at) = (
            place("inspector-context-bar", cx),
            place("inspector-context-used", cx),
        );
        assert_eq!(bar.size.height, px(4.));
        let share = fill_at.size.width / bar.size.width;
        let ink = fill(&painted(cx), fill_at.center());
        let roles = cx.update(|_, cx| [aurora::tinta_2(cx), aurora::erro(cx)]);
        let red = match ink {
            Some(ink) if ink == roles[1].into() => true,
            Some(ink) if ink == roles[0].into() => false,
            ink => panic!("{ink:?}"),
        };
        (
            sc_label("Context-count", cx).unwrap(),
            (share * 100.).round(),
            red,
            sc_label("inspector-tokens", cx).unwrap(),
            sc_label("inspector-cost", cx),
        )
    };
    assert_eq!(
        used(146_000, Some(0.42), cx),
        (
            "73%".into(),
            73.,
            false,
            "146k / 200k tokens".into(),
            Some("$0.42 so far".into())
        )
    );
    assert_eq!(
        used(166_000, None, cx),
        ("83%".into(), 83., true, "166k / 200k tokens".into(), None)
    );
    assert!(!used(160_000, None, cx).2, "80 % is not over it");
}

/// A subagent silent for a minute reads "Idle" under the idle mark, as in the sidebar and the
/// transcript, and "Running" before that; with a tool, a running one's words are the tool.
#[gpui_kit::test]
fn inspector_says_a_silent_subagent_is_idle(cx: &mut TestAppContext) {
    use wai_agent::{SessionEvent, SubagentPatch};
    let (workspace, cx) = open_inspector(cx, "");
    let session = start_now(&workspace, cx);
    let patch = SessionEvent::Subagent(SubagentPatch {
        id: "a".into(),
        title: Some("Explore".into()),
        state: Some(SubagentState::Running),
        ..Default::default()
    });
    session.update(cx, |s, cx| s.handle_event(&patch, cx));
    cx.run_until_parked();
    // Its label, and whether the idle mark's dot is at its glyph's centre.
    let row = |cx: &mut VisualTestContext| {
        let said = crate::sidebar::tests::label(("inspector-agent", 0usize), cx);
        let line = place(("inspector-agent", 0usize), cx).center().y;
        let words = place(("inspector-agent-name", 0usize), cx).left();
        let dot = fill(&painted(cx), point(words - px(8. + 9.), line));
        let idle = cx.update(|_, cx| aurora::nevoa(cx));
        (said.unwrap_or_default(), dot == Some(idle.into()))
    };
    assert_eq!(row(cx), ("Explore, Running".into(), false));
    cx.executor().advance_clock(Duration::from_secs(59));
    cx.run_until_parked();
    assert_eq!(row(cx), ("Explore, Running".into(), false));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(row(cx), ("Explore, Idle".into(), true));
    // An event wakes it.
    session.update(cx, |s, cx| s.handle_event(&patch, cx));
    cx.run_until_parked();
    assert_eq!(row(cx), ("Explore, Running".into(), false));
}

#[gpui_kit::test]
fn inbox_snoozed_inspector_shows_only_snoozed(cx: &mut TestAppContext) {
    let (workspace, cx) = open_inspector(cx, "");
    let session = start_now(&workspace, cx);
    session.update(cx, |s, cx| {
        s.model.plan = plan(1, 3);
        s.handle_event(&running("a", false), cx);
        cx.notify();
    });
    cx.run_until_parked();
    let sections = ["inspector-step", "inspector-agent"];
    assert!(sections.iter().all(|id| found((*id, 0usize), cx)));
    let at = crate::lifecycle::unix_now();
    session.update(cx, |s, cx| {
        let l = crate::lifecycle::Lifecycle::Snoozed {
            until: at + 7200,
            at,
        };
        s.set_lifecycle(l, cx);
    });
    cx.run_until_parked();
    assert!(found("inspector-snoozed-on", cx));
    for gone in sections {
        assert!(!found((gone, 0usize), cx), "{gone}");
    }
}

/// A repository with `src/new.rs` staged, `src/lib.rs` modified and `notes.md` untracked.
fn dirty_repo(dir: &std::path::Path) -> std::path::PathBuf {
    use crate::git::tests::{git, repo_with};
    let repo = repo_with(dir, &[]);
    std::fs::create_dir(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/lib.rs"), "one\ntwo\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "lib"]);
    std::fs::write(repo.join("src/new.rs"), "a\nb\nc\n").unwrap();
    git(&repo, &["add", "src/new.rs"]);
    std::fs::write(repo.join("src/lib.rs"), "one\nthree\n").unwrap();
    std::fs::write(repo.join("notes.md"), "x\n").unwrap();
    repo
}

fn sc_label(id: &str, cx: &mut VisualTestContext) -> Option<String> {
    crate::sidebar::tests::label(gpui_kit::SharedString::from(id.to_string()), cx)
}

#[gpui_kit::test]
fn cpr_changes_sit_under_why(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo_with;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, _sc, cx) = in_repo_with("--ask-question", &repo, cx);
    cx.simulate_input("ask");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the question", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    wait_until(cx, "the why section", |cx| found("inspector-why-text", cx));
    let top = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().top()
        })
    };
    let (why, changes) = (
        top("inspector-why-text", cx),
        top("inspector-changes-rows", cx),
    );
    assert!(why < changes, "{why:?} {changes:?}");
}

/// In a short window the inspector scrolls: its last section is reached, not cut or painted
/// over the status bar.
#[gpui_kit::test]
fn inspector_scrolls_in_a_short_window(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, _sc, cx) = in_repo(&repo, cx);
    session.update(cx, |s, cx| {
        s.model.plan = plan(2, 6);
        cx.notify();
    });
    cx.simulate_resize(size(px(1400.), px(320.)));
    let bounds = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds()
        })
    };
    let view = bounds("inspector", cx);
    let status = cx.debug_bounds("bottombar").expect("the status bar");
    assert!(view.bottom() <= status.top(), "{view:?} over {status:?}");
    let last = "inspector-changes-rows";
    assert!(
        bounds(last, cx).bottom() > view.bottom(),
        "nothing to scroll"
    );
    cx.update(|window, cx| {
        let down = gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-2000.)));
        window.scroll("inspector", down, cx);
    });
    let shown = bounds(last, cx);
    assert!(
        shown.top() >= view.top() && shown.bottom() <= view.bottom(),
        "{shown:?} in {view:?}"
    );
}

/// A session in `repo` whose pull request is `pr`.
fn with_pr(
    cx: &mut TestAppContext,
    edit: impl FnOnce(&mut wai_settings::PullRequest),
) -> (tempfile::TempDir, Entity<Workspace>, &mut VisualTestContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (workspace, session, _sc, cx) = in_repo(&repo, cx);
    let mut pr = wai_settings::PullRequest {
        number: 42,
        url: "https://github.com/o/r/pull/42".into(),
        title: "Retry update downloads on 502".into(),
        head: "fix/updater-502".into(),
        base: "main".into(),
        watching: true,
        ..Default::default()
    };
    edit(&mut pr);
    workspace.update(cx, |w, cx| w.set_pr(&session, Some(pr), cx));
    cx.run_until_parked();
    (tmp, workspace, cx)
}

#[gpui_kit::test]
fn cpr_pull_request_section_under_source_control(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (workspace, session, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    assert!(!found("pr-title", cx), "no section without a pull request");
    let pr = wai_settings::PullRequest {
        number: 42,
        title: "T".into(),
        ..Default::default()
    };
    workspace.update(cx, |w, cx| w.set_pr(&session, Some(pr), cx));
    cx.run_until_parked();
    let top = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().top()
        })
    };
    let (sc, pr) = (top("sc-branch", cx), top("pr-title", cx));
    assert!(sc < pr, "{sc:?} {pr:?}");
}

#[gpui_kit::test]
fn cpr_pull_request_section_shows_number_title_and_branches(cx: &mut TestAppContext) {
    let (_tmp, _w, cx) = with_pr(cx, |_| {});
    assert_eq!(
        sc_label("pr-title", cx).as_deref(),
        Some("#42 Retry update downloads on 502")
    );
    assert_eq!(
        sc_label("pr-branches", cx).as_deref(),
        Some("fix/updater-502 into main")
    );
}

#[gpui_kit::test]
fn cpr_checks_running_shows_spinner_and_time(cx: &mut TestAppContext) {
    use wai_settings::{Check, CheckStatus};
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        - 40;
    let (_tmp, _w, cx) = with_pr(cx, |pr| {
        pr.checks = (0..7)
            .map(|n| Check {
                name: format!("c{n}"),
                status: CheckStatus::Running,
                started: Some(started),
                ..Default::default()
            })
            .collect();
    });
    assert_eq!(
        sc_label("pr-checks", cx).as_deref(),
        Some("7 checks running")
    );
    assert!(sc_found("pr-spinner", cx));
    let since = sc_label("pr-since", cx).unwrap();
    let (m, s) = since.split_once(':').unwrap_or_default();
    let secs = m.parse::<i64>().unwrap_or(-1) * 60 + s.parse::<i64>().unwrap_or(0);
    assert!((40..55).contains(&secs), "{since}"); // 0:40, plus a slow runner's lag
}

#[gpui_kit::test]
fn cpr_failed_checks_summarise_the_passed_ones(cx: &mut TestAppContext) {
    use wai_settings::{Check, CheckStatus};
    let (_tmp, _w, cx) = with_pr(cx, |pr| {
        let check = |name: &str, status| Check {
            name: name.into(),
            status,
            ..Default::default()
        };
        pr.checks = vec![check("clippy", CheckStatus::Failed)];
        pr.checks
            .extend((0..5).map(|n| check(&format!("c{n}"), CheckStatus::Passed)));
    });
    assert_eq!(
        sc_label("pr-checks", cx).as_deref(),
        Some("5 other checks passed")
    );
    assert_eq!(sc_label("pr-since", cx).as_deref(), Some("passed"));
}

/// Merged, closed or without checks, the state is a row like the others; only an open pull
/// request can be watched, and each one opens in the browser.
#[gpui_kit::test]
fn cpr_every_state_of_a_pull_request_has_its_row(cx: &mut TestAppContext) {
    use wai_settings::PrState;
    let (_tmp, workspace, cx) = with_pr(cx, |_| {});
    let edge = place("pr-title", cx).left();
    for (state, said) in [
        (PrState::Open, "No checks"),
        (PrState::Closed, "Closed"),
        (PrState::Merged, "Merged"),
    ] {
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, cx| {
            let pr =
                s.pr.clone()
                    .map(|pr| wai_settings::PullRequest { state, ..pr });
            s.set_pr(pr, cx);
        });
        cx.run_until_parked();
        assert_eq!(sc_label("pr-checks", cx).as_deref(), Some(said));
        let off = pr_words("pr-checks", cx).left() - edge;
        assert!(off.abs() < px(0.1), "{said} is {off:?} off the title");
        assert!(sc_found("pr-open", cx), "{said}");
        assert_eq!(
            sc_found("pr-stop-watching", cx),
            state == PrState::Open,
            "{said}"
        );
    }
}

/// The button is an icon at the right of the section's title, where the other sections' counts end.
#[gpui_kit::test]
fn cpr_open_in_browser_opens_the_url(cx: &mut TestAppContext) {
    let (_tmp, _w, cx) = with_pr(cx, |_| {});
    assert_eq!(sc_label("pr-open", cx).as_deref(), Some("Open in browser"));
    let (open, title) = (place("pr-open", cx), place("Pull request", cx));
    let off = open.center().y - title.center().y;
    assert!(off.abs() < px(0.6), "{off:?} off the title");
    let off = open.right() - place("sc-group-Changes-stage-all", cx).right();
    assert!(off.abs() < px(0.6), "{off:?} off the buttons of the files");
    click("pr-open", cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/o/r/pull/42")
    );
}

fn saved_pr(w: &Entity<Workspace>, cx: &mut VisualTestContext) -> wai_settings::PullRequest {
    w.read_with(cx, |w, cx| {
        let pane = w.panes.get(w.focused_pane).and_then(Pane::session);
        pane.and_then(|s| s.read(cx).pr.clone()).unwrap()
    })
}

#[gpui_kit::test]
fn cpr_watching_section_lists_checks_wakes_stops(cx: &mut TestAppContext) {
    let (_tmp, _w, cx) = with_pr(cx, |_| {});
    for (id, said) in [
        ("Checks", "Checks, Every 2 min"),
        ("Wakes", "Wakes, Failed checks, reviews"),
        ("Stops", "Stops, Merge, close or archive"),
    ] {
        assert_eq!(sc_label(id, cx).as_deref(), Some(said));
    }
    assert_eq!(
        sc_label("pr-stop-watching", cx).as_deref(),
        Some("Stop watching")
    );
    let air = place("pr-stop-watching", cx).size.width - label_width("Stop watching", cx);
    assert!(air > px(20.), "{air:?} beside the label");
    let top = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().top()
        })
    };
    let (changes, checks) = (top("inspector-changes-rows", cx), top("Checks", cx));
    assert!(changes < checks, "{changes:?} {checks:?}");
}

#[gpui_kit::test]
fn cpr_stop_watching_stops_at_once(cx: &mut TestAppContext) {
    let (_tmp, w, cx) = with_pr(cx, |_| {});
    click("pr-stop-watching", cx);
    assert!(!saved_pr(&w, cx).watching);
    assert!(!sc_found("pr-stop-watching", cx));
    assert_eq!(
        sc_label("pr-start-watching", cx).as_deref(),
        Some("Start watching")
    );
}

#[gpui_kit::test]
fn cpr_start_watching_restarts_with_a_baseline(cx: &mut TestAppContext) {
    let (_tmp, w, cx) = with_pr(cx, |pr| {
        pr.watching = false;
        pr.baselined = true;
        pr.failures = 3;
        pr.comment_wakes = 4;
        pr.seen_failed = vec!["abc/clippy".into()];
        pr.stopped = Some("boom".into());
    });
    click("pr-start-watching", cx);
    let pr = saved_pr(&w, cx);
    assert!(pr.watching && !pr.baselined && pr.stopped.is_none());
    assert_eq!((pr.failures, pr.comment_wakes), (0, 0));
    assert!(pr.seen_failed.is_empty());
    assert_eq!(
        sc_label("pr-stop-watching", cx).as_deref(),
        Some("Stop watching")
    );
}

#[gpui_kit::test]
fn cpr_stopped_watch_shows_why(cx: &mut TestAppContext) {
    let (_tmp, _w, cx) = with_pr(cx, |pr| {
        pr.watching = false;
        pr.stopped = Some("Stopped after 10 wakes from comments alone".into());
    });
    assert_eq!(
        sc_label("pr-stopped", cx).as_deref(),
        Some("Stopped after 10 wakes from comments alone")
    );
    assert!(sc_found("pr-start-watching", cx));
    assert!(!sc_found("Checks", cx), "the list shows while watching");
}

#[gpui_kit::test]
fn cpr_outside_git_shows_proposed_changes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("note.txt");
    let flag = format!("--steps 1 --edit {}", wai_agent::quote(&file));
    let (workspace, cx) = open_inspector(cx, &flag);
    let session = start_now(&workspace, cx);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the permission card", |cx| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    });
    click("perm-allow_once", cx);
    wait_until(cx, "the proposed changes", |cx| {
        found("inspector-changes-rows", cx)
    });
    assert!(!found("sc-branch", cx));
    let lines = session.read_with(cx, line_counts).expect("its lines");
    assert!(lines.0 > 0, "{lines:?}");
    // The folder is a second line; a file of the session's own folder has none.
    let folder = ("inspector-change-folder", 0usize);
    assert!(found(folder, cx));
    session.update(cx, |s, cx| {
        s.cwd = tmp.path().to_path_buf();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(found(("inspector-change-name", 0usize), cx) && !found(folder, cx));
}

/// The session's Source Control as at its start, on `root`: nothing read yet.
fn unread(
    session: &Entity<crate::chat::ChatSession>,
    root: &std::path::Path,
    cx: &mut VisualTestContext,
) -> Entity<SourceControl> {
    use gpui_kit::AppContext as _;
    let root = root.to_path_buf();
    session.update(cx, |s, cx| {
        let sc = cx.new(|_| SourceControl::new(root));
        cx.observe(&sc, |_, _, cx| cx.notify()).detach();
        s.source_control = Some(sc.clone());
        cx.notify();
        sc
    })
}

/// Lets the reads in flight end while the clock stands still.
fn read_out(sc: &Entity<SourceControl>, cx: &mut VisualTestContext) {
    for _ in 0..500 {
        cx.run_until_parked();
        if !sc.read_with(cx, |sc, _| sc.busy()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the read waits for the clock");
}

/// The commit area is not over nothing: it comes with the first read, which starts at once.
#[gpui_kit::test]
fn cpr_source_control_comes_with_its_first_read(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let area = "inspector-source-control";
    assert!(found(area, cx));
    let sc = unread(&session, &repo, cx);
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!found(area, cx), "nothing is read yet");
    assert!(found("review-title", cx), "Review is there");
    read_out(&sc, cx);
    assert!(found(area, cx) && found("sc-branch", cx));
}

/// A first read that fails says why, in place of the section; a good one brings it. A later
/// failure keeps what was read and says why under the message.
#[gpui_kit::test]
fn cpr_a_failed_read_says_why(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, _sc, cx) = in_repo(&repo, cx);
    let folder = tmp.path().join("folder");
    std::fs::create_dir(&folder).unwrap();
    let sc = unread(&session, &folder, cx);
    let read = |cx: &mut VisualTestContext| {
        sc.update(cx, |sc, cx| sc.refresh(cx));
        wait_until(cx, "the read", |cx| !sc.read_with(cx, |sc, _| sc.busy()));
        cx.run_until_parked();
    };
    let why = "Could not read the changes: fatal: not a git repository";
    read(cx);
    let said = sc_label("sc-error", cx).expect("the reason");
    assert!(said.starts_with(why), "{said}");
    assert!(found("inspector-source-control", cx) && !found("sc-primary", cx));

    crate::git::tests::git(&folder, &["init", "-q", "-b", "main"]);
    read(cx);
    assert!(!found("sc-error", cx) && found("sc-branch", cx));

    std::fs::rename(folder.join(".git"), tmp.path().join("away")).unwrap();
    read(cx);
    assert!(found("sc-branch", cx), "what was read stays");
    let said = sc_label("sc-hint", cx).expect("the reason");
    assert!(said.starts_with(why), "{said}");
}

#[gpui_kit::test]
fn cpr_branch_line_has_the_ahead_behind_tooltip(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    assert_eq!(sc_label("sc-branch", cx).as_deref(), Some("main"));
    let tip = cx.update(|window, cx| {
        window.render_frame(cx);
        let sync = window.find("sc-sync");
        sync.description().map(|d| d.to_string())
    });
    assert_eq!(tip.as_deref(), Some("Commits ahead and behind origin"));
    assert_eq!(
        sc_label("sc-sync", cx).as_deref(),
        Some("2 ahead, 0 behind")
    );
}

#[gpui_kit::test]
fn cpr_rows_show_icon_name_folder_counts_letter(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let row = |group: &str, path: &str, part: &str, cx: &mut VisualTestContext| {
        sc_label(&format!("sc-row-{group}-{path}-{part}"), cx)
    };
    for (group, path, name, folder, counts, letter) in [
        ("Staged", "src/new.rs", "new.rs", Some("src"), "+3 −0", "A"),
        ("Changes", "src/lib.rs", "lib.rs", Some("src"), "+1 −1", "M"),
        ("Changes", "notes.md", "notes.md", None, "+1 −0", "U"),
    ] {
        assert!(row(group, path, "icon", cx).is_some(), "{path} icon");
        assert_eq!(row(group, path, "name", cx).as_deref(), Some(name));
        assert_eq!(row(group, path, "folder", cx).as_deref(), folder);
        assert_eq!(row(group, path, "counts", cx).as_deref(), Some(counts));
        assert_eq!(row(group, path, "letter", cx).as_deref(), Some(letter));
    }
}

#[gpui_kit::test]
fn cpr_row_name_wins_over_a_long_folder(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let deep = "crates/wai/src/updater/".repeat(12);
    std::fs::create_dir_all(repo.join(&deep)).unwrap();
    std::fs::write(repo.join(&deep).join("tests.rs"), "x").unwrap();
    std::fs::write(repo.join("tests.rs"), "x").unwrap();
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let width = |path: &str, cx: &mut VisualTestContext| {
        let id = gpui_kit::SharedString::from(format!("sc-row-Changes-{path}-name"));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().size.width
        })
    };
    let alone = width("tests.rs", cx);
    let deep_path = format!("{deep}tests.rs");
    assert_eq!(
        width(&deep_path, cx),
        alone,
        "the folder gives way, not the name"
    );
}

#[gpui_kit::test]
fn cpr_group_headings_show_name_and_count(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    for (group, count) in [("Staged", "1"), ("Changes", "2")] {
        let name = sc_label(&format!("sc-group-{group}-name"), cx);
        assert_eq!(name.as_deref(), Some(group));
        let n = sc_label(&format!("sc-group-{group}-count"), cx);
        assert_eq!(n.as_deref(), Some(count));
    }
}

/// A group with no files says so while the other has some; a clean tree lists neither.
#[gpui_kit::test]
fn cpr_empty_groups_read_their_words(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    std::fs::write(repo.join("new.txt"), "x").unwrap();
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let staged = sc_label("sc-group-Staged-empty", cx);
    assert_eq!(staged.as_deref(), Some("Nothing staged"));
    assert!(!sc_found("sc-group-Changes-empty", cx));
    sc_press("sc-group-Changes-stage-all", cx);
    wait_until(cx, "the file in Staged", |cx| {
        sc_label("sc-group-Changes-empty", cx).as_deref() == Some("No changes")
    });
    assert!(!sc_found("sc-group-Staged-empty", cx));
}

#[gpui_kit::test]
fn cpr_a_clean_tree_lists_no_group(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    assert!(sc_found("sc-hint", cx), "the line over the button is there");
    for id in ["Staged", "Changes"] {
        assert!(!sc_found(&format!("sc-group-{id}-name"), cx), "{id}");
    }
}

#[gpui_kit::test]
fn cpr_more_than_300_files_reads_n_more(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    for n in 0..305 {
        std::fs::write(repo.join(format!("f{n:03}.txt")), "x").unwrap();
    }
    let (workspace, _s, _sc, cx) = in_repo(&repo, cx);
    assert_eq!(
        sc_label("sc-group-Changes-count", cx).as_deref(),
        Some("305")
    );
    workspace.read_with(cx, |w, cx| w.review().unwrap().read(cx).scroll_to_last());
    let more = sc_label("sc-group-Changes-more", cx);
    assert_eq!(more.as_deref(), Some("5 more files not shown"));
    assert!(sc_label("sc-row-Changes-f299.txt-name", cx).is_some());
    assert!(sc_label("sc-row-Changes-f300.txt-name", cx).is_none());
}

/// The row of `path` in `group`, and whether it is drawn.
fn sc_row(group: &str, path: &str) -> String {
    format!("sc-row-{group}-{path}")
}

fn sc_found(id: &str, cx: &mut VisualTestContext) -> bool {
    found(gpui_kit::SharedString::from(id.to_string()), cx)
}

/// A button of the section: drawn, and not transparent.
fn sc_visible(id: &str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .try_find(gpui_kit::SharedString::from(id.to_string()))
            .is_some_and(|b| b.visible())
    })
}

fn sc_hover(id: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.hover(gpui_kit::SharedString::from(id.to_string()), cx));
}

fn sc_unhover(cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(
        gpui_kit::point(px(0.), px(0.)),
        None,
        gpui_kit::Modifiers::none(),
    );
}

/// Presses a button of the section with the pointer on it.
fn sc_press(id: &str, cx: &mut VisualTestContext) {
    let id = gpui_kit::SharedString::from(id.to_string());
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id.clone()).bounds().center()
    });
    cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
    click(id, cx);
}

/// Tab until `id` has the focus; whether it did.
fn sc_tab_to(id: &str, cx: &mut VisualTestContext) -> bool {
    let id = gpui_kit::SharedString::from(id.to_string());
    for _ in 0..300 {
        let focused = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id.clone()).and_then(|b| b.focused())
        });
        if focused == Some(true) {
            return true;
        }
        cx.simulate_keystrokes("tab");
    }
    false
}

fn sc_status(repo: &std::path::Path) -> String {
    crate::git::tests::git(repo, &["status", "--porcelain"])
}

#[gpui_kit::test]
fn cpr_changes_row_shows_discard_and_stage_on_hover_and_focus(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let row = sc_row("Changes", "src/lib.rs");
    let (discard, stage) = (format!("{row}-discard"), format!("{row}-stage"));
    assert!(
        !sc_visible(&discard, cx) && !sc_visible(&stage, cx),
        "hidden"
    );
    sc_hover(&row, cx);
    assert!(
        sc_visible(&discard, cx) && sc_visible(&stage, cx),
        "hovered"
    );
    assert_eq!(
        sc_label(&discard, cx).as_deref(),
        Some("Discard changes\u{2026}")
    );
    assert_eq!(sc_label(&stage, cx).as_deref(), Some("Stage"));
    sc_unhover(cx);
    assert!(!sc_visible(&stage, cx));
    assert!(sc_tab_to(&stage, cx), "Tab reaches Stage");
    assert!(sc_visible(&stage, cx), "shown while focused");
    // Over the counts, which show under a pointer elsewhere: on an opaque fill.
    let on = cx.update(|_, cx| aurora::noite(cx).blend(aurora::vidro_forte(cx)));
    assert_eq!(on.a, 1.);
    let stage = SharedString::from(stage);
    assert_eq!(button_fill(stage, cx), Some(on.into()));
}

/// A row's buttons take the place of its counts and its letter: nothing is under them.
#[gpui_kit::test]
fn cpr_row_buttons_replace_the_counts(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let row = sc_row("Changes", "src/lib.rs");
    let figures = [format!("{row}-counts"), format!("{row}-letter")];
    let stage = format!("{row}-stage");
    let drawn = |cx: &mut VisualTestContext| {
        let counts = figures
            .iter()
            .map(|id| sc_visible(id, cx))
            .collect::<Vec<_>>();
        (counts, sc_visible(&stage, cx))
    };
    assert_eq!(drawn(cx), (vec![true, true], false));
    sc_hover(&row, cx);
    assert_eq!(drawn(cx), (vec![false, false], true));
    sc_unhover(cx);
    assert_eq!(drawn(cx), (vec![true, true], false));
}

#[gpui_kit::test]
fn cpr_staged_row_shows_unstage_on_hover_and_focus(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let row = sc_row("Staged", "src/new.rs");
    let unstage = format!("{row}-unstage");
    assert!(!sc_visible(&unstage, cx), "hidden");
    sc_hover(&row, cx);
    assert!(sc_visible(&unstage, cx), "hovered");
    assert_eq!(sc_label(&unstage, cx).as_deref(), Some("Unstage"));
    assert!(!sc_found(&format!("{row}-stage"), cx));
    sc_unhover(cx);
    assert!(sc_tab_to(&unstage, cx), "Tab reaches Unstage");
    assert!(sc_visible(&unstage, cx), "shown while focused");
}

#[gpui_kit::test]
fn cpr_stage_click_moves_the_row(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press(&format!("{}-stage", sc_row("Changes", "src/lib.rs")), cx);
    wait_until(cx, "the row in Staged", |cx| {
        sc_found(&sc_row("Staged", "src/lib.rs"), cx)
    });
    assert!(!sc_found(&sc_row("Changes", "src/lib.rs"), cx));
    assert!(sc_status(&repo).contains("M  src/lib.rs"));
}

#[gpui_kit::test]
fn cpr_unstage_click_moves_the_row(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press(&format!("{}-unstage", sc_row("Staged", "src/new.rs")), cx);
    wait_until(cx, "the row in Changes", |cx| {
        sc_found(&sc_row("Changes", "src/new.rs"), cx)
    });
    assert!(!sc_found(&sc_row("Staged", "src/new.rs"), cx));
    assert_eq!(
        std::fs::read_to_string(repo.join("src/new.rs")).unwrap(),
        "a\nb\nc\n",
        "the changes stay in the file"
    );
}

#[gpui_kit::test]
fn cpr_stage_all_stages_untracked_too(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press("sc-group-Changes-stage-all", cx);
    wait_until(cx, "Changes empty", |cx| {
        sc_found("sc-group-Changes-empty", cx)
    });
    let status = sc_status(&repo);
    assert!(!status.contains("??") && !status.contains(" M"), "{status}");
    assert!(sc_found(&sc_row("Staged", "notes.md"), cx));
    assert!(sc_found(&sc_row("Staged", "src/lib.rs"), cx));
}

#[gpui_kit::test]
fn cpr_unstage_all_keeps_the_changes(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press("sc-group-Staged-unstage-all", cx);
    wait_until(cx, "Staged empty", |cx| {
        sc_found("sc-group-Staged-empty", cx)
    });
    assert!(!sc_status(&repo).contains("A  "));
    assert!(repo.join("src/new.rs").exists());
    assert!(sc_found(&sc_row("Changes", "src/new.rs"), cx));
}

/// A file of the Summary opens Review on the uncommitted files, with that one open on top.
#[gpui_kit::test]
fn cpr_clicking_a_row_opens_review_at_the_file(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    // Enough lines under it for the page to scroll it to the top.
    let lines = |word: &str| format!("{word}\n").repeat(200);
    std::fs::write(repo.join("src/lib.rs"), lines("three")).unwrap();
    std::fs::write(repo.join("src/new.rs"), lines("new")).unwrap();
    let (workspace, _s, _sc, cx) = in_repo(&repo, cx);
    crate::workspace::tests::toggle_review_pane(&workspace, cx);
    let file = (0usize..3).find(|&ix| {
        let said = crate::sidebar::tests::label(("inspector-change", ix), cx);
        said.is_some_and(|said| said.starts_with("src/lib.rs"))
    });
    click(("inspector-change", file.expect("the file's row")), cx);
    let row = SharedString::from(sc_row("Changes", "src/lib.rs"));
    wait_until(cx, "the file's row", |cx| found(row.clone(), cx));
    let review = workspace.read_with(cx, |w, _| w.review().cloned().expect("Review is open"));
    wait_until(cx, "its lines", |cx| !review.read_with(cx, |r, _| r.busy()));
    let (row, title) = (place(row, cx), place("review-title", cx));
    let off = row.top() - title.bottom();
    assert!(off < px(20.), "{off:?} under Review's name");
    let rows = review.read_with(cx, |r, _| r.rows());
    assert!(rows > 200, "{rows}: its lines show");
}

#[gpui_kit::test]
fn cpr_conflicts_group_sits_above_staged_and_staging_resolves(cx: &mut TestAppContext) {
    use crate::git::tests::{git, repo_with};
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with(&tmp.path().join("repo"), &[]);
    git(&repo, &["checkout", "-b", "other"]);
    std::fs::write(repo.join("a.txt"), "other").unwrap();
    git(&repo, &["commit", "-am", "other"]);
    git(&repo, &["checkout", "main"]);
    std::fs::write(repo.join("a.txt"), "main").unwrap();
    git(&repo, &["commit", "-am", "main"]);
    let merge = std::process::Command::new("git")
        .current_dir(&repo)
        .args([
            "-c",
            "user.name=wai",
            "-c",
            "user.email=wai@example.invalid",
        ])
        .args(["merge", "other"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    let top = |id: &str, cx: &mut VisualTestContext| {
        let id = gpui_kit::SharedString::from(id.to_string());
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().top()
        })
    };
    let (conflicts, staged) = (
        top("sc-group-Conflicts-name", cx),
        top("sc-group-Staged-name", cx),
    );
    assert!(conflicts < staged, "{conflicts:?} {staged:?}");
    assert_eq!(
        sc_label("sc-row-Conflicts-a.txt-letter", cx).as_deref(),
        Some("C")
    );
    sc_press(&format!("{}-stage", sc_row("Conflicts", "a.txt")), cx);
    wait_until(cx, "the conflict resolved", |cx| {
        !sc_found("sc-group-Conflicts-name", cx)
    });
    assert!(sc_found(&sc_row("Staged", "a.txt"), cx));
}

/// The open dialog's title and body.
fn sc_dialog(cx: &mut VisualTestContext) -> (Option<String>, Option<String>) {
    cx.update(|window, _| {
        let label = |id: &'static str| {
            window
                .try_find(id)
                .and_then(|e| e.label().map(String::from))
        };
        (label("confirm-heading"), label("confirm-body"))
    })
}

#[gpui_kit::test]
fn cpr_discard_on_a_tracked_file_asks_discard_changes(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press(&format!("{}-discard", sc_row("Changes", "src/lib.rs")), cx);
    let (title, body) = sc_dialog(cx);
    assert_eq!(title.as_deref(), Some("Discard changes to \"lib.rs\"?"));
    assert_eq!(
        body.as_deref(),
        Some("This will revert the unstaged changes to this file. This cannot be undone.")
    );
    let words = cx.update(|window, _| {
        (
            window.find("confirm").label().map(String::from),
            window.find("cancel").label().map(String::from),
        )
    });
    assert_eq!(words, (Some("Discard".into()), Some("Cancel".into())));
}

#[gpui_kit::test]
fn cpr_discard_on_an_untracked_file_asks_delete(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press(&format!("{}-discard", sc_row("Changes", "notes.md")), cx);
    let (title, body) = sc_dialog(cx);
    assert_eq!(title.as_deref(), Some("Delete \"notes.md\"?"));
    assert_eq!(
        body.as_deref(),
        Some("This will permanently delete this file. This cannot be undone.")
    );
    let confirm = cx.update(|window, _| window.find("confirm").label().map(String::from));
    assert_eq!(confirm.as_deref(), Some("Delete"));
}

#[gpui_kit::test]
fn cpr_discard_all_asks_with_the_count(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press("sc-group-Changes-discard-all", cx);
    let (title, body) = sc_dialog(cx);
    assert_eq!(title.as_deref(), Some("Discard all unstaged changes?"));
    assert_eq!(
        body.as_deref(),
        Some(
            "This will revert unstaged changes and permanently delete any untracked files among these 2 files. This cannot be undone."
        )
    );
    let confirm = cx.update(|window, _| window.find("confirm").label().map(String::from));
    assert_eq!(confirm.as_deref(), Some("Discard all"));
}

#[gpui_kit::test]
fn cpr_confirmed_discard_reverts_and_deletes_keeping_staged(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    // src/new.rs: staged "a b c", then edited again.
    std::fs::write(repo.join("src/new.rs"), "a\nb\nc\nd\n").unwrap();
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    sc_press("sc-group-Changes-discard-all", cx);
    click("confirm", cx);
    wait_until(cx, "Changes empty", |cx| {
        sc_found("sc-group-Changes-empty", cx)
    });
    assert_eq!(
        std::fs::read_to_string(repo.join("src/lib.rs")).unwrap(),
        "one\ntwo\n"
    );
    assert!(
        !repo.join("notes.md").exists(),
        "the untracked file is deleted"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("src/new.rs")).unwrap(),
        "a\nb\nc\n"
    );
    assert_eq!(sc_status(&repo), "A  src/new.rs");
    assert!(sc_found(&sc_row("Staged", "src/new.rs"), cx));
}

#[gpui_kit::test]
fn cpr_cancelled_discard_changes_nothing(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let before = sc_status(&repo);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    sc_press("sc-group-Changes-discard-all", cx);
    click("cancel", cx);
    crate::source_control::tests::settle(400, &sc, cx);
    assert_eq!(sc_status(&repo), before);
    assert_eq!(
        std::fs::read_to_string(repo.join("src/lib.rs")).unwrap(),
        "one\nthree\n"
    );
    assert!(repo.join("notes.md").exists());
    assert_eq!(sc_dialog(cx), (None, None), "the dialog is closed");
}

/// The message box's text.
fn sc_message(
    sc: &Entity<crate::source_control::SourceControl>,
    cx: &mut VisualTestContext,
) -> String {
    let input = sc.read_with(cx, |sc, _| sc.message.clone().expect("the box is drawn"));
    input.read_with(cx, |i, _| i.value().to_string())
}

fn sc_set_message(
    sc: &Entity<crate::source_control::SourceControl>,
    text: &str,
    cx: &mut VisualTestContext,
) {
    let input = sc.read_with(cx, |sc, _| sc.message.clone().expect("the box is drawn"));
    let text = text.to_string();
    cx.update(|window, cx| input.update(cx, |i, cx| i.set_value(text, window, cx)));
}

/// The message box leaves with Review: the very next key is typed in the prompt.
#[gpui_kit::test]
fn the_prompt_takes_the_caret_of_a_closed_review(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, session, sc, cx) = in_repo(&repo, cx);
    sc_press("sc-message", cx);
    cx.simulate_input("fix");
    assert_eq!(sc_message(&sc, cx), "fix");
    cx.simulate_keystrokes("secondary-alt-r x");
    assert!(!sc_found("sc-message", cx), "Review is closed");
    assert_eq!(session.read_with(cx, |s, cx| s.draft(cx)), "x");
}

/// Focusing the commit message box draws the theme's focus ring around it.
#[gpui_kit::test]
fn cpr_message_box_shows_focus_ring(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    use gpui_kit::component::ActiveTheme as _;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let border = |cx: &mut VisualTestContext| {
        let at = place("sc-message", cx);
        let (quads, scale) = painted(cx);
        let sides = |b: gpui_kit::Bounds<gpui_kit::ScaledPixels>| {
            [b.left(), b.top(), b.right(), b.bottom()].map(gpui_kit::ScaledPixels::as_f32)
        };
        let at = sides(at.scale(scale));
        quads
            .into_iter()
            .rfind(|q| (sides(q.bounds).iter().zip(at)).all(|(a, b)| (a - b).abs() < 1.))
            .expect("sc-message quad")
            .border_color
    };
    let ring = cx.update(|_, cx| cx.theme().ring);
    assert_ne!(border(cx), ring, "no ring before focus");
    sc_press("sc-message", cx);
    assert_eq!(border(cx), ring, "ring while focused");
}

#[gpui_kit::test]
fn cpr_message_box_has_placeholder_and_sparkles(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let placeholder = sc.read_with(cx, |sc, cx| {
        sc.message
            .as_ref()
            .unwrap()
            .read(cx)
            .presentation()
            .placeholder()
            .to_string()
    });
    assert_eq!(placeholder, "Message");
    assert_eq!(sc_label("sc-draft", cx).as_deref(), Some("Draft with fake"));
}

#[gpui_kit::test]
fn cpr_sparkles_disabled_without_staged_files(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    crate::git::tests::git(&repo, &["reset", "-q"]);
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    assert_eq!(
        sc_label("sc-draft", cx).as_deref(),
        Some("Stage changes to draft a message")
    );
    assert_eq!(
        cx.update(|window, _| window.find("sc-draft").disabled()),
        Some(true)
    );
}

#[gpui_kit::test]
fn cpr_draft_shows_the_hint_and_stays_out_of_the_transcript(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo_with;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let flags = "--reply 'feat: x' --chunk-delay-ms 600000";
    let (workspace, session, _sc, cx) = in_repo_with(flags, &repo, cx);
    let before = session.read_with(cx, |s, _| s.model.items.len());
    sc_press("sc-draft", cx);
    wait_until(cx, "the drafting hint", |cx| {
        sc_label("sc-hint", cx).as_deref() == Some("fake is drafting from the staged diff\u{2026}")
    });
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 1, "no session for the draft")
    });
    assert_eq!(session.read_with(cx, |s, _| s.model.items.len()), before);
}

#[gpui_kit::test]
fn cpr_draft_replaces_the_text(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo_with;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, sc, cx) = in_repo_with("--reply 'feat: add new.rs'", &repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "old text", cx);
    sc_press("sc-draft", cx);
    wait_until(cx, "the draft", |cx| {
        sc_message(&sc, cx) == "feat: add new.rs"
    });
    // The drafting line is gone; the primary action's hint is back.
    assert_eq!(
        sc_label("sc-hint", cx).as_deref(),
        Some("Commit the staged files")
    );
}

#[gpui_kit::test]
fn cpr_failed_draft_keeps_the_text(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "mine", cx);
    sc.update(cx, |sc, _| sc.agent = "nobody".into()); // no such agent: the ask fails
    sc_press("sc-draft", cx);
    wait_until(cx, "the failure", |cx| {
        sc_label("sc-hint", cx).as_deref() == Some("Failed to draft the commit message")
    });
    assert_eq!(sc_message(&sc, cx), "mine");
}

#[gpui_kit::test]
fn cpr_draft_past_60s_reads_timed_out(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo_with;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let flags = "--reply 'a b c d' --chunk-delay-ms 600000";
    let (workspace, _s, sc, cx) = in_repo_with(flags, &repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "mine", cx);
    sc_press("sc-draft", cx);
    wait_until(cx, "the ask to start", |cx| {
        workspace.read_with(cx, |w, _| !w.hidden_asks.is_empty())
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(61));
    wait_until(cx, "the timeout", |cx| {
        sc_label("sc-hint", cx).as_deref() == Some("Drafting timed out after 60s")
    });
    assert_eq!(sc_message(&sc, cx), "mine");
}

#[gpui_kit::test]
fn cpr_message_box_grows_to_168px_then_scrolls(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let height = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            f32::from(window.find("sc-message").bounds().size.height)
        })
    };
    let empty = height(cx);
    assert!(empty >= 56.0, "{empty}");
    sc_set_message(&sc, &"line\n".repeat(4), cx);
    let some = height(cx);
    assert!(some > empty, "{some} > {empty}");
    sc_set_message(&sc, &"line\n".repeat(60), cx);
    let many = height(cx);
    assert!(many <= 168.0, "{many}");
    assert!(many > 150.0, "grew to the cap: {many}");
    sc_set_message(&sc, &"line\n".repeat(120), cx);
    assert_eq!(height(cx), many, "past the cap it scrolls");
}

/// A repository with `src/new.rs` staged, a Git identity, and `hook` as its pre-commit hook.
#[cfg(unix)]
fn committing_repo(dir: &std::path::Path, hook: &str) -> std::path::PathBuf {
    let repo = dirty_repo(dir);
    crate::git::tests::identity(&repo, true);
    crate::git::tests::hook(&repo, hook);
    repo
}

fn sc_ahead(cx: &mut VisualTestContext) -> String {
    sc_label("sc-sync", cx).unwrap_or_default()
}

/// The split button is one capsule as wide as the message box: its halves touch, are square
/// where they meet and fill together. Lit, a hairline parts them.
#[gpui_kit::test]
fn cpr_split_button_is_one_capsule(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let (left, right) = (place("sc-primary", cx), place("popup", cx));
    let field = place("sc-message", cx);
    assert_eq!(left.right(), right.left(), "the halves touch");
    assert_eq!((left.top(), left.bottom()), (right.top(), right.bottom()));
    assert_eq!((left.left(), right.right()), (field.left(), field.right()));
    let off = button_fill("popup", cx);
    assert_eq!(button_fill("sc-primary", cx), off, "grey together");
    // A message turns Commit on: both halves light up.
    sc_set_message(&sc, "feat: x", cx);
    let ([a, b, c, d], lit) = quad_on(left, cx);
    assert!(a > 0. && d > 0. && b == 0. && c == 0., "{:?}", [a, b, c, d]);
    let ([a, b, c, d], other) = quad_on(right, cx);
    assert!(a == 0. && d == 0. && b > 0. && c > 0., "{:?}", [a, b, c, d]);
    assert_eq!(lit, other, "one fill");
    assert_ne!(off, Some(lit), "grey before");
    let seam = fill(&painted(cx), point(right.left() - px(0.5), left.center().y));
    assert!(seam.is_some() && seam != Some(lit), "{seam:?}");
}

/// While a card waits for the user, the one filled button is the card's: the split button is
/// grey and still works, and lights up again once the card is answered.
#[gpui_kit::test]
fn cpr_split_button_is_plain_while_a_card_waits(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo_with;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    crate::git::tests::git(&repo, &["reset", "-q"]);
    let (_w, session, _sc, cx) = in_repo_with("--ask-permission", &repo, cx);
    cx.run_until_parked();
    assert_eq!(sc_label("sc-primary", cx).as_deref(), Some("Stage all"));
    let lit = button_fill("sc-primary", cx);
    assert_eq!(button_fill("popup", cx), lit);
    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    let waits = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.model.state == TurnState::NeedsYou)
    };
    wait_until(cx, "the card", waits);
    assert_eq!(button_fill("perm-allow_once", cx), lit, "the card's");
    for half in ["sc-primary", "popup"] {
        assert_ne!(button_fill(half, cx), lit, "{half}");
    }
    assert_ne!(
        cx.update(|w, _| w.find("sc-primary").disabled()),
        Some(true)
    );
    click("perm-allow_once", cx);
    wait_until(cx, "the answer", |cx| !waits(cx));
    assert_eq!(button_fill("sc-primary", cx), lit);
    assert_eq!(button_fill("popup", cx), lit);
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_primary_button_shows_spinner_and_label_while_running(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let go = tmp.path().join("go");
    let hook = format!("while [ ! -f '{}' ]; do sleep 0.05; done", go.display());
    let repo = committing_repo(&tmp.path().join("repo"), &hook);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    assert!(!sc_found("sc-primary-spinner", cx));
    sc_set_message(&sc, "feat: x", cx);
    let lit = button_fill("sc-primary", cx);
    struct Release(std::path::PathBuf);
    impl Drop for Release {
        fn drop(&mut self) {
            std::fs::write(&self.0, "").ok();
        }
    }
    let _release = Release(go.clone());
    // A parked executor waits for the hook: click without parking, and look at once.
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("sc-primary").bounds().center()
    });
    cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
    cx.update(|window, cx| window.click("sc-primary", cx));
    assert_eq!(
        sc_label("sc-primary", cx).as_deref(),
        Some("Committing\u{2026}")
    );
    assert!(sc_found("sc-primary-spinner", cx));
    assert_eq!(
        cx.update(|w, _| w.find("sc-primary").disabled()),
        Some(true)
    );
    // It stays lit, both halves.
    assert_eq!(button_fill("sc-primary", cx), lit);
    assert_eq!(button_fill("popup", cx), lit);
    std::fs::write(&go, "").unwrap();
    wait_until(cx, "the spinner to go", |cx| {
        !sc_found("sc-primary-spinner", cx)
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_create_pr_reads_creating_pr_while_running(cx: &mut TestAppContext) {
    use crate::source_control::tests::{in_repo_gh, pr_repo};
    let tmp = tempfile::tempdir().unwrap();
    let (repo, _bare, _dir, gh) = pr_repo(tmp.path());
    let flags = "--reply 'a b c d' --chunk-delay-ms 600000";
    let (workspace, session, _sc, cx) = in_repo_gh(flags, Some(gh), &repo, cx);
    wait_until(cx, "Create PR", |cx| {
        sc_label("sc-primary", cx).as_deref() == Some("Create PR")
    });
    sc_press("sc-primary", cx);
    wait_until(cx, "the draft to start", |cx| {
        workspace.read_with(cx, |w, _| !w.hidden_asks.is_empty())
    });
    assert_eq!(
        sc_label("sc-primary", cx).as_deref(),
        Some("Creating PR\u{2026}")
    );
    assert!(sc_found("sc-primary-spinner", cx));
    assert_eq!(
        cx.update(|w, _| w.find("sc-primary").disabled()),
        Some(true)
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(61));
    wait_until(cx, "the pull request", |cx| {
        session.read_with(cx, |s, _| s.pr.is_some())
    });
    wait_until(cx, "the spinner to go", |cx| {
        !sc_found("sc-primary-spinner", cx)
    });
    assert_ne!(
        sc_label("sc-primary", cx).as_deref(),
        Some("Creating PR\u{2026}")
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_commit_click_and_cmd_enter_commit_with_hooks(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let mark = tmp.path().join("ran");
    let hook = format!("echo ran >> '{}'", mark.display());
    let repo = committing_repo(&tmp.path().join("repo"), &hook);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let ran = || {
        let text = std::fs::read_to_string(&mark).unwrap_or_default();
        text.lines().count()
    };
    sc_set_message(&sc, "feat: first", cx);
    sc_press("sc-primary", cx);
    wait_until(cx, "the click's commit", |_| ran() == 1);
    wait_until(cx, "Staged empty", |cx| {
        sc_found("sc-group-Staged-empty", cx)
    });
    // The second: stage what is left, then Cmd+Enter in the box.
    sc_press("sc-group-Changes-stage-all", cx);
    wait_until(cx, "Changes empty", |cx| {
        sc_found("sc-group-Changes-empty", cx)
    });
    sc_set_message(&sc, "feat: second", cx);
    let input = sc.read_with(cx, |sc, _| sc.message.clone().unwrap());
    cx.update(|window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.press("cmd-enter", cx);
    });
    wait_until(cx, "the shortcut's commit", |_| ran() == 2);
    let log = crate::git::tests::git(&repo, &["log", "-2", "--format=%s"]);
    assert_eq!(log, "feat: second\nfeat: first");
}

/// Opens the chevron's menu.
fn sc_open_menu(cx: &mut VisualTestContext) {
    sc_press("popup", cx);
}

/// Picks the menu item named `label`.
fn sc_pick(label: &str, cx: &mut VisualTestContext) {
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .find(gpui_kit::SharedString::from(format!("sc-menu-{label}")))
            .bounds()
            .center()
    });
    cx.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
    cx.simulate_click(at, gpui_kit::Modifiers::none());
    cx.run_until_parked();
}

/// `repo` with an empty bare `origin` next to it.
#[cfg(unix)]
fn add_origin(repo: &std::path::Path) -> std::path::PathBuf {
    let bare = repo.parent().unwrap().join("origin.git");
    crate::git::tests::git(
        repo.parent().unwrap(),
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    crate::git::tests::git(repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    bare
}

#[gpui_kit::test]
fn cpr_chevron_opens_the_menu(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "feat: x", cx);
    assert!(!sc_found("sc-menu-Commit", cx), "closed until opened");
    sc_open_menu(cx);
    for label in [
        "Commit",
        "Commit & push",
        "Commit, push & create PR",
        "Push",
        "Pull",
        "Fetch",
        "Undo last commit",
    ] {
        assert!(sc_found(&format!("sc-menu-{label}"), cx), "{label}");
    }
    let note =
        |label: &str, cx: &mut VisualTestContext| sc_label(&format!("sc-menu-{label}-note"), cx);
    assert_eq!(note("Pull", cx).as_deref(), Some("Nothing to pull"));
    assert_eq!(
        note("Push", cx).as_deref(),
        Some("Add a remote named origin to publish")
    );
    assert_eq!(note("Commit", cx), None, "Commit is enabled");
    let named = cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .find_all_by_label("More commit and remote actions")
            .len()
    });
    assert!(named > 0, "the chevron is named");
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_commit_and_push_commits_then_publishes(cx: &mut TestAppContext) {
    use crate::git::tests::git;
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = committing_repo(&tmp.path().join("repo"), "exit 0");
    let bare = add_origin(&repo);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "feat: add new.rs", cx);
    sc_open_menu(cx);
    sc_pick("Commit & push", cx);
    wait_until(cx, "the publish", |cx| sc_ahead(cx) == "0 ahead, 0 behind");
    let head = git(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(git(&bare, &["rev-parse", "main"]), head);
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "feat: add new.rs"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "@{u}"]),
        "origin/main"
    );
    assert_eq!(sc_message(&sc, cx), "");
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_failed_chain_step_stops_the_rest(cx: &mut TestAppContext) {
    use crate::git::tests::git;
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = committing_repo(&tmp.path().join("repo"), "echo 'hook says no' >&2; exit 1");
    let bare = add_origin(&repo);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "feat: add new.rs", cx);
    sc_open_menu(cx);
    sc_pick("Commit & push", cx);
    wait_until(cx, "the failure", |cx| {
        sc_label("sc-hint", cx).as_deref() == Some("hook says no")
    });
    assert_eq!(git(&bare, &["branch", "--list"]), "", "nothing was pushed");
    assert_eq!(sc_ahead(cx), "2 ahead, 0 behind");
    assert_eq!(sc_message(&sc, cx), "feat: add new.rs");
}

#[gpui_kit::test]
fn cpr_escape_or_outside_click_closes_the_menu(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = dirty_repo(&tmp.path().join("repo"));
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_open_menu(cx);
    assert!(sc_found("sc-menu-Fetch", cx));
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();
    assert!(!sc_found("sc-menu-Fetch", cx), "Escape closes it");
    sc_open_menu(cx);
    assert!(sc_found("sc-menu-Fetch", cx));
    let outside = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("sc-branch").bounds().center()
    });
    cx.simulate_click(outside, gpui_kit::Modifiers::none());
    cx.run_until_parked();
    assert!(!sc_found("sc-menu-Fetch", cx), "a click outside closes it");
}

#[gpui_kit::test]
fn cpr_push_button_pushes_upstream(cx: &mut TestAppContext) {
    use crate::git::tests::{commit_file, git, with_origin};
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let (repo, bare, _) = with_origin(tmp.path());
    commit_file(&repo, "one.txt", 5);
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    assert_eq!(sc_label("sc-primary", cx).as_deref(), Some("Push 1 commit"));
    sc_press("sc-primary", cx);
    wait_until(cx, "the push", |cx| sc_ahead(cx) == "0 ahead, 0 behind");
    assert_eq!(
        git(&bare, &["rev-parse", "main"]),
        git(&repo, &["rev-parse", "HEAD"])
    );
}

#[gpui_kit::test]
fn cpr_publish_button_sets_origin_upstream(cx: &mut TestAppContext) {
    use crate::git::tests::{commit_file, git, with_origin};
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let (repo, bare, _) = with_origin(tmp.path());
    git(&repo, &["checkout", "-b", "topic"]);
    commit_file(&repo, "one.txt", 5);
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    let label = sc_label("sc-primary", cx).unwrap_or_default();
    assert!(label.starts_with("Publish branch"), "{label}");
    sc_press("sc-primary", cx);
    wait_until(cx, "the publish", |cx| {
        sc_label("sc-primary", cx).is_some_and(|l| !l.starts_with("Publish"))
    });
    assert_eq!(
        git(&bare, &["rev-parse", "topic"]),
        git(&repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "@{u}"]),
        "origin/topic"
    );
}

#[gpui_kit::test]
fn cpr_pull_button_fast_forwards(cx: &mut TestAppContext) {
    use crate::git::tests::{commit_file, git, with_origin};
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let (repo, _, other) = with_origin(tmp.path());
    commit_file(&other, "theirs.txt", 5);
    git(&other, &["push"]);
    git(&repo, &["fetch"]);
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    assert_eq!(sc_label("sc-primary", cx).as_deref(), Some("Pull 1 commit"));
    sc_press("sc-primary", cx);
    wait_until(cx, "the pull", |cx| sc_ahead(cx) == "0 ahead, 0 behind");
    assert!(repo.join("theirs.txt").exists());
    assert_eq!(
        git(&repo, &["rev-list", "--merges", "--count", "HEAD"]),
        "0"
    );
}

#[gpui_kit::test]
fn cpr_fetch_item_updates_behind(cx: &mut TestAppContext) {
    use crate::git::tests::{commit_file, git, with_origin};
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let (repo, _, other) = with_origin(tmp.path());
    let (_w, _s, _sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    commit_file(&other, "theirs.txt", 5);
    git(&other, &["push"]);
    assert_eq!(
        sc_ahead(cx),
        "0 ahead, 0 behind",
        "the count moves only on a fetch"
    );
    sc_open_menu(cx);
    sc_pick("Fetch", cx);
    wait_until(cx, "the fetch", |cx| sc_ahead(cx) == "0 ahead, 1 behind");
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_undo_puts_the_message_back_and_keeps_files_staged(cx: &mut TestAppContext) {
    use crate::git::tests::git;
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = committing_repo(&tmp.path().join("repo"), "exit 0");
    git(&repo, &["commit", "-m", "feat: add new.rs\n\nwith a body"]);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    assert!(!sc_found(&sc_row("Staged", "src/new.rs"), cx));
    sc_open_menu(cx);
    sc_pick("Undo last commit", cx);
    wait_until(cx, "the undo", |cx| {
        sc_found(&sc_row("Staged", "src/new.rs"), cx)
    });
    assert_eq!(sc_message(&sc, cx), "feat: add new.rs\n\nwith a body");
    assert!(sc_status(&repo).contains("A  src/new.rs"));
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_successful_commit_empties_box_and_grows_ahead(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let repo = committing_repo(&tmp.path().join("repo"), "exit 0");
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    assert_eq!(sc_ahead(cx), "2 ahead, 0 behind");
    sc_set_message(&sc, "feat: add new.rs", cx);
    sc_press("sc-primary", cx);
    wait_until(cx, "the commit", |cx| sc_ahead(cx) == "3 ahead, 0 behind");
    assert_eq!(sc_message(&sc, cx), "");
    let row = sc_row("Staged", "src/new.rs");
    assert!(!sc_found(&row, cx), "it left Staged");
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_failed_commit_keeps_the_message(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let hook = "echo 'hook says no' >&2; exit 1";
    let repo = committing_repo(&tmp.path().join("repo"), hook);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "feat: add new.rs", cx);
    sc_press("sc-primary", cx);
    wait_until(cx, "the failure", |cx| {
        sc_label("sc-hint", cx).as_deref() == Some("hook says no")
    });
    assert_eq!(sc_message(&sc, cx), "feat: add new.rs");
    assert_eq!(sc_ahead(cx), "2 ahead, 0 behind");
}

#[cfg(unix)]
#[gpui_kit::test]
fn cpr_failed_command_shows_its_first_line_until_next_action(cx: &mut TestAppContext) {
    use crate::source_control::tests::in_repo;
    let tmp = tempfile::tempdir().unwrap();
    let hook = "echo 'line one' >&2; echo 'line two' >&2; exit 1";
    let repo = committing_repo(&tmp.path().join("repo"), hook);
    let (_w, _s, sc, cx) = in_repo(&repo, cx);
    cx.run_until_parked();
    sc_set_message(&sc, "feat: x", cx);
    sc_press("sc-primary", cx);
    wait_until(cx, "the first line", |cx| {
        sc_label("sc-hint", cx).as_deref() == Some("line one")
    });
    sc_press("sc-group-Changes-stage-all", cx);
    wait_until(cx, "the next action to clear it", |cx| {
        sc_label("sc-hint", cx).as_deref() != Some("line one")
    });
}

/// A repository with a linked worktree `.worktrees/dock-dark`: (main checkout, worktree).
#[cfg(unix)]
fn linked(dir: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
    use crate::git::tests::{git, repo_with};
    let main = repo_with(&dir.join("repo"), &[]);
    git(
        &main,
        &[
            "worktree",
            "add",
            ".worktrees/dock-dark",
            "-b",
            "wai/dock-dark",
        ],
    );
    let wt = wai_settings::canonical(&main.join(".worktrees/dock-dark"));
    (main, wt)
}

#[cfg_attr(not(unix), allow(dead_code))]
fn record() -> wai_settings::WorktreeRecord {
    wai_settings::WorktreeRecord {
        from: "main".into(),
        copied: Some(2),
        setup: Some(wai_settings::SetupState::Done),
    }
}

/// `set_project` reloads settings from the user's folder: put the fake agent there.
#[cfg(unix)]
fn keep_fake_agent(
    workspace: &Entity<Workspace>,
    user: &std::path::Path,
    cx: &mut VisualTestContext,
) {
    let command = fake_settings("").agents["fake"].command.clone();
    let file =
        format!("default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{command}\'\'\'\n");
    std::fs::write(user.join("settings.toml"), file).unwrap();
    workspace.update(cx, |w, _| w.user_dir = user.to_path_buf());
}

/// A session in `folder` once its inspector shows: the workspace keeps `records` in `state`.
#[cfg(unix)]
fn in_folder<'a>(
    cx: &'a mut TestAppContext,
    folder: &std::path::Path,
    records: &[(&std::path::Path, wai_settings::WorktreeRecord)],
    state: &std::path::Path,
) -> (
    Entity<Workspace>,
    Entity<crate::chat::ChatSession>,
    &'a mut VisualTestContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    if !state.exists() {
        AppState {
            worktrees: records
                .iter()
                .map(|(p, r)| (p.to_path_buf(), r.clone()))
                .collect(),
            ..AppState::default()
        }
        .save(state)
        .unwrap();
    }
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.to_path_buf()));
    keep_fake_agent(&workspace, state.parent().unwrap(), cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.restore(window, cx)));
    cx.simulate_resize(size(px(1400.), px(900.)));
    workspace.update(cx, |w, _| w.tools.column = Some("wai.agents-toggle".into()));
    let folder = folder.to_path_buf();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
    let session = start_now(&workspace, cx);
    wait_until(cx, "the session's repository", |cx| {
        session.read_with(cx, |s, _| s.head.is_some())
    });
    (workspace, session, cx)
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_worktree_section_under_the_agents_and_the_changes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt) = linked(tmp.path());
    std::fs::write(wt.join("more.txt"), "x\n").unwrap();
    let (_w, session, cx) = in_folder(cx, &wt, &[(&wt, record())], &tmp.path().join("state.json"));
    session.update(cx, |s, cx| {
        s.handle_event(&running("a", false), cx);
        cx.notify();
    });
    wait_until(cx, "the section", |cx| {
        found("inspector-worktree-branch", cx)
    });
    wait_until(cx, "the changes", |cx| found("inspector-changes-rows", cx));
    let tops = [
        place(("inspector-agent-name", 0usize), cx),
        place("inspector-changes-rows", cx),
        place("inspector-worktree-branch", cx),
    ]
    .map(|at| at.top());
    assert!(tops.is_sorted(), "{tops:?}");
    let said = |id: &str, cx: &mut VisualTestContext| sc_label(id, cx).unwrap();
    assert_eq!(
        said("inspector-worktree-branch", cx),
        "Branch, wai/dock-dark"
    );
    assert_eq!(said("inspector-worktree-from", cx), "From, main");
    assert_eq!(
        said("inspector-worktree-path", cx),
        "Path, .worktrees/dock-dark"
    );
    assert_eq!(said("inspector-worktree-copied", cx), "Copied, 2 files");
    assert_eq!(said("inspector-worktree-setup", cx), "Setup, Done");
    drop(main);
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_worktree_section_survives_a_relaunch(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_main, wt) = linked(tmp.path());
    let state = tmp.path().join("state.json");
    // The first run records the worktree and saves its state...
    AppState::default().save(&state).unwrap();
    let (first, first_cx) = open_at(cx, fake_settings(""), Some(state.clone()));
    first.update(first_cx, |w, cx| {
        w.record_worktree(wt.clone(), record(), cx)
    });
    assert_eq!(AppState::load(&state).worktrees[&wt], record());
    first_cx.update(|window, _| window.remove_window());
    // ...and the next run, loading that file, shows the same section.
    let (_w, _s, cx) = in_folder(cx, &wt, &[], &state);
    wait_until(cx, "the section", |cx| {
        found("inspector-worktree-branch", cx)
    });
    let said = |id: &str, cx: &mut VisualTestContext| sc_label(id, cx);
    assert_eq!(
        said("inspector-worktree-from", cx).as_deref(),
        Some("From, main")
    );
    assert_eq!(
        said("inspector-worktree-copied", cx).as_deref(),
        Some("Copied, 2 files")
    );
    assert_eq!(
        said("inspector-worktree-setup", cx).as_deref(),
        Some("Setup, Done")
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_no_worktree_section_for_the_main_checkout(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt) = linked(tmp.path());
    // A record for the main checkout itself changes nothing: it is not a linked worktree.
    let (workspace, session, cx) =
        in_folder(cx, &main, &[(&main, record())], &tmp.path().join("s.json"));
    wait_until(cx, "its status", |cx| {
        let sc = session.read_with(cx, |s, _| s.source_control.clone());
        sc.is_some_and(|sc| sc.read_with(cx, |sc, _| sc.loaded()))
    });
    assert!(!found("inspector-worktree-branch", cx));
    // Nor a folder outside Git.
    let plain = tmp.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(plain, window, cx)));
    let second = start_now(&workspace, cx);
    cx.run_until_parked();
    assert!(second.read_with(cx, |s, _| s.head.is_none()));
    assert!(found("inspector", cx));
    assert!(!found("inspector-worktree-branch", cx));
    drop(wt);
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_agent_row_starts_after_setup(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_main, wt) = linked(tmp.path());
    let (_w, session, cx) = in_folder(cx, &wt, &[], &tmp.path().join("state.json"));
    session.update(cx, |s, cx| {
        s.preparing = true;
        cx.notify();
    });
    assert_eq!(
        crate::sidebar::tests::label(("inspector-agent", 0usize), cx).as_deref(),
        Some("fake, Starts after setup")
    );
    session.update(cx, |s, cx| {
        s.preparing = false;
        cx.notify();
    });
    assert_ne!(
        crate::sidebar::tests::label(("inspector-agent", 0usize), cx).as_deref(),
        Some("fake, Starts after setup")
    );
}
