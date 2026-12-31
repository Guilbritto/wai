//! Tests of the menus several places open: by the mouse and by the keyboard.

use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
use wai_settings::{Processing, Template, ThemeChoice};

use super::sessions;
use crate::chat::{ChatItem, ChatSession, TurnState};
use crate::lifecycle::Lifecycle;
use crate::settings_view::Section;
use crate::sidebar::tests::{label, with_sessions};
use crate::tools::{Form, Tool};
use crate::workspace::tests::{
    click, fake_live, fake_settings, live, menu_rows, open, start_now, start_unwaited, wait_until,
};
use crate::workspace::{Place, Workspace};

fn wide(cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(1512.), px(982.)));
    cx.run_until_parked();
}

/// The names of the open menu's rows, without the separators and the headings.
fn names(cx: &mut VisualTestContext) -> Vec<String> {
    let rows = menu_rows(cx).into_iter().map(|(name, _)| name);
    rows.filter(|name| !name.is_empty()).collect()
}

/// The rows of the open menu that are off.
fn off(cx: &mut VisualTestContext) -> Vec<String> {
    let rows = menu_rows(cx).into_iter();
    rows.filter(|(name, off)| *off && !name.is_empty())
        .map(|(name, _)| name)
        .collect()
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Opens `button`'s menu and picks its row `name` with the arrows and Return.
fn walk_to(button: &'static str, name: &str, cx: &mut VisualTestContext) {
    click(button, cx);
    let rows = menu_rows(cx).into_iter();
    // The arrows pass over what cannot be picked.
    let ix = rows
        .filter(|(row, off)| !row.is_empty() && !off)
        .position(|(row, _)| row == name)
        .unwrap_or_else(|| panic!("no {name}"));
    for _ in 0..=ix {
        keys("down", cx);
    }
    keys("enter", cx);
}

fn section(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Section> {
    workspace.read_with(cx, |w, cx| Some(w.settings_view()?.read(cx).section()))
}

fn session(
    workspace: &Entity<Workspace>,
    ix: usize,
    cx: &mut VisualTestContext,
) -> Entity<ChatSession> {
    workspace.read_with(cx, |w, _| w.sessions[ix].clone())
}

/// `n` idle sessions of one project.
fn idle(n: usize, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = with_sessions(n, cx);
    wait_until(cx, "the resumes to end", |cx| {
        workspace.read_with(cx, |w, cx| {
            let ready = |s: &Entity<ChatSession>| {
                s.read(cx).model.state == TurnState::Idle && !s.read(cx).is_loading()
            };
            w.sessions.len() == n && w.sessions.iter().all(ready)
        })
    });
    wide(cx);
    (workspace, cx)
}

/// What `session` was told: `(sent, queued)`.
fn told(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> (bool, bool) {
    session.read_with(cx, |s, _| {
        let hi = ChatItem::User {
            text: "Pull main".into(),
        };
        let queued = s.queued_texts() == ["Pull main"];
        (s.model.items.contains(&hi), queued)
    })
}

/// Sent where no turn runs, queued where one does, and to no other: the dialog says how many.
#[gpui_kit::test]
fn a_message_to_all_reaches_who_can_take_it(cx: &mut TestAppContext) {
    let (workspace, cx) = idle(10, cx);
    let all: Vec<_> = (0..10).map(|ix| session(&workspace, ix, cx)).collect();
    let snoozed = Lifecycle::Snoozed {
        until: i64::MAX,
        at: 0,
    };
    let turn = |ix: usize, state: TurnState, in_turn: bool, cx: &mut VisualTestContext| {
        all[ix].update(cx, |s, _| {
            s.model.state = state;
            s.model.in_turn = in_turn;
        });
    };
    // 0 is idle.
    turn(1, TurnState::Working, true, cx);
    turn(2, TurnState::NeedsYou, true, cx);
    turn(3, TurnState::Error("it broke".into()), false, cx);
    all[4].update(cx, |s, cx| s.set_lifecycle(snoozed, cx));
    all[5].update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    all[6].update(cx, |s, _| s.set_loading(true));
    // Any program stands for the shell: Claude never runs here.
    all[7].update(cx, |s, cx| {
        s.open_terminal(Some("/bin/cat".into()), true, cx)
    });
    all[8].update(cx, |s, _| s.unloaded = true);
    all[9].update(cx, |s, _| s.id.clear()); // still starting

    click("sidebar-more", cx);
    click("Message all sessions…", cx);
    let goes = label("message-goes", cx).expect("the dialog");
    assert!(goes.starts_with("Goes to 4 sessions of "), "{goes}");
    let send_off = cx.update(|window, _| window.find("message-send").disabled());
    assert_eq!(send_off, Some(true), "nothing to send yet");
    keys("enter", cx);
    assert!(label("message-goes", cx).is_some());

    cx.simulate_input("Pull main");
    // One ends while the message is written.
    all[2].update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    keys("enter", cx);
    assert!(label("message-goes", cx).is_none());
    assert_eq!(told(&all[0], cx), (true, false), "idle");
    assert_eq!(told(&all[1], cx), (false, true), "working");
    for ix in [2, 3, 4, 5, 6, 7, 9] {
        assert_eq!(told(&all[ix], cx), (false, false), "{ix}");
    }
    wait_until(cx, "the unloaded one to load and take it", |cx| {
        told(&all[8], cx).0
    });
    all[7].update(cx, |s, cx| s.take_terminal(cx));
}

/// One that waits on the user keeps the message for after.
#[gpui_kit::test]
fn a_message_to_all_waits_behind_a_question(cx: &mut TestAppContext) {
    let (workspace, cx) = idle(1, cx);
    let only = session(&workspace, 0, cx);
    only.update(cx, |s, _| {
        s.model.state = TurnState::NeedsYou;
        s.model.in_turn = true;
    });
    click("sidebar-more", cx);
    click("Message all sessions…", cx);
    let goes = label("message-goes", cx).expect("the dialog");
    assert!(goes.starts_with("Goes to 1 session of "), "{goes}");
    cx.simulate_input("Pull main");
    click("message-send", cx);
    assert_eq!(told(&only, cx), (false, true));
}

/// Neither Escape nor Cancel sends.
#[gpui_kit::test]
fn a_message_to_all_can_be_given_up(cx: &mut TestAppContext) {
    let (workspace, cx) = idle(1, cx);
    let only = session(&workspace, 0, cx);
    for cancel in [true, false] {
        click("sidebar-more", cx);
        click("Message all sessions…", cx);
        cx.simulate_input("Pull main");
        match cancel {
            true => click("message-cancel", cx),
            false => keys("escape", cx),
        }
        assert!(label("message-goes", cx).is_none());
        assert_eq!(told(&only, cx), (false, false));
    }
}

/// What there is nobody for is off.
#[gpui_kit::test]
fn the_projects_menu_offers_what_there_is(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    wide(cx);
    click("sidebar-more", cx);
    assert_eq!(
        names(cx),
        [
            "New group",
            "New work area",
            "Collapse all",
            "Message all sessions…",
            "Stop all…",
            "Archive the ended ones…",
            "See in the Room",
            "Settings of this project",
            "Fold the list",
            "Rows: Detailed",
        ]
    );
    assert_eq!(
        off(cx),
        [
            "Message all sessions…",
            "Stop all…",
            "Archive the ended ones…"
        ]
    );
    keys("escape", cx);
    assert!(names(cx).is_empty());
    // Nobody left when it is picked: nothing opens.
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.ask_message(window, cx)));
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn stop_all_asks_and_stops_the_busy(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings("--ask-permission"));
    wide(cx);
    let busy: Vec<_> = (0..2).map(|_| start_now(&workspace, cx)).collect();
    let rests = start_now(&workspace, cx);
    for s in &busy {
        assert!(s.update(cx, |s, cx| s.send_settled("go", cx)));
    }
    wait_until(cx, "the questions", |cx| {
        let asks = |s: &ChatSession| s.model.state == TurnState::NeedsYou;
        busy.iter().all(|s| s.read_with(cx, |s, _| asks(s)))
    });
    walk_to("sidebar-more", "Stop all…", cx);
    let title = label("confirm-heading", cx);
    assert_eq!(title.as_deref(), Some("Stop 2 sessions?"));
    click("cancel", cx);
    assert!(busy.iter().all(|s| s.read_with(cx, |s, _| s.busy())));

    click("sidebar-more", cx);
    click("Stop all…", cx);
    click("confirm", cx);
    wait_until(cx, "the turns to end", |cx| {
        busy.iter().all(|s| s.read_with(cx, |s, _| !s.busy()))
    });
    assert_eq!(
        rests.read_with(cx, |s, _| s.model.state.clone()),
        TurnState::Idle
    );
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 3);
}

/// Those marked as done leave; one that woke while the question was open stays.
#[gpui_kit::test]
fn archive_the_ended_asks_and_leaves_the_others(cx: &mut TestAppContext) {
    let (workspace, cx) = idle(4, cx);
    let all: Vec<_> = (0..4).map(|ix| session(&workspace, ix, cx)).collect();
    for s in &all[..3] {
        s.update(cx, |s, cx| s.set_lifecycle(Lifecycle::Done, cx));
    }
    click("sidebar-more", cx);
    click("Archive the ended ones…", cx);
    let title = label("confirm-heading", cx);
    assert_eq!(title.as_deref(), Some("Archive 3 sessions?"));
    assert_eq!(workspace.read_with(cx, |w, _| w.sessions.len()), 4);
    all[1].update(cx, |s, cx| s.set_lifecycle(Lifecycle::Active, cx));
    click("confirm", cx);
    let left = workspace.read_with(cx, |w, _| w.sessions.clone());
    assert_eq!(left, [all[1].clone(), all[3].clone()]);
}

#[gpui_kit::test]
fn the_projects_menu_works_from_the_keyboard(cx: &mut TestAppContext) {
    let (workspace, cx) = idle(1, cx);
    walk_to("sidebar-more", "New group", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.groups.len()), 1);
    keys("enter", cx);
    walk_to("sidebar-more", "New work area", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.work_areas.len()), 1);
    keys("enter", cx);

    workspace.update(cx, |w, _| {
        w.groups[0].collapsed = false;
        w.work_areas[0].collapsed = false;
    });
    walk_to("sidebar-more", "Collapse all", cx);
    assert!(workspace.read_with(cx, |w, _| {
        w.groups[0].collapsed && w.work_areas[0].collapsed
    }));

    // Rows applies and stays under the keys, as in Interface.
    walk_to("sidebar-more", "Rows: Detailed", cx);
    assert!(workspace.read_with(cx, |w, _| w.compact_rows));
    assert_eq!(names(cx).pop().as_deref(), Some("Rows: Compact"));
    keys("enter", cx);
    assert!(workspace.read_with(cx, |w, _| !w.compact_rows));
    keys("escape", cx);
    assert!(names(cx).is_empty());

    walk_to("sidebar-more", "Fold the list", cx);
    assert!(workspace.read_with(cx, |w, _| w.list_folded));
    keys("secondary-b", cx);
    assert!(workspace.read_with(cx, |w, _| !w.list_folded));

    walk_to("sidebar-more", "See in the Room", cx);
    assert!(workspace.read_with(cx, |w, _| w.place == Place::Room));
    click("place-room", cx);
    walk_to("sidebar-more", "Settings of this project", cx);
    assert_eq!(section(&workspace, cx), Some(Section::Worktrees));
}

fn template(name: &str, prompt: &str) -> Template {
    Template {
        name: name.into(),
        agent: None,
        prompt: prompt.into(),
    }
}

/// The words in the prompt box of the page in the focused pane, and whether it starts in a new
/// worktree.
fn page(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (String, bool) {
    workspace.read_with(cx, |w, cx| {
        let draft = w.panes[w.focused_pane].draft().expect("a new session");
        (draft.read(cx).text(cx), draft.read(cx).worktree)
    })
}

#[gpui_kit::test]
fn the_new_session_menu_starts_each_way(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // git is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    wide(cx);
    click("sidebar-templates", cx);
    let bare = [
        "Resume a session",
        "New session in a worktree",
        "Manage templates",
    ];
    assert_eq!(names(cx), bare);
    assert!(label("Templates", cx).is_none(), "a heading over nothing");
    keys("escape", cx);

    let long = "Read the diff\nand say what is wrong. ".repeat(8);
    let two = vec![template("Review", &long), template("Tests", "Write tests")];
    workspace.update(cx, |w, _| w.templates = two);
    click("sidebar-templates", cx);
    assert!(label("Templates", cx).is_some());
    assert_eq!(names(cx)[2..4], ["Review", "Tests"]);
    let ends = |id: gpui_kit::ElementId, cx: &mut VisualTestContext| {
        cx.update(|window, _| window.find(id).bounds())
    };
    let (row, other) = (
        ends(("template", 0usize).into(), cx),
        ends("Manage templates".into(), cx),
    );
    assert!(row.right() <= other.left() + px(300.), "{row:?} {other:?}");
    click(("template", 0usize), cx);
    assert_eq!(page(&workspace, cx).0, long.trim_end());
    walk_to("sidebar-templates", "Tests", cx);
    assert_eq!(page(&workspace, cx).0, "Write tests");

    walk_to("sidebar-templates", "Resume a session", cx);
    assert!(workspace.read_with(cx, |w, _| w.place == Place::History));
}

/// The page opens with New worktree chosen, in a repository; elsewhere there is none to choose.
#[gpui_kit::test]
fn a_new_session_in_a_worktree(cx: &mut TestAppContext) {
    use crate::git::tests::repo_with;
    cx.executor().allow_parking(); // git is a real process
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with(&tmp.path().join("repo"), &[]);
    let plain = tmp.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let (workspace, cx, _dir) = fake_live(cx, "");
    wide(cx);
    for (folder, can) in [(repo, true), (plain, false)] {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder, window, cx)));
        cx.run_until_parked(); // the tab takes the focus last
        walk_to("sidebar-templates", "New session in a worktree", cx);
        wait_until(cx, "the repository", |cx| {
            workspace.read_with(cx, |w, cx| {
                (w.panes[w.focused_pane].draft()).is_some_and(|d| !d.read(cx).reading)
            })
        });
        assert_eq!(page(&workspace, cx).1, can);
    }
    // The watcher goes before its folder.
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
    });
}

/// The user's file opens in the editor, and one they wrote is not touched.
#[gpui_kit::test]
fn manage_templates_opens_the_users_file(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the file is read off the main thread
    let (workspace, cx) = open(cx, fake_settings(""));
    wide(cx);
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("config");
    workspace.update(cx, |w, _| w.user_dir = dir.clone());
    let file = dir.join("templates.toml");
    walk_to("sidebar-templates", "Manage templates", cx);
    let example = std::fs::read_to_string(&file).unwrap();
    assert!(example.lines().all(|line| line.starts_with("# ")));
    let example = example.replace("# ", "");
    assert!(toml::from_str::<toml::Table>(&example).is_ok(), "{example}");
    wait_until(cx, "the editor", |cx| {
        workspace.read_with(cx, |w, _| {
            (w.panes.iter()).any(|p| matches!(p, crate::workspace::Pane::Editor(_)))
        })
    });
    // What is saved is in the menus at once.
    std::fs::write(&file, "[[template]]\nname = \"Mine\"\n").unwrap();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.templates_saved(&dir.join("settings.toml"), window, cx);
            assert!(w.templates.is_empty());
            w.templates_saved(&file, window, cx);
            assert_eq!(w.templates[0].name, "Mine");
        })
    });
    std::fs::write(&file, "mine").unwrap();
    walk_to("sidebar-templates", "Manage templates", cx);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
}

#[gpui_kit::test]
fn the_account_menu_opens_what_it_says(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    wide(cx);
    click("topbar-account", cx);
    assert_eq!(
        names(cx),
        [
            "Sign in",
            "Settings",
            "Keyboard shortcuts",
            "User guide",
            "Release notes",
            "Check for updates",
        ]
    );
    let version = format!("wai {}", crate::bars::version());
    assert!(label(version, cx).is_some());
    keys("escape", cx);

    walk_to("topbar-account", "Sign in", cx);
    assert_eq!(section(&workspace, cx), Some(Section::Account));
    walk_to("topbar-account", "Settings", cx);
    assert_eq!(section(&workspace, cx), Some(Section::Ai));
    for (name, ends) in [
        (
            "Keyboard shortcuts",
            "/docs/user-guide.md#keyboard-shortcuts",
        ),
        ("User guide", "/docs/user-guide.md"),
        ("Release notes", "/releases"),
    ] {
        walk_to("topbar-account", name, cx);
        let url = cx.opened_url().unwrap_or_default();
        assert!(url.ends_with(ends), "{name}: {url}");
    }

    let login = wai_account::store::Stored {
        session: "s".into(),
        github_token: "t".into(),
        key: [7; 32],
        login: "octocat".into(),
        avatar_url: String::new(),
    };
    workspace.update(cx, |w, cx| {
        w.account.update(cx, |a, cx| a.signed_in_as(login, cx))
    });
    click("topbar-account", cx);
    assert_eq!(names(cx)[0], "Signed in as octocat");
}

fn look(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (ThemeChoice, Processing) {
    workspace.read_with(cx, |w, _| {
        (w.settings.theme.mode, w.settings.conversation.processing)
    })
}

/// Waits for the settings on disk to come back as `mode` and `steps`.
fn looks(
    workspace: &Entity<Workspace>,
    mode: ThemeChoice,
    steps: Processing,
    cx: &mut VisualTestContext,
) {
    wait_until(cx, "the look", |cx| look(workspace, cx) == (mode, steps));
}

/// A click on a side applies it, and the menu stays with the keys.
#[gpui_kit::test]
fn interface_applies_at_once_and_stays(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = live(cx, Default::default(), None);
    let steps = look(&workspace, cx).1;
    click("bottombar-interface", cx);
    let stays = |cx: &mut VisualTestContext| {
        assert!(names(cx).len() > 6, "the menu closed");
    };
    for (side, mode) in [
        ("look-dark", ThemeChoice::Dark),
        ("look-light", ThemeChoice::Light),
    ] {
        click(side, cx);
        stays(cx);
        looks(&workspace, mode, steps, cx);
        let dark = cx.update(|_, cx| cx.theme().is_dark());
        assert_eq!(dark, mode == ThemeChoice::Dark);
        stays(cx);
    }
    click("look-compact", cx);
    assert!(workspace.read_with(cx, |w, _| w.compact_rows));
    click("look-folded", cx);
    stays(cx);
    assert!(workspace.read_with(cx, |w, _| w.list_folded));
    click("look-open", cx);
    assert!(workspace.read_with(cx, |w, _| !w.list_folded));
    click("look-hidden", cx);
    looks(&workspace, ThemeChoice::Light, Processing::Hidden, cx);
    let said = names(cx).into_iter().find(|n| n.starts_with("Steps"));
    assert_eq!(said.as_deref(), Some("Steps: Hidden"));

    // It has the keys still.
    keys("escape", cx);
    assert!(names(cx).is_empty());
}

/// Return on a row takes its next side; the row stays the current one.
#[gpui_kit::test]
fn interface_works_from_the_keyboard(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = live(cx, Default::default(), None);
    let steps = look(&workspace, cx).1;
    let modes = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];
    let mut at = (modes.iter())
        .position(|m| *m == look(&workspace, cx).0)
        .unwrap();
    click("bottombar-interface", cx);
    keys("down", cx);
    for _ in 0..3 {
        keys("enter", cx);
        at = (at + 1) % 3;
        looks(&workspace, modes[at], steps, cx);
    }
    keys("down enter", cx);
    assert!(workspace.read_with(cx, |w, _| w.compact_rows));
    keys("down enter", cx);
    assert!(workspace.read_with(cx, |w, _| w.list_folded));
    keys("down down enter", cx);
    wait_until(cx, "other steps", |cx| look(&workspace, cx).1 != steps);

    // After All appearance settings come the themes: to the last of the catalogue.
    let themes = names(cx).len() - 6;
    for _ in 0..=themes {
        keys("down", cx);
    }
    keys("enter", cx);
    let picked = names(cx).pop().unwrap();
    wait_until(cx, "the theme", |cx| {
        cx.update(|_, cx| *cx.theme().theme_name() == picked)
    });
    keys("escape", cx);
    assert!(names(cx).is_empty());
}

/// The Interface button closes the menu it opened.
#[gpui_kit::test]
fn a_second_click_on_interface_closes_its_menu(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fake_settings(""));
    click("bottombar-interface", cx);
    assert!(!names(cx).is_empty());
    click("bottombar-interface", cx);
    assert!(names(cx).is_empty());
    click("bottombar-interface", cx);
    assert!(!names(cx).is_empty());
}

/// So does the project's "…".
#[gpui_kit::test]
fn a_second_click_on_the_projects_button_closes_its_menu(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fake_settings(""));
    wide(cx);
    for open in [true, false, true] {
        click("sidebar-more", cx);
        assert_eq!(!names(cx).is_empty(), open);
    }
}

/// All tools go to one side, those open now too; when they differ no side is on.
#[gpui_kit::test]
fn interface_puts_every_tool_on_a_side(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    wide(cx);
    start_now(&workspace, cx);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.open_tool(Tool::Summary, window, cx));
    });
    let form = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.tool_form(Tool::Summary, cx))
    };
    let side = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.tools_side());
    click("bottombar-interface", cx);
    click("look-beside", cx);
    assert_eq!((form(cx), side(cx)), (Some(Form::Beside), Some(1)));
    click("look-over", cx);
    assert_eq!((form(cx), side(cx)), (Some(Form::Over), Some(0)));
    workspace.update(cx, |w, _| w.beside.insert("wai.agents-toggle".into(), true));
    assert_eq!(side(cx), None);
}

/// None leaves the smallest window: what does not fit scrolls.
#[gpui_kit::test]
fn every_menu_fits_a_small_window(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, fake_settings(""));
    wide(cx);
    let many = (0..40).map(|ix| template(&format!("T{ix}"), "Write tests"));
    workspace.update(cx, |w, _| w.templates = many.collect());
    let small = size(px(760.), px(640.));
    cx.simulate_resize(small);
    cx.run_until_parked();
    for button in [
        "sidebar-more",
        "sidebar-templates",
        "topbar-account",
        "bottombar-interface",
    ] {
        click(button, cx);
        // Off the menu, which covers its button where it is as tall as the window: the keys start
        // from the row under the pointer.
        let clear = gpui_kit::point(px(400.), px(4.));
        cx.simulate_mouse_move(clear, None, gpui_kit::Modifiers::none());
        let first = names(cx)[0].clone();
        // The first row shows, and so does the last once the keys are on it.
        let id = match button {
            "bottombar-interface" => "Mode".into(),
            _ => first,
        };
        let seen = |id: String, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(gpui_kit::SharedString::from(id)).bounds()
            })
        };
        let row = seen(id, cx);
        assert!(
            row.left() >= px(0.) && row.top() >= px(0.) && row.right() <= small.width,
            "{button}: {row:?}"
        );
        assert!(row.bottom() <= small.height, "{button}: {row:?}");
        keys("up", cx);
        let last = match button {
            "sidebar-more" => "Rows",
            "sidebar-templates" => "Manage templates",
            "topbar-account" => "Check for updates",
            _ => "",
        };
        if !last.is_empty() {
            let row = seen(last.into(), cx);
            assert!(row.bottom() <= small.height, "{button}: {row:?}");
        }
        keys("escape", cx);
    }
}

#[test]
fn one_session_or_many() {
    assert_eq!(sessions(1), "1 session");
    assert_eq!(sessions(2), "2 sessions");
}

/// A session that is being made is told nothing and is not counted.
#[gpui_kit::test]
fn a_session_being_made_gets_no_message(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let tmp = tempfile::tempdir().unwrap();
    let (settings, gate) = crate::workspace::tests::gated("", tmp.path());
    let (workspace, cx) = open(cx, settings);
    wide(cx);
    start_unwaited(&workspace, cx);
    cx.run_until_parked();
    click("sidebar-more", cx);
    assert!(off(cx).contains(&"Message all sessions…".to_string()));
    std::fs::write(gate, "").unwrap();
}
