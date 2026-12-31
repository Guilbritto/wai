//! Tests of the Sessions list: its sections, what lists where, folding and the filter.

#[cfg(unix)]
use gpui_kit::test::TestQueryExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use wai_settings::{AppState, WorkArea};

use super::{
    SECTIONS, add, area, areas, bounds_of, chain, colors, group, groups, label, named, open_row,
    opened_by, park, press, section_of, set_areas, snoozed, type_name, with_idle, with_sessions,
    work_area, y_of,
};
#[cfg(unix)]
use super::{request, row_words, with_subagents};
use crate::chat::TurnState;
use crate::lifecycle::Lifecycle;
use crate::sidebar::{detail, words};
use crate::workspace::tests::{
    click, fake_settings, history_settings, launch, load_history, menu_item, open, open_at,
    question, start_now,
};
use crate::workspace::{Place, Workspace};

/// A double click under the open rows opens a draft; one on a History row only opens that row.
#[gpui_kit::test]
fn double_click_on_the_empty_panel_opens_a_draft(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(1));
    load_history(&workspace, 1, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.double_click("sessions-blank", cx);
    });
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.drafts.len(), 1);
        assert!(w.sessions.is_empty());
    });

    press("place-history", cx);
    cx.update(|window, cx| window.double_click(("history", 0usize), cx));
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.sessions.len(), 1, "the row resumed");
        assert_eq!(w.drafts.len(), 1, "and opened no draft");
    });
}

#[gpui_kit::test]
fn session_rows_keep_their_indexes_next_to_drafts(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let session = start_now(&workspace, cx);
    cx.simulate_keystrokes("secondary-n");
    let title = session.read_with(cx, |s, _| s.model.shown_title().map(str::to_string));
    assert_eq!(
        label(("open", 0usize), cx),
        Some(title.unwrap_or("New session".into()))
    );
    assert!(label(("draft", 0usize), cx).is_some());
}

/// A session in the terminal sits in Done, whatever its closed chat last said, with a
/// terminal for its glyph.
#[cfg(unix)] // `cat` is the shell
#[gpui_kit::test]
fn a_session_in_the_terminal_sits_in_done_with_a_terminal_mark(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent and the shell are real processes
    let (workspace, cx) = crate::workspace::tests::fake_claude(cx, "");
    let session = start_now(&workspace, cx);
    crate::workspace::tests::said_hi(&session, cx);
    menu_item(("open", 0usize), "Continue in terminal", cx);
    session.update(cx, |s, _| s.model.state = TurnState::Working);

    assert_eq!(label("sec-active", cx).as_deref(), Some("Ready 1"));
    assert!(label("sec-working", cx).is_none());
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find_by_label("In the terminal").is_some());
    });
}

#[gpui_kit::test]
fn filter_finds_sessions_in_work_areas(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    let s = workspace.read_with(cx, |w, _| w.sessions.clone());
    let a = WorkArea {
        collapsed: true,
        ..area("A", &[&s[0]], cx)
    };
    set_areas(&workspace, vec![a], cx);
    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("SESSION 0");
    cx.run_until_parked();
    assert!(label(open_row(0), cx).is_some());
    assert!(label(work_area(0), cx).is_some());
    cx.simulate_keystrokes("escape");
    cx.simulate_input("zzz");
    cx.run_until_parked();
    assert_eq!(label(work_area(0), cx), None);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(areas(&workspace, cx)[0].collapsed);
    assert_eq!(label(open_row(0), cx), None);
}

/// The filter narrows Open and History to matching titles and shows matching groups
/// expanded; Esc clears it and every group is folded as it was. History shares it.
#[gpui_kit::test]
fn filter_narrows_open_and_history(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(3, cx);
    for name in ["A", "B"] {
        add("New group", &workspace, cx);
        type_name(name, "enter", cx);
    }
    menu_item(open_row(0), "Move to A", cx);
    menu_item(open_row(2), "Move to B", cx);
    press(("group-toggle", 0usize), cx);
    let before = groups(&workspace, cx);
    let open = |cx: &mut VisualTestContext| -> Vec<String> {
        (0..3).filter_map(|ix| label(open_row(ix), cx)).collect()
    };
    let go = |place: Place, cx: &mut VisualTestContext| {
        workspace.update(cx, |w, cx| {
            w.place = place;
            cx.notify();
        })
    };
    // Switched without a click, so the filter keeps the focus.
    let history = |cx: &mut VisualTestContext| -> Vec<String> {
        go(Place::History, cx);
        let rows = (0..3usize)
            .filter_map(|ix| label(("history", ix), cx))
            .collect();
        go(Place::Project, cx);
        rows
    };
    assert_eq!(open(cx), ["Session 1", "Session 2"]);

    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("SESSION 0");
    assert_eq!(open(cx), ["Session 0"], "its group shows expanded");
    assert_eq!(history(cx), ["Session 0"]);
    assert_eq!(label(group(1), cx), None, "a group with no match hides");
    assert_eq!(label("sessions-no-match", cx), None);

    cx.simulate_keystrokes("escape");
    assert_eq!(open(cx), ["Session 1", "Session 2"]);
    cx.simulate_input("zzz");
    assert_eq!(open(cx), Vec::<String>::new());
    assert_eq!(history(cx), Vec::<String>::new());
    let none = label("sessions-no-match", cx);
    assert_eq!(none.as_deref(), Some("No sessions match"));

    cx.simulate_keystrokes("escape");
    assert_eq!(groups(&workspace, cx), before);
    assert_eq!(open(cx), ["Session 1", "Session 2"]);
    assert_eq!(history(cx).len(), 3);
    assert_eq!(label("sessions-no-match", cx), None);
}

/// While the filter has text, folded Open shows its matches and a group's chevron does
/// nothing; cleared, each is as folded as before.
#[gpui_kit::test]
fn filter_unfolds_sections_without_changing_them(cx: &mut TestAppContext) {
    let (workspace, cx) = with_sessions(2, cx);
    add("New group", &workspace, cx);
    type_name("A", "enter", cx);
    menu_item(open_row(1), "Move to A", cx);
    press("sec-areas", cx);
    let state = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            (w.folded.contains("areas"), w.groups[0].collapsed)
        })
    };
    assert_eq!(state(cx), (true, false));

    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("session 1");
    assert_eq!(label(open_row(1), cx).as_deref(), Some("Session 1"));
    press(("group-toggle", 0usize), cx);
    assert_eq!(label(open_row(1), cx).as_deref(), Some("Session 1"));
    assert_eq!(state(cx), (true, false), "nothing written while filtering");

    cx.simulate_keystrokes("escape");
    assert_eq!(label(open_row(1), cx), None);
}

/// Open folds, and stays folded on a relaunch, as the groups keep their colours.
#[gpui_kit::test]
fn sections_fold_and_survive_a_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }
    start_now(&workspace, cx);
    for name in ["A", "B"] {
        add("New group", &workspace, cx);
        type_name(name, "enter", cx);
    }
    let folded = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.folded.contains("active"))
    };
    assert!(!folded(&workspace, cx));
    assert!(label(open_row(0), cx).is_some());
    press("sec-active", cx);
    assert!(label(open_row(0), cx).is_none());
    assert!(
        label(group(0), cx).is_some(),
        "groups are their own section"
    );
    assert!(folded(&workspace, cx));
    assert!(AppState::load(&path).folded_sections.contains("active"));

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    assert!(folded(&workspace, cx));
    assert_eq!(colors(&workspace, cx), [0, 1]);
    assert_eq!(
        label(("open-age", 0usize), cx),
        None,
        "a restored session has no time"
    );
}

/// The section headings on screen, top to bottom.
fn listing(cx: &mut VisualTestContext) -> Vec<&'static str> {
    let mut shown = Vec::new();
    for id in SECTIONS {
        if label(id, cx).is_some() {
            shown.push((y_of(id, cx), id));
        }
    }
    shown.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    shown.into_iter().map(|(_, id)| id).collect()
}

#[gpui_kit::test]
fn inbox_sections_in_order(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(5, cx);
    park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
    park(&workspace, 1, Lifecycle::Active, TurnState::Working, cx);
    park(&workspace, 2, Lifecycle::Active, TurnState::Idle, cx);
    park(&workspace, 3, snoozed(100), TurnState::Idle, cx);
    park(&workspace, 4, Lifecycle::Done, TurnState::Idle, cx);
    cx.simulate_keystrokes("secondary-n");
    assert_eq!(listing(cx), SECTIONS);
    let drafts = y_of("sec-drafts", cx);
    assert!(drafts > y_of("sec-snoozed", cx) && drafts < y_of("sec-done", cx));
    add("New group", &workspace, cx);
    let areas = y_of("sec-areas", cx);
    assert!(
        areas > drafts && areas < y_of("sec-done", cx),
        "Ended is last"
    );
}

#[gpui_kit::test]
fn inbox_a_snoozed_session_lists_in_snoozed(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
    park(&workspace, 1, snoozed(200), TurnState::Working, cx);
    assert_eq!(label("sec-snoozed", cx).as_deref(), Some("Snoozed 2"));
    assert_eq!(listing(cx), ["sec-snoozed"]);
}

#[gpui_kit::test]
fn inbox_a_done_session_lists_in_done(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(&workspace, 0, Lifecycle::Done, TurnState::Idle, cx);
    assert_eq!(label("sec-done", cx).as_deref(), Some("Ended 1"));
    assert_eq!(section_of(0, cx), "sec-done");
}

#[gpui_kit::test]
fn inbox_needs_you_holds_approvals_questions_and_errors(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    park(&workspace, 0, Lifecycle::Active, TurnState::NeedsYou, cx);
    park(
        &workspace,
        1,
        Lifecycle::Active,
        TurnState::Error("boom".into()),
        cx,
    );
    assert_eq!(label("sec-needs", cx).as_deref(), Some("Waiting for you 2"));
    assert_eq!(listing(cx), ["sec-needs"]);
}

#[gpui_kit::test]
fn inbox_working_holds_busy_sessions(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(&workspace, 0, Lifecycle::Active, TurnState::Working, cx);
    assert_eq!(label("sec-working", cx).as_deref(), Some("Working 1"));
    assert_eq!(section_of(0, cx), "sec-working");
}

#[gpui_kit::test]
fn inbox_active_holds_idle_sessions(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(1, cx);
    park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
    assert_eq!(label("sec-active", cx).as_deref(), Some("Ready 1"));
    assert_eq!(section_of(0, cx), "sec-active");
}

fn group_all(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update(cx, |w, cx| {
        let ids = w.sessions.iter().map(|s| s.read(cx).id.clone()).collect();
        w.groups.push(named("G", &[]));
        w.groups[0].sessions = ids;
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn inbox_parked_sessions_leave_their_group(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(3, cx);
    group_all(&workspace, cx);
    park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
    park(&workspace, 1, Lifecycle::Done, TurnState::Idle, cx);
    assert_eq!(section_of(0, cx), "sec-snoozed");
    assert_eq!(section_of(1, cx), "sec-done");
    let header = y_of(group(0), cx);
    assert!(y_of(open_row(0), cx) < header && y_of(open_row(1), cx) > header);
    assert!(y_of(open_row(2), cx) > header, "an Active member stays");
}

#[gpui_kit::test]
fn inbox_an_active_session_returns_to_its_group(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    group_all(&workspace, cx);
    park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
    assert!(y_of(open_row(0), cx) < y_of(group(0), cx));
    park(&workspace, 0, Lifecycle::Active, TurnState::Idle, cx);
    assert!(y_of(open_row(0), cx) > y_of(group(0), cx));
    assert_eq!(label("sec-snoozed", cx), None);
}

#[gpui_kit::test]
fn inbox_snoozed_sorts_by_wake_time(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(3, cx);
    park(&workspace, 0, snoozed(300), TurnState::Idle, cx);
    park(&workspace, 1, snoozed(100), TurnState::Idle, cx);
    park(&workspace, 2, snoozed(200), TurnState::Idle, cx);
    let mut rows = [0, 1, 2].map(|ix| (y_of(open_row(ix), cx), ix));
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(rows.map(|(_, ix)| ix), [1, 2, 0]);
}

#[gpui_kit::test]
fn inbox_active_and_snoozed_folds_survive_a_relaunch(
    cx: &mut TestAppContext,
    relaunch: &mut TestAppContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    while question(&workspace, cx).is_some() {
        click("approval-allow", cx);
    }
    start_now(&workspace, cx);
    start_now(&workspace, cx);
    park(&workspace, 1, snoozed(100), TurnState::Idle, cx);
    press("sec-active", cx);
    press("sec-snoozed", cx);
    assert!(label(open_row(0), cx).is_none());
    assert!(label(open_row(1), cx).is_none());
    let saved = AppState::load(&path).folded_sections;
    assert!(saved.contains("active") && saved.contains("snoozed"));

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
    launch(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.folded.contains("active") && w.folded.contains("snoozed"));
    });
}

#[gpui_kit::test]
fn inbox_empty_sections_have_no_heading(cx: &mut TestAppContext) {
    let (_workspace, cx) = with_idle(1, cx);
    assert_eq!(listing(cx), ["sec-active"]);
}

#[gpui_kit::test]
fn inbox_work_area_sessions_stay_in_their_area(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    let first = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    let a = area("A", &[&first], cx);
    set_areas(&workspace, vec![a], cx);
    park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
    assert_eq!(label("sec-snoozed", cx), None);
    assert!(y_of(open_row(0), cx) > y_of(work_area(0), cx));
}

/// With nothing open the list says what it is for.
#[gpui_kit::test]
fn empty_list_says_what_it_holds(cx: &mut TestAppContext) {
    let (_workspace, cx) = open(cx, fake_settings(""));
    let said = label("sessions-none", cx);
    assert_eq!(said.as_deref(), Some("No sessions yet"));
    cx.simulate_keystrokes("secondary-n");
    assert_eq!(label("sec-drafts", cx).as_deref(), Some("Drafts 1"));
    assert_eq!(label("sessions-none", cx), None);
}

/// A starting draft that waits for the setup script's yes reads "Waiting to run setup" in
/// Needs You, not in Drafts.
#[gpui_kit::test]
fn wt_waiting_setup_row_is_in_needs_you(cx: &mut TestAppContext) {
    use crate::chat::model::{ScriptAsk, ScriptKind};
    cx.executor().allow_parking(); // the fake agent is a real process
    let tmp = tempfile::tempdir().unwrap();
    let (settings, gate) = crate::workspace::tests::gated("", tmp.path());
    let (workspace, cx) = open(cx, settings);
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("build it");
    cx.simulate_keystrokes("enter");
    // Sent, it starts among the sessions at work.
    assert_eq!(label("sec-working", cx).as_deref(), Some("Working 1"));
    assert!(label("sec-drafts", cx).is_none());
    let chat = workspace.read_with(cx, |w, cx| w.drafts[0].read(cx).starting.clone().unwrap());
    let (tx, _rx) = smol::channel::bounded(1);
    let ask = ScriptAsk {
        kind: ScriptKind::Setup,
        agent: "Claude".into(),
        command: "pnpm install".into(),
        block: String::new(),
        answered: None,
    };
    chat.update(cx, |c, cx| c.ask_script(ask, tx, cx));
    assert_eq!(label("sec-needs", cx).as_deref(), Some("Waiting for you 1"));
    assert!(label("sec-drafts", cx).is_none() && label("sec-working", cx).is_none());
    assert_eq!(
        label(("draft-detail", 0usize), cx).as_deref(),
        Some("Waiting to run setup")
    );
    assert_eq!(
        words(&detail(&chat.read_with(cx, |c, _| c.model.clone()), 0)),
        "Waiting to run setup"
    );
    std::fs::write(&gate, "").unwrap();
}

mod nesting {
    use crate::sidebar::list::{Bucket, Bucket::*, NestedRow, Nesting, Rail::*, nest};

    /// The capture's sessions in open order: 0 Fix flaky ext_host tests, 1 Release notes (4
    /// children), 2 fixes section, 3 Check the fix links, 4 Familiar section, 5 extensions
    /// section, 6 Palette fuzzy ranking, 7 Theme import, 8 Updater retries, 9 Routines.
    const OPENERS: [Option<usize>; 10] = [
        None,
        None,
        Some(1),
        Some(2),
        Some(1),
        Some(1),
        None,
        None,
        None,
        None,
    ];
    const BUCKETS: [Bucket; 10] = [
        Needs, Working, Working, Active, Needs, Active, Needs, Working, Active, Active,
    ];

    fn capture() -> Nesting {
        let list: Vec<_> = (0..10).map(|ix| (ix, BUCKETS[ix])).collect();
        nest(&list, |ix| OPENERS[ix], |ix| BUCKETS[ix] == Needs)
    }

    fn shape(rows: &[NestedRow]) -> Vec<(usize, usize)> {
        rows.iter().map(|r| (r.ix, r.depth)).collect()
    }

    #[test]
    fn r06_children_nest_under_their_opener() {
        let nesting = capture();
        let working = &nesting[Working as usize];
        assert_eq!(
            shape(working),
            [(1, 0), (2, 1), (3, 2), (4, 1), (5, 1), (7, 0)]
        );
        assert_eq!(
            working.iter().map(|r| r.rails.clone()).collect::<Vec<_>>(),
            [
                vec![],
                vec![Line],
                vec![Line, End],
                vec![Line],
                vec![End],
                vec![]
            ]
        );
        assert_eq!(
            working.iter().map(|r| r.stem).collect::<Vec<_>>(),
            [true, true, false, false, false, false]
        );
        assert_eq!(working[2].opener, Some(2));
        assert_eq!(working[0].opener, None);

        let chain: Vec<_> = (0..4).map(|ix| (ix, Working)).collect();
        let deep = nest(&chain, |ix| ix.checked_sub(1), |_| false);
        assert_eq!(
            shape(&deep[Working as usize]),
            [(0, 0), (1, 1), (2, 2), (3, 3)]
        );
        assert_eq!(deep[Working as usize][3].rails, [Gap, Gap, End]);
        assert_eq!(deep[Working as usize][1].rails, [End]);
    }

    #[test]
    fn r06_siblings_in_open_order() {
        let list = [(3, Active), (0, Active), (2, Active), (1, Active)];
        let nesting = nest(&list, |ix| (ix > 0).then_some(0), |_| false);
        assert_eq!(
            shape(&nesting[Active as usize]),
            [(0, 0), (1, 1), (2, 1), (3, 1)]
        );
    }

    #[test]
    fn r06_needing_child_also_shows_in_needs_you() {
        let nesting = capture();
        let needs = &nesting[Needs as usize];
        assert_eq!(shape(needs), [(0, 0), (4, 0), (6, 0)]);
        assert_eq!(
            needs.iter().map(|r| r.again).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(needs[1].opener, Some(1));
        assert!(
            nesting[Working as usize]
                .iter()
                .any(|r| r.ix == 4 && r.depth == 1),
            "and it stays under its opener"
        );
    }

    #[test]
    fn r06_needing_family_shows_once() {
        let list = [(0, Needs), (1, Needs)];
        let nesting = nest(&list, |ix| (ix == 1).then_some(0), |_| true);
        let needs = &nesting[Needs as usize];
        assert_eq!(shape(needs), [(0, 0), (1, 1)]);
        assert!(needs.iter().all(|r| !r.again));
    }

    #[test]
    fn r06_counts_include_nested_rows() {
        let nesting = capture();
        let counts: Vec<_> = nesting.iter().map(Vec::len).collect();
        assert_eq!(counts, [3, 6, 2, 0, 0]);
    }

    #[test]
    fn r06_orphan_moves_up_keeping_its_children() {
        // Session 1 closed: 2 was opened by it and 3 by 2.
        let list = [(0, Working), (2, Active), (3, Active)];
        let opener = |ix: usize| match ix {
            2 => Some(1),
            3 => Some(2),
            _ => None,
        };
        let nesting = nest(&list, opener, |_| false);
        assert_eq!(shape(&nesting[Working as usize]), [(0, 0)]);
        assert_eq!(shape(&nesting[Active as usize]), [(2, 0), (3, 1)]);
        assert_eq!(nesting[Active as usize][1].rails, [End]);
    }

    #[test]
    fn r06_child_of_unlisted_opener_is_a_root() {
        let list = [(4, Done)];
        let nesting = nest(&list, |_| Some(99), |_| false);
        assert_eq!(shape(&nesting[Done as usize]), [(4, 0)]);
        assert_eq!(nesting[Done as usize][0].opener, None);
    }
}

#[gpui_kit::test]
fn r06_needs_you_shows_the_child_again(cx: &mut TestAppContext) {
    let (workspace, cx) = chain(cx);
    park(&workspace, 1, Lifecycle::Active, TurnState::NeedsYou, cx);
    let again = crate::sidebar::rows::AGAIN + 1;
    assert_eq!(label(("open", again), cx).as_deref(), Some("Session 1"));
    assert_eq!(section_of(again, cx), "sec-needs");
    assert_eq!(
        section_of(1, cx),
        "sec-working",
        "and still under its opener"
    );
    assert!(
        bounds_of(("row-tick", again), cx).is_none(),
        "the second row has no lines"
    );
    assert_eq!(
        bounds_of(("open-glyph", again), cx).unwrap().origin.x,
        bounds_of(("open-glyph", 0usize), cx).unwrap().origin.x,
        "at the top level"
    );
}

#[gpui_kit::test]
fn a_heading_counts_the_sessions_in_its_state(cx: &mut TestAppContext) {
    let (workspace, cx) = chain(cx);
    assert_eq!(label("sec-working", cx).as_deref(), Some("Working 3"));
    park(&workspace, 1, Lifecycle::Active, TurnState::NeedsYou, cx);
    park(&workspace, 2, Lifecycle::Active, TurnState::Idle, cx);
    assert_eq!(label("sec-working", cx).as_deref(), Some("Working 1"));
    assert_eq!(label("sec-needs", cx).as_deref(), Some("Waiting for you 1"));
    assert!(
        label("sec-active", cx).is_none(),
        "the idle grandchild nests, too"
    );
}

#[gpui_kit::test]
fn r06_snoozed_opener_keeps_its_working_child(cx: &mut TestAppContext) {
    let (workspace, cx) = with_idle(2, cx);
    opened_by(&workspace, 1, 0, cx);
    park(&workspace, 0, snoozed(100), TurnState::Idle, cx);
    park(&workspace, 1, Lifecycle::Active, TurnState::Working, cx);
    assert_eq!(label("sec-snoozed", cx).as_deref(), Some("Snoozed 1"));
    assert!(label("sec-working", cx).is_none());
    assert_eq!(section_of(1, cx), "sec-snoozed");
    assert_eq!(
        label(("open-glyph", 1usize), cx).as_deref(),
        Some("Working")
    );
}
mod r15_rows {
    use std::time::{Duration, Instant};

    use wai_agent::SubagentState::{self, Done, Failed, NeedsYou, Running, Stopped};

    use crate::chat::ChatModel;
    use crate::chat::model::{IDLE_AFTER, Subagent};
    use crate::lifecycle::Lifecycle;
    use crate::sidebar::list::{
        Bucket, Child, Entry, child_count, child_rows, chip_dot, lay_out, nest,
    };

    /// A subagent whose last event came `quiet` seconds before `now`.
    fn sub(id: &str, state: SubagentState, quiet: u64, now: Instant) -> Subagent {
        Subagent {
            id: id.into(),
            title: id.to_uppercase(),
            kind: None,
            state,
            used: None,
            started: now - Duration::from_secs(600),
            ended: None,
            turn: 1,
            said: Vec::new(),
            plan: Vec::new(),
            can_stop: false,
            last_event: now - Duration::from_secs(quiet),
        }
    }

    fn model(subs: Vec<Subagent>) -> ChatModel {
        ChatModel {
            subagents: subs,
            ..ChatModel::default()
        }
    }

    fn ids(rows: &[Child]) -> Vec<String> {
        rows.iter()
            .map(|c| match c {
                Child::Sub(id) => id.clone(),
                Child::Fold(n) => format!("fold {n}"),
            })
            .collect()
    }

    #[test]
    fn r15_rows_follow_announcement_order_active_first() {
        let now = Instant::now();
        let m = model(vec![
            sub("a", Running, 90, now),
            sub("b", Running, 5, now),
            sub("c", NeedsYou, 5, now),
            sub("d", Running, 0, now),
        ]);
        // a is idle (alone), so it follows the active b, c and d, each in announcement order.
        assert_eq!(ids(&child_rows(&m, now, false)), ["b", "c", "d", "a"]);
    }

    #[test]
    fn r15_no_rows_for_done_snoozed_or_exited() {
        let now = Instant::now();
        let settled = model(vec![
            sub("a", Done, 0, now),
            sub("b", Stopped, 0, now),
            sub("c", Failed, 0, now),
            sub("d", Running, 0, now),
        ]);
        assert_eq!(ids(&child_rows(&settled, now, false)), ["d"]);
        for lifecycle in [Lifecycle::Done, Lifecycle::Snoozed { until: 9, at: 0 }] {
            let mut m = settled.clone();
            m.lifecycle = lifecycle;
            assert!(child_rows(&m, now, true).is_empty());
            assert_eq!(child_count(&m), 0);
            assert_eq!(chip_dot(&m, now), None);
        }
    }

    #[test]
    fn r15_agent_exit_removes_the_rows() {
        let now = Instant::now();
        let mut m = model(vec![sub("a", Running, 0, now), sub("b", NeedsYou, 0, now)]);
        assert_eq!(ids(&child_rows(&m, now, false)), ["a", "b"]);
        m.on_exited(None);
        assert!(child_rows(&m, now, false).is_empty());
        assert_eq!(child_count(&m), 0);
    }

    #[test]
    fn r15_subagent_rows_come_after_each_session() {
        let now = Instant::now();
        let m = model(vec![sub("a", Running, 0, now), sub("b", Running, 0, now)]);
        let list = [(0, Bucket::Working), (1, Bucket::Working)];
        let [_, working, ..] = nest(&list, |_| None, |_| false);
        let lines = lay_out(&working, |_| child_rows(&m, now, true));
        assert_eq!(lines.len(), 6, "two sessions, each with two subagent rows");
    }

    #[test]
    fn r15_two_idle_fold_into_one_row() {
        let now = Instant::now();
        let m = model(vec![
            sub("a", Running, 61, now),
            sub("b", Running, 1, now),
            sub("c", Running, 60, now),
            sub("d", Running, 300, now),
        ]);
        assert_eq!(ids(&child_rows(&m, now, false)), ["b", "fold 3"]);
        assert_eq!(
            ids(&child_rows(&m, now, true)),
            ["b", "fold 3", "a", "c", "d"]
        );
        assert_eq!(IDLE_AFTER, Duration::from_secs(60));
    }

    #[test]
    fn r15_lone_idle_stays_a_row() {
        let now = Instant::now();
        let m = model(vec![sub("a", Running, 120, now), sub("b", Running, 0, now)]);
        assert_eq!(ids(&child_rows(&m, now, false)), ["b", "a"]);
        let only = model(vec![sub("a", Running, 120, now)]);
        assert_eq!(ids(&child_rows(&only, now, false)), ["a"]);
    }

    #[test]
    fn r15_chip_dot_shows_the_most_urgent_child() {
        let now = Instant::now();
        let both = model(vec![sub("a", Running, 0, now), sub("b", NeedsYou, 0, now)]);
        assert_eq!(chip_dot(&both, now), Some(NeedsYou));
        let running = model(vec![sub("a", Running, 0, now), sub("b", Running, 200, now)]);
        assert_eq!(chip_dot(&running, now), Some(Running));
        let idle = model(vec![
            sub("a", Running, 70, now),
            sub("b", Running, 200, now),
        ]);
        assert_eq!(chip_dot(&idle, now), None);
        assert_eq!(child_count(&idle), 2, "the chip still counts idle ones");
        assert_eq!(chip_dot(&model(Vec::new()), now), None);
    }

    #[test]
    fn r15_nested_sessions_draw_before_subagent_rows() {
        let now = Instant::now();
        // 0 opened 1 and 2; 1 opened 3.
        let list = [
            (0, Bucket::Active),
            (1, Bucket::Active),
            (2, Bucket::Active),
            (3, Bucket::Active),
        ];
        let opener = |ix| match ix {
            1 | 2 => Some(0),
            3 => Some(1),
            _ => None,
        };
        let [_, _, rows, ..] = nest(&list, opener, |_| false);
        let m = model(vec![sub("x", Running, 0, now)]);
        let lines = lay_out(&rows, |ix| match ix {
            0 => child_rows(&m, now, false),
            _ => Vec::new(),
        });
        let order: Vec<String> = lines
            .iter()
            .map(|e| match e {
                Entry::Session(r) => format!("session {}", r.ix),
                Entry::Child(parent, c, _) => {
                    format!("child {} {}", parent.ix, ids(std::slice::from_ref(c))[0])
                }
            })
            .collect();
        assert_eq!(
            order,
            [
                "session 0",
                "session 1",
                "session 3",
                "session 2",
                "child 0 x"
            ]
        );
    }

    #[test]
    fn r15_nested_stay_visible_and_count_counts_subagents_only() {
        let now = Instant::now();
        let list = [(0, Bucket::Active), (1, Bucket::Active)];
        let [_, _, rows, ..] = nest(&list, |ix| (ix == 1).then_some(0), |_| false);
        let m = model(vec![sub("x", Running, 0, now), sub("y", Running, 0, now)]);
        // Rows hidden: no subagent entry, and the nested session still draws.
        let hidden = lay_out(&rows, |_| Vec::new());
        assert_eq!(hidden.len(), 2);
        assert!(hidden.iter().all(|e| matches!(e, Entry::Session(_))));
        // The chip counts the two subagents, not the nested session.
        assert_eq!(child_count(&m), 2);
        let shown = lay_out(&rows, |ix| match ix {
            0 => child_rows(&m, now, false),
            _ => Vec::new(),
        });
        assert_eq!(shown.len(), 4);
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn r15_needs_you_subagent_adds_no_needs_you_row(cx: &mut TestAppContext) {
    use wai_agent::SubagentState::NeedsYou;
    let (_w, session, cx) = with_subagents(&[("a", NeedsYou)], cx);
    session.update(cx, |s, cx| {
        s.model.on_permission(request("Edit", true, Some("a")));
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(section_of(0, cx), "sec-needs");
    assert_eq!(label("sec-needs", cx).as_deref(), Some("Waiting for you 1"));
    assert!(label(("open-detail", crate::sidebar::rows::AGAIN), cx).is_none());
    assert!(bounds_of(open_row(crate::sidebar::rows::AGAIN), cx).is_none());
    let row = row_words(0, cx);
    assert!(row.starts_with("A wants to edit "), "{row:?}");
    assert_eq!(
        label(("sub-glyph", 0usize), cx).as_deref(),
        Some("Needs you")
    );
}
