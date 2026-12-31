//! Home, and what a pane without a session shows.

use super::projects::{folders, go, tabs};
use super::*;
use crate::workspace::Place;

fn home(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let show = |w: &mut Workspace, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<_>| {
        w.show_place(Place::Home, window, cx)
    };
    cx.update(|window, cx| workspace.update(cx, |w, cx| show(w, window, cx)));
    cx.run_until_parked();
}

/// What is written in Home starts a session of the project picked in its box, in that project's
/// tab, and Home has an empty box again.
#[gpui_kit::test]
fn home_starts_a_session_in_the_picked_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &b, cx);
    go(&workspace, &a, cx);
    home(&workspace, cx);
    assert_eq!(
        label("home-heading", cx).as_deref(),
        Some("What are we building?")
    );
    assert_eq!(
        label("home-project-pill", cx).as_deref(),
        Some("Project: a")
    );
    // The box has the caret.
    cx.simulate_input("Fix the totals");
    click("home-project-pill", cx);
    // The check of the picked one moves no name.
    let [picked, other] = ["a", "b"].map(|name| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let items = window.find_all_by_role(gpui_kit::Role::MenuItem);
            let row = items.iter().find(|i| i.label() == Some(name));
            row.expect("a project").bounds().left()
        })
    });
    assert_eq!(picked, other);
    let item = cx.update(|window, cx| {
        window.render_frame(cx);
        let items = window.find_all_by_role(gpui_kit::Role::MenuItem);
        let b = items.iter().find(|i| i.label() == Some("b"));
        b.expect("project b").bounds().center()
    });
    cx.simulate_click(item, Modifiers::none());
    assert_eq!(
        label("home-project-pill", cx).as_deref(),
        Some("Project: b")
    );
    click("home-heading", cx);
    let form = workspace.read_with(cx, |w, _| w.home.clone().unwrap().0);
    cx.update(|window, cx| form.update(cx, |d, cx| d.focus(window, cx)));
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| matches!(w.panes[..], [Pane::Session(_)]))
    });
    let session = pane_session(&workspace, 0, cx);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.place, Place::Project);
        assert_eq!(w.tabs.shown().unwrap().folder, b);
        assert_eq!(session.read(cx).cwd, b);
        assert!(w.drafts.is_empty());
    });
    session.read_with(cx, |s, _| {
        let said = |i: &ChatItem| matches!(i, ChatItem::User { text } if text == "Fix the totals");
        assert!(s.model.items.iter().any(said));
    });
    home(&workspace, cx);
    let form = workspace.read_with(cx, |w, _| w.home.clone().unwrap().0);
    assert_eq!(form.read_with(cx, |d, cx| d.text(cx)), "");
}

/// A folder that is gone keeps the message in Home and says why.
#[gpui_kit::test]
fn home_says_why_it_cannot_start(cx: &mut TestAppContext) {
    let (tmp, [a]) = folders(["a"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    home(&workspace, cx);
    cx.simulate_input("Fix");
    let gone = tmp.path().join("gone");
    let form = workspace.read_with(cx, |w, _| w.home.clone().unwrap().0);
    form.update(cx, |d, cx| d.set_folder(gone, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    let notice = label("draft-notice", cx).unwrap_or_default();
    assert!(notice.ends_with("no longer exists."), "{notice:?}");
    assert_eq!(form.read_with(cx, |d, cx| d.text(cx)), "Fix");
    assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Home);
}

/// A row for each open project says how many of its sessions wait or work, and opens its tab.
#[gpui_kit::test]
fn home_lists_the_open_projects(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    let at = |folder: &PathBuf, cx: &mut VisualTestContext| {
        let list = tabs(&workspace, cx).0;
        ("home-open", list.iter().position(|f| f == folder).unwrap())
    };
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    go(&workspace, &b, cx);
    home(&workspace, cx);
    let row = at(&a, cx);
    assert_eq!(label(row, cx).as_deref(), Some("a"));
    for (state, says) in [
        (TurnState::Working, "a, 1 working"),
        (TurnState::NeedsYou, "a, 1 waiting for you"),
    ] {
        session.update(cx, |s, cx| {
            s.model.state = state;
            cx.notify();
        });
        assert_eq!(label(row, cx).as_deref(), Some(says));
    }
    let bounds = cx.update(|window, _| window.find(row).bounds());
    assert_eq!(bounds.size, size(px(640.), px(52.)));
    // Tab reaches it from the box, and Return does what a click does.
    let opened = (1..12).any(|tabs| {
        cx.simulate_keystrokes("escape");
        home(&workspace, cx);
        cx.simulate_keystrokes(vec!["tab"; tabs].join(" ").as_str());
        cx.update(|window, cx| window.press("enter", cx));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            w.place == Place::Project && w.tabs.shown().unwrap().folder == a
        })
    });
    assert!(opened);
    assert!(drawn("pane-0", cx).is_some());
    let shown = workspace.read_with(cx, |w, _| w.tabs.shown().unwrap().folder.clone());
    assert_eq!(shown, a);
}

/// With every project closed Home shows and has the keys; its recent folders open again, and so
/// does the last project for a tool of it.
#[gpui_kit::test]
fn home_shows_with_no_project_open(cx: &mut TestAppContext) {
    let (_tmp, [a]) = folders(["a"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let close = |cx: &mut VisualTestContext| {
        for _ in 0..tabs(&workspace, cx).0.len() {
            cx.simulate_keystrokes("secondary-shift-w");
        }
        assert_eq!(tabs(&workspace, cx), (vec![], None));
        assert!(drawn("place", cx).is_some() && drawn("pane-0", cx).is_none());
        assert!(cx.debug_bounds("tools").is_none(), "no right bar");
    };
    close(cx);
    cx.simulate_input("hi");
    let form = workspace.read_with(cx, |w, _| w.home.clone().unwrap().0);
    assert_eq!(form.read_with(cx, |d, cx| d.text(cx)), "hi");
    let place = cx.update(|window, _| window.find("place-home").selected());
    assert_eq!(place, Some(true));

    // The folder the test runs in was open too.
    let is_a = |ix: &usize| {
        let row = label(("home-recent", *ix), cx).unwrap_or_default();
        row.starts_with("a, in ")
    };
    let row = (0..2usize).find(is_a).expect("a recent row");
    assert_eq!(label(("home-nav-recent", row), cx).as_deref(), Some("a"));
    click(("home-recent", row), cx);
    assert_eq!(tabs(&workspace, cx), (vec![a.clone()], Some(0)));
    assert!(drawn("pane-0", cx).is_some());
    close(cx);
    cx.simulate_keystrokes("secondary-shift-e");
    assert_eq!(tabs(&workspace, cx), (vec![a], Some(0)));
    assert!(drawn("pane-0", cx).is_some());
}

/// The states of an empty pane take the message box's place in Home; the open projects stay.
#[gpui_kit::test]
fn home_says_what_keeps_the_agent_from_starting(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    home(&workspace, cx);
    let shows = |id: &'static str, cx: &mut VisualTestContext| {
        assert!(label(("home-open", 0usize), cx).is_some());
        cx.update(|window, _| {
            let id = match id {
                "draft-composer" | "home-heading" => ElementId::from(id),
                id => (id, 0usize).into(),
            };
            window.try_find(id).is_some()
        })
    };
    assert!(shows("draft-composer", cx) && shows("home-heading", cx));
    // The first run welcomes, with the box under it.
    workspace.update(cx, |w, cx| w.start_agent(cx));
    wait_until(cx, "the agent", |cx| {
        workspace.read_with(cx, |w, cx| {
            matches!(
                w.registry.read(cx).status("fake"),
                Some(AgentStatus::Ready(_))
            )
        })
    });
    assert!(shows("open-folder", cx) && shows("draft-composer", cx));
    assert!(!shows("home-heading", cx));
    // It says where the session starts: a project is open. Its button does not compete with the box.
    assert!(!shows("new-session", cx));
    let status = |status: AgentStatus, cx: &mut VisualTestContext| {
        workspace.update(cx, |w, cx| {
            let set = |r: &mut crate::agents::AgentRegistry, cx: &mut gpui_kit::Context<_>| {
                r.set_status("fake", status, cx)
            };
            w.registry.update(cx, set)
        });
        cx.run_until_parked();
    };
    status(AgentStatus::SignedOut, cx);
    assert!(shows("empty-settings", cx) && !shows("empty-retry", cx));
    assert!(!shows("draft-composer", cx) && !shows("home-heading", cx));
    status(AgentStatus::Failed("It broke".into()), cx);
    assert!(shows("empty-settings", cx) && shows("empty-retry", cx));
}

#[gpui_kit::test]
fn home_says_the_agent_is_not_installed(cx: &mut TestAppContext) {
    let mut settings = fake_settings("");
    settings.agents.get_mut("fake").unwrap().command = "wai-no-such-program".into();
    let (workspace, cx) = open(cx, settings);
    home(&workspace, cx);
    assert!(label(("empty-install", 0usize), cx).is_some());
    assert!(label("draft-composer", cx).is_none());
}

/// Left of Home stand its rows: the places, the library's pages, the search. Folded they are 58
/// px of icons that do the same.
#[gpui_kit::test]
fn homes_rows_go_where_they_say(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    cx.simulate_resize(size(px(1512.), px(982.)));
    for folded in [false, true] {
        home(&workspace, cx);
        let width = drawn("sidebar", cx).unwrap().size.width;
        assert_eq!(width, px(if folded { 58. } else { 290. }));
        let row = cx.update(|window, _| window.find("home-nav-projects"));
        assert_eq!(row.selected(), Some(true));
        assert_eq!(row.bounds().size.height, px(if folded { 38. } else { 34. }));
        for (id, section) in [
            ("home-nav-skills", "Skills"),
            ("home-nav-agents", "Subagents"),
            ("home-nav-mcp", "MCP servers"),
            ("home-nav-plugins", "Plugins"),
            ("home-nav-hooks", "Hooks"),
            ("home-nav-instructions", "Instructions"),
        ] {
            click(id, cx);
            assert_eq!(label("settings-title", cx).as_deref(), Some(section));
            cx.simulate_keystrokes("escape");
        }
        assert!(label("home-nav-templates", cx).is_some());
        assert!(label("home-open-folder", cx).is_some());
        click("home-nav-history", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::History);
        let row = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("home-nav-history").selected()
        });
        assert_eq!(row, Some(true));
        click("home-nav-room", cx);
        assert_eq!(workspace.read_with(cx, |w, _| w.place), Place::Room);
        home(&workspace, cx);
        click(
            if folded {
                "sidebar-show"
            } else {
                "sidebar-hide"
            },
            cx,
        );
    }
}

/// The start hint shows only while no session is open; then an empty pane is blank.
#[gpui_kit::test]
fn empty_pane_hint_only_without_sessions(cx: &mut TestAppContext) {
    use crate::sidebar::tests::label;
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    assert!(label(("new-session", 0usize), cx).is_some());
    start_now(&workspace, cx);
    workspace.update(cx, |w, cx| {
        w.panes.push(Pane::Empty(None));
        cx.notify();
    });
    assert!(label(("new-session", 1usize), cx).is_none());
}

#[gpui_kit::test]
fn opens_with_one_empty_pane(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 1);
        assert!(matches!(w.panes[0], Pane::Empty(None)));
    });
}

/// With only a hidden session open, an empty pane still offers to start one.
#[cfg(unix)]
#[gpui_kit::test]
fn empty_pane_hint_ignores_hidden_sessions(cx: &mut TestAppContext) {
    use crate::sidebar::tests::label;
    let (workspace, cx, _tmp) = launch_hidden(Some("opener"), true, "", cx);
    workspace.update(cx, |w, cx| {
        assert!(w.is_hidden(&w.sessions[0]));
        w.panes = vec![Pane::Empty(None)];
        cx.notify();
    });
    assert!(label(("new-session", 0usize), cx).is_some());
}

/// An empty pane says that its agent failed, and Try again starts it; one whose own session
/// did not open offers a new one.
#[cfg(unix)]
#[gpui_kit::test]
fn try_again_starts_the_failed_agent(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let (gate, script) = (dir.path().join("ok"), dir.path().join("agent.sh"));
    let mut settings = fake_settings("");
    let agent = settings.agents.get_mut("fake").unwrap();
    let body = format!(
        "#!/bin/sh\n[ -e '{}' ] || exit 1\nexec {}\n",
        gate.display(),
        agent.command
    );
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    agent.command = wai_agent::quote(&script);
    let (workspace, cx) = open(cx, settings);
    let status = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.registry.read(cx).status("fake").cloned())
    };
    let shows = |id: (&'static str, usize), cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    };
    workspace.update(cx, |w, cx| w.start_agent(cx));
    wait_until(cx, "the failure", |cx| {
        matches!(status(cx), Some(AgentStatus::Failed(_)))
    });
    assert!(shows(("empty-retry", 0), cx) && !shows(("new-session", 0), cx));
    std::fs::write(&gate, "").unwrap();
    click(("empty-retry", 0usize), cx);
    wait_until(cx, "the agent", |cx| {
        matches!(status(cx), Some(AgentStatus::Ready(_)))
    });
    workspace.update(cx, |w, cx| {
        w.panes[0] = Pane::Empty(Some("It did not load".into()));
        cx.notify();
    });
    assert!(!shows(("empty-retry", 0), cx) && shows(("new-session", 0), cx));
}
