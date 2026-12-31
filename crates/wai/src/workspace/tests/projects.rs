//! Opening, following, watching and leaving a project.

use super::*;

#[gpui_kit::test]
fn templates_reload_on_project_switch(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // each project's watcher reports from a real thread
    let (workspace, cx) = open(cx, fake_settings(""));
    let (a, b, c) = (tmp_project("a"), tmp_project("b"), tmp_project("c"));
    let toml = |p: &PathBuf, body: &str| {
        std::fs::create_dir_all(p.join(".wai")).unwrap();
        std::fs::write(p.join(".wai/templates.toml"), body).unwrap();
    };
    toml(&a, "[[template]]\nname = \"alpha\"\n");
    toml(
        &b,
        "[[template]]\nname = \"beta\"\n[[template]]\nname = \"gamma\"\n",
    );
    toml(&c, "[[template]]\nprompt = 3\n");
    let names = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            w.templates
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        })
    };
    let switch = |p: &PathBuf, cx: &mut VisualTestContext| {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(p.clone(), window, cx)));
        cx.run_until_parked();
    };
    switch(&a, cx);
    assert_eq!(names(cx), ["alpha"]);
    switch(&b, cx);
    assert_eq!(names(cx), ["beta", "gamma"]);
    switch(&c, cx);
    assert!(names(cx).is_empty(), "the malformed file adds nothing");
    // The test window is never dropped: stop the project's watcher before its folder goes,
    // or its event lands on the test scheduler from the watcher's thread.
    switch(&PathBuf::from("/nonexistent"), cx);
    for p in [a, b, c] {
        std::fs::remove_dir_all(p).ok();
    }
}

#[gpui_kit::test]
fn history_filters_by_project(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(25));

    // The project is the sessions' folder.
    load_history(&workspace, 25, cx);

    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
    });
    assert_eq!(history_rows(&workspace, cx), 0);

    click("place-history", cx);
    cx.update(|window, cx| window.click("all-projects", cx));
    assert_eq!(history_rows(&workspace, cx), 25);
}

#[gpui_kit::test]
fn project_switch_reloads_settings(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = live(cx, Settings::default(), None);
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".wai")).unwrap();
    std::fs::write(
        project.path().join(".wai/settings.toml"),
        "theme = \"light\"\n",
    )
    .unwrap();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.set_project(project.path().to_path_buf(), window, cx)
        })
    });
    cx.run_until_parked();
    assert!(cx.update(|_, cx| !cx.theme().is_dark()));
}

/// The footer's restart for an update asks like a quit does.
#[gpui_kit::test]
fn the_footers_restart_asks_while_a_session_works(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    let session = start_now(&workspace, cx);
    let missing = staged(Path::new("/nonexistent/wai.zip"), "00");
    workspace.update(cx, |w, cx| w.set_update(missing.clone(), cx));
    work(&session, cx);
    click("bottombar-version", cx);
    assert!(asked(cx));
    click("cancel", cx);
    assert_eq!(workspace.read_with(cx, |w, _| w.update.clone()), missing);
}

#[gpui_kit::test]
fn quit_asks_while_a_session_works(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    let session = start_now(&workspace, cx);

    cx.simulate_keystrokes("secondary-q");
    assert!(!asked(cx), "an idle session does not stop a quit");

    work(&session, cx);
    cx.simulate_keystrokes("secondary-q");
    assert!(asked(cx));
    cx.update(|window, _| window.find_by_label("1 session is still working"));
    click("cancel", cx);
    assert!(!asked(cx));
    assert_eq!(
        session.read_with(cx, |s, _| s.status().clone()),
        TurnState::Working
    );
}

fn leave_update(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.leave(crate::workspace::Leave::Update, window, cx)
        });
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn restart_asks_while_a_session_works(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    let session = start_now(&workspace, cx);
    work(&session, cx);
    let ready = staged(Path::new("/nonexistent/wai.zip"), "00");
    workspace.update(cx, |w, _| w.update = ready.clone());

    leave_update(&workspace, cx);
    assert!(asked(cx));
    cx.update(|window, _| window.find_by_label("1 session is still working"));
    click("cancel", cx);
    assert!(!asked(cx));
    assert_eq!(workspace.read_with(cx, |w, _| w.update.clone()), ready);
    assert!(!cx.cx.update(|app| app.windows().is_empty()));
    assert_eq!(
        session.read_with(cx, |s, _| s.status().clone()),
        TurnState::Working
    );
}

#[gpui_kit::test]
fn restart_asks_about_unsaved_edits(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "a").unwrap();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(path, None, window, cx)));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |w, cx| {
        let Some(Pane::Editor(editor)) = w.panes.iter().find(|p| matches!(p, Pane::Editor(_)))
        else {
            panic!("an editor pane")
        };
        editor.read(cx).tabs[0].clone()
    });
    tab.update(cx, |t, _| t.dirty = true);

    leave_update(&workspace, cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(
        !asked(cx),
        "the unsaved-edits dialog comes first, not the busy one"
    );
    click("cancel", cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn closing_the_window_asks_while_a_session_works(cx: &mut TestAppContext) {
    let (workspace, cx) = working(cx);
    let session = start_now(&workspace, cx);
    work(&session, cx);

    assert!(!cx.simulate_close());
    assert!(asked(cx));
    click("cancel", cx);
    assert!(!cx.cx.update(|app| app.windows().is_empty()));

    assert!(!cx.simulate_close());
    click("confirm", cx);
    assert!(cx.cx.update(|app| app.windows().is_empty()));
}

/// The workspace follows the focused session's folder: moving to a session elsewhere makes the
/// window work there. The tab's files stay open, and the focus stays put.
#[gpui_kit::test]
fn workspace_follows_the_focused_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for (row, side) in rows.iter().zip([false, true]) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
    }
    let project = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.project.clone());
    let here = project(cx);
    let there = canonical(&tmp_project("follow"));
    let elsewhere = pane_session(&workspace, 0, cx);
    elsewhere.update(cx, |s, _| s.cwd = there.clone());
    let file = there.join("a.txt");
    std::fs::write(&file, "a").unwrap();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(file, None, window, cx)));
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert!(matches!(w.panes[2], Pane::Editor(_)));
        assert_eq!(w.focused_pane, 2);
    });

    // A session in this project changes nothing.
    let pane = cx.debug_bounds("pane-1").expect("pane drawn");
    cx.simulate_click(pane.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(project(cx), here);
    workspace.read_with(cx, |w, _| assert_eq!(w.focused_pane, 1));

    let pane = cx.debug_bounds("pane-0").expect("pane drawn");
    cx.simulate_click(pane.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(project(cx), there);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes[w.focused_pane].session(), Some(&elsewhere));
        assert!(matches!(w.panes[2], Pane::Editor(_)), "the files stay");
        assert_eq!(w.tabs.list.len(), 1, "it shows where it was asked for");
    });

    cx.simulate_keystrokes("secondary-alt-right");
    assert_eq!(project(cx), here);

    // Stop the project's watcher before its folder goes (see templates_reload_on_project_switch).
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.set_project("/nonexistent".into(), window, cx))
    });
    std::fs::remove_dir_all(there).ok();
}

/// Closing a pane follows the session that takes the focus, as the pane-hide branch intends.
#[gpui_kit::test]
fn closing_a_pane_follows_its_neighbour(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    let rows = load_history(&workspace, 2, cx);
    for (row, side) in rows.iter().zip([false, true]) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, side, window, cx)));
    }
    let here = workspace.read_with(cx, |w, _| w.project.clone());
    let there = canonical(&tmp_project("close-follow"));
    let elsewhere = pane_session(&workspace, 0, cx);
    elsewhere.update(cx, |s, _| s.cwd = there.clone());
    workspace.read_with(cx, |w, _| assert_eq!(w.focused_pane, 1));

    cx.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 1, "the pane went");
        assert_eq!(w.panes[0].session(), Some(&elsewhere));
        assert_eq!(w.project, there);
    });

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(here, window, cx)));
    std::fs::remove_dir_all(there).ok();
}

#[test]
fn a_switched_branch_moves_a_head() {
    let moves = |path: &str| {
        crate::workspace::projects::moves_head(&[wai_project::FsChange::Changed(vec![path.into()])])
    };
    for path in [
        "/p/.git/HEAD",
        "/p/.git/worktrees/a/HEAD",
        "/p/.git/modules/libs/b/HEAD",
    ] {
        assert!(moves(path), "{path}");
    }
    for path in [
        "/p/.git/logs/HEAD",
        "/p/.git/worktrees/a/logs/HEAD",
        "/p/.git/refs/remotes/origin/HEAD",
        "/p/.git/ORIG_HEAD",
        "/p/.git/index",
        "/p/HEAD",
    ] {
        assert!(!moves(path), "{path}");
    }
    assert!(crate::workspace::projects::moves_head(&[
        wai_project::FsChange::Rescan
    ]));
}

/// A draft that starts on the folder's branch names the one switched to in a terminal; one that
/// starts a worktree keeps what it was given.
#[gpui_kit::test]
fn a_draft_names_a_branch_switched_outside(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let root = crate::git::tests::repo_with(&tmp.path().join("r"), &[]);
    cx.executor().allow_parking();
    let (workspace, cx, _user) = fake_live(cx, "");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(root.clone(), window, cx)));
    cx.simulate_keystrokes("secondary-n secondary-n");
    let drafts = workspace.read_with(cx, |w, _| w.drafts.clone());
    let [plain, tree] = &drafts[..] else {
        panic!("two drafts: {}", drafts.len());
    };
    let current = |draft: &Entity<crate::chat::DraftView>, cx: &mut VisualTestContext| {
        draft.read_with(cx, |d, _| d.repo.as_ref().and_then(|r| r.current.clone()))
    };
    wait_until(cx, "the repository", |cx| {
        [plain, tree].map(|d| current(d, cx)) == [Some("main".into()), Some("main".into())]
    });
    tree.update(cx, |d, cx| d.set_worktree(true, cx));
    crate::git::tests::git(&root, &["checkout", "-b", "other"]);
    disk_event(&workspace, vec![root.join(".git/HEAD")], cx);
    wait_until(cx, "the new branch", |cx| {
        current(plain, cx).as_deref() == Some("other")
    });
    assert_eq!(current(tree, cx).as_deref(), Some("main"));
    assert_eq!(
        tree.read_with(cx, |d, _| d.branch.clone()).as_deref(),
        Some("main")
    );
}

/// The repository with worktrees a, b (dirty) and c, its project file holding `config`, and
/// a fake `gh` that answers `merged`; the workspace has just started watching it.
#[cfg(unix)]
fn cleaning<'a>(
    cx: &'a mut TestAppContext,
    config: &str,
    merged: &[&str],
    tmp: &Path,
) -> (Entity<Workspace>, &'a mut VisualTestContext, PathBuf) {
    let repo = crate::worktrees::tests::repo_with_worktrees(tmp);
    std::fs::create_dir_all(repo.join(".wai")).unwrap();
    std::fs::write(repo.join(".wai/settings.toml"), config).unwrap();
    let gh = crate::pr::tests::fake_gh(tmp);
    merged_now(tmp, merged);
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, Settings::default());
    workspace.update_in(cx, |w, window, cx| {
        w.project = repo.clone();
        w.gh = Some(gh);
        w.watch_project(window, cx);
    });
    (workspace, cx, repo)
}

/// The pull requests the fake `gh` says are merged.
#[cfg(unix)]
fn merged_now(tmp: &Path, branches: &[&str]) {
    let json = crate::worktrees::tests::merged_json(branches);
    crate::pr::tests::answer(tmp, "api", &json, "", 0);
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_cleanup_runs_at_launch_and_every_hour(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let config = "[worktree]\nremove_merged_after_days = 0\n";
    let (_w, cx, repo) = cleaning(cx, config, &["wai/c"], tmp.path());
    wait_until(cx, "the launch cleanup", |_| {
        !repo.join(".worktrees/c").exists()
    });
    // A pull request merged after launch waits for the next hour.
    merged_now(tmp.path(), &["wai/a", "wai/c"]);
    idle(cx);
    assert!(repo.join(".worktrees/a").exists());
    cx.executor().advance_clock(Duration::from_secs(3600));
    wait_until(cx, "the hourly cleanup", |_| {
        !repo.join(".worktrees/a").exists()
    });
    assert!(repo.join(".worktrees/b").exists());
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_cleanup_toast_names_the_removed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let config = "[worktree]\nremove_merged_after_days = 0\n";
    let (_w, cx, _repo) = cleaning(cx, config, &["wai/a", "wai/c"], tmp.path());
    wait_until(cx, "the toast", |cx| label("toast-words", cx).is_some());
    let said = label("toast-words", cx).unwrap();
    assert_eq!(said, "Removed merged worktrees. a, c");
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_cleanup_never_removes_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    // No `remove_merged_after_days`: Never.
    let config = "[worktree]\ncopy = [\".env\"]\n";
    let (_w, cx, repo) = cleaning(cx, config, &["wai/a", "wai/b", "wai/c"], tmp.path());
    idle(cx);
    cx.executor().advance_clock(Duration::from_secs(3600));
    idle(cx);
    assert!(
        ["a", "b", "c"]
            .iter()
            .all(|n| repo.join(".worktrees").join(n).exists())
    );
    assert!(label("toast-words", cx).is_none());
}

/// Shows `folder` as Open folder… does.
pub(super) fn go(workspace: &Entity<Workspace>, folder: &Path, cx: &mut VisualTestContext) {
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.set_project(folder.into(), window, cx)));
    cx.run_until_parked();
}

/// The open projects' folders, in order, and the one on screen.
pub(super) fn tabs(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> (Vec<PathBuf>, Option<usize>) {
    workspace.read_with(cx, |w, _| {
        let folders = w.tabs.list.iter().map(|tab| tab.folder.clone()).collect();
        (folders, w.tabs.active)
    })
}

/// The test's launch project.
fn launched() -> PathBuf {
    canonical(&std::env::temp_dir())
}

/// Folders of these names in a new one, which goes with its guard.
pub(super) fn folders<const N: usize>(names: [&str; N]) -> (tempfile::TempDir, [PathBuf; N]) {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = names.map(|name| {
        let dir = canonical(tmp.path()).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    });
    (tmp, dirs)
}

fn tab_of(
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    cx: &mut VisualTestContext,
) -> PathBuf {
    workspace.read_with(cx, |w, cx| w.tab_of(session, cx))
}

fn open_file(workspace: &Entity<Workspace>, path: &Path, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.open_file(path.into(), None, window, cx))
    });
    cx.run_until_parked();
}

/// The files open on screen and the text of the one showing.
fn files(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Option<(Vec<PathBuf>, String)> {
    workspace.read_with(cx, |w, cx| {
        let pane = w.panes.iter().find_map(|pane| match pane {
            Pane::Editor(pane) => Some(pane.read(cx)),
            _ => None,
        })?;
        let paths = pane.tabs.iter().map(|t| t.read(cx).path.clone()).collect();
        let shown = pane.tabs[pane.active].read(cx);
        Some((paths, shown.editor.read(cx).text().to_string()))
    })
}

/// What each pane on screen holds, a session or the files, and the one in focus.
fn screen(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> (Vec<Option<gpui_kit::EntityId>>, usize) {
    workspace.read_with(cx, |w, _| {
        let holds = |pane: &Pane| match pane {
            Pane::Session(session) => Some(session.entity_id()),
            Pane::Draft(draft) => Some(draft.entity_id()),
            Pane::Editor(editor) => Some(editor.entity_id()),
            _ => None,
        };
        (w.panes.iter().map(holds).collect(), w.focused_pane)
    })
}

fn end(workspace: &Entity<Workspace>, session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(session, window, cx)));
    cx.run_until_parked();
}

fn show(workspace: &Entity<Workspace>, session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
    let session = session.clone();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(session, false, window, cx)));
    cx.run_until_parked();
}

/// A repository has one tab: its main folder, its worktrees, inside it or not, and its folders,
/// by any path that leads there. A session stays in it when its worktree goes.
#[cfg(unix)]
#[gpui_kit::test]
fn a_repository_has_one_tab(cx: &mut TestAppContext) {
    use crate::git::tests::{git, repo_with};
    let (tmp, [link_at]) = folders(["links"]);
    let root = canonical(&repo_with(&tmp.path().join("repo"), &[]));
    let (inside, outside) = (root.join(".worktrees/a"), link_at.join("b"));
    for (branch, at) in [("a", &inside), ("b", &outside)] {
        git(
            &root,
            &["worktree", "add", "-b", branch, at.to_str().unwrap()],
        );
    }
    let (sub, link) = (root.join("src"), link_at.join("link"));
    std::fs::create_dir(&sub).unwrap();
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");

    let mut sessions = Vec::new();
    for folder in [&root, &inside, &outside, &sub, &link] {
        go(&workspace, folder, cx);
        workspace.read_with(cx, |w, _| assert_eq!(w.project, canonical(folder)));
        sessions.push(start_now(&workspace, cx));
        assert_eq!(
            tabs(&workspace, cx),
            (vec![launched(), root.clone()], Some(1))
        );
    }

    git(
        &root,
        &["worktree", "remove", "--force", outside.to_str().unwrap()],
    );
    for session in &sessions {
        assert_eq!(tab_of(&workspace, session, cx), root);
        assert!(workspace.read_with(cx, |w, cx| w.in_tab(session, cx)));
    }
}

/// Of two open folders one inside the other, what opens belongs to the innermost around it; a
/// session open before the second folder stays where it is.
#[gpui_kit::test]
fn nested_folders_keep_their_sessions(cx: &mut TestAppContext) {
    let (_tmp, [outer, inner, side]) = folders(["outer", "outer/inner", "outer/side"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &outer, cx);
    let before = start_now(&workspace, cx);
    before.update(cx, |s, _| s.cwd = inner.clone());
    assert_eq!(tab_of(&workspace, &before, cx), outer);

    go(&workspace, &inner, cx);
    assert_eq!(
        tabs(&workspace, cx),
        (vec![launched(), outer.clone(), inner.clone()], Some(2))
    );
    let after = start_now(&workspace, cx);
    assert_eq!(tab_of(&workspace, &after, cx), inner);
    assert_eq!(tab_of(&workspace, &before, cx), outer, "it does not jump");
    // Its folder changes: so does its project.
    after.update(cx, |s, _| s.cwd = side);
    assert_eq!(tab_of(&workspace, &after, cx), outer);
}

/// A project shows again as it was left: its panes, the one in focus with its caret, and its
/// files with their unsaved text. The title and the tree follow at once.
#[gpui_kit::test]
fn a_project_shows_again_as_it_was(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    std::fs::write(a.join("a.txt"), "a").unwrap();
    std::fs::write(b.join("b.txt"), "b").unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    start_now(&workspace, cx);
    open_file(&workspace, &a.join("a.txt"), cx);
    cx.simulate_input("edit ");
    let left = screen(&workspace, cx);
    assert!(matches!(left, (ref panes, 1) if panes.len() == 2));
    let tree = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| {
            let rows = &w.files.read(cx).rows;
            rows.iter()
                .map(|r| r.entry.name.clone())
                .collect::<Vec<_>>()
        })
    };

    go(&workspace, &b, cx);
    assert_eq!(screen(&workspace, cx), (vec![None], 0), "it has its own");
    assert_eq!(
        (cx.window_title(), tree(cx)),
        (Some("b - wai".into()), vec!["b.txt".to_string()])
    );
    let there = start_now(&workspace, cx);

    // Nothing is waited for: this is the frame of the key press.
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.step_tab(-1, window, cx)));
    assert_eq!(screen(&workspace, cx), left);
    assert_eq!(
        (cx.window_title(), tree(cx)),
        (Some("a - wai".into()), vec!["a.txt".to_string()])
    );
    cx.simulate_input("more ");
    assert_eq!(files(&workspace, cx).unwrap().1, "edit more a");

    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(screen(&workspace, cx), (vec![Some(there.entity_id())], 0));
}

/// The project tab's keys: the nth, the next and the one before, around, close and open again.
#[gpui_kit::test]
fn project_keys(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    go(&workspace, &b, cx);
    let all = vec![launched(), a, b.clone()];
    for (keys, at) in [
        ("secondary-1", 0),
        ("secondary-3", 2),
        ("secondary-9", 2),
        ("ctrl-tab", 0),
        ("ctrl-shift-tab", 2),
        ("ctrl-shift-tab", 1),
    ] {
        cx.simulate_keystrokes(keys);
        assert_eq!(tabs(&workspace, cx), (all.clone(), Some(at)), "{keys}");
    }
    cx.simulate_keystrokes("secondary-shift-w");
    assert_eq!(tabs(&workspace, cx), (vec![launched(), b], Some(1)));
    cx.simulate_keystrokes("secondary-1 secondary-shift-t");
    assert_eq!(tabs(&workspace, cx), (all, Some(1)), "back in its place");
}

/// A session that starts while its project is hidden lands in the pane it was asked in; the
/// screen and the caret stay as they are.
#[gpui_kit::test]
fn a_start_ends_in_the_project_it_was_asked_in(cx: &mut TestAppContext) {
    let (tmp, [a, b]) = folders(["a", "b"]);
    let gate = tmp.path().join("gate");
    let flag = format!("--new-session-gate {}", wai_agent::quote(&gate));
    let (workspace, cx, _user) = fake_live(cx, &flag);
    go(&workspace, &a, cx);
    start_unwaited(&workspace, cx);
    go(&workspace, &b, cx);
    let before = (
        screen(&workspace, cx),
        cx.update(|window, cx| window.focused(cx)),
    );

    std::fs::write(&gate, "").unwrap();
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| !w.sessions.is_empty())
    });
    let after = (
        screen(&workspace, cx),
        cx.update(|window, cx| window.focused(cx)),
    );
    assert_eq!(after, before);
    let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
    assert_eq!(tab_of(&workspace, &session, cx), a);

    go(&workspace, &a, cx);
    assert_eq!(screen(&workspace, cx), (vec![Some(session.entity_id())], 0));
}

/// A session that ends while its project is hidden leaves its pane there, with its files as they
/// were.
#[gpui_kit::test]
fn a_session_ended_from_another_project_leaves_its_pane(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    std::fs::write(a.join("a.txt"), "a").unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    open_file(&workspace, &a.join("a.txt"), cx);
    cx.simulate_input("edit ");
    go(&workspace, &b, cx);

    end(&workspace, &session, cx);
    assert_eq!(screen(&workspace, cx), (vec![None], 0));
    go(&workspace, &a, cx);
    let (panes, focused) = screen(&workspace, cx);
    assert_eq!((panes.len(), focused), (1, 0), "only the files are left");
    assert_eq!(files(&workspace, cx).unwrap().1, "edit a");
    cx.simulate_input("more ");
    assert_eq!(files(&workspace, cx).unwrap().1, "edit more a");
}

/// Showing a session of another project goes there, and opens it again when it is closed.
#[gpui_kit::test]
fn a_session_is_shown_in_its_own_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let first = start_now(&workspace, cx);
    let second = start_now(&workspace, cx);
    go(&workspace, &b, cx);
    let other = start_now(&workspace, cx);

    show(&workspace, &first, cx);
    let all = vec![launched(), a.clone(), b.clone()];
    assert_eq!(tabs(&workspace, cx), (all.clone(), Some(1)));
    assert_eq!(screen(&workspace, cx), (vec![Some(first.entity_id())], 0));

    cx.simulate_keystrokes("secondary-shift-w");
    assert_eq!(tabs(&workspace, cx), (vec![launched(), b], Some(1)));
    assert_eq!(screen(&workspace, cx), (vec![Some(other.entity_id())], 0));
    show(&workspace, &second, cx);
    assert_eq!(tabs(&workspace, cx), (all, Some(1)), "in its old place");
    assert_eq!(screen(&workspace, cx), (vec![Some(second.entity_id())], 0));
    workspace.read_with(cx, |w, _| assert_eq!(w.sessions.len(), 3, "none twice"));
}

/// Settings covers the badges, so a session that needs the user says so in a toast; Open goes to
/// it, in its project.
#[gpui_kit::test]
fn a_needs_you_toast_opens_its_session(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "--ask-permission");
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    go(&workspace, &b, cx);
    cx.simulate_keystrokes("secondary-,");
    session.update(cx, |s, cx| s.send_text("go", cx));
    wait_until(cx, "the toast", |cx| toast_shows("needs-you-open", cx));
    pass_ms(500, cx);

    click("needs-you-open", cx);
    workspace.read_with(cx, |w, _| assert!(w.settings_view().is_none()));
    assert_eq!(tabs(&workspace, cx).1, Some(1));
    assert_eq!(screen(&workspace, cx), (vec![Some(session.entity_id())], 0));
}

/// Closing a project stops nothing: its busy session goes on, and Undo or the key brings the
/// project back as it was. The last one can close too; what needs a project opens it again.
#[gpui_kit::test]
fn a_closed_project_comes_back_as_it_was(cx: &mut TestAppContext) {
    let (_tmp, [a]) = folders(["a"]);
    let (workspace, cx, _user) = fake_live(cx, "--reply 'a b c d e f g h' --chunk-delay-ms 20000");
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    work(&session, cx);
    let left = screen(&workspace, cx);

    cx.simulate_keystrokes("secondary-shift-w");
    assert!(!asked(cx), "nothing is lost, so nothing is asked");
    assert_eq!(tabs(&workspace, cx), (vec![launched()], Some(0)));
    pass_ms(500, cx);
    cx.update(|window, cx| window.render_frame(cx));
    let said = label("toast-words", cx);
    assert_eq!(said.as_deref(), Some("Closed a. Its session stays open."));
    assert_eq!(
        session.read_with(cx, |s, _| s.status().clone()),
        TurnState::Working
    );
    click("undo", cx);
    assert_eq!(tabs(&workspace, cx), (vec![launched(), a.clone()], Some(1)));
    assert_eq!(screen(&workspace, cx), left);

    cx.simulate_keystrokes("secondary-shift-w secondary-shift-w");
    assert_eq!(tabs(&workspace, cx), (vec![], None));
    assert_eq!(screen(&workspace, cx), (vec![None], 0));
    assert_eq!(cx.window_title().as_deref(), Some("wai"));
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.sessions.len(), 1);
        assert!(!w.in_tab(&session, cx));
    });
    // The next session starts in the last project shown.
    cx.simulate_keystrokes("secondary-n");
    assert_eq!(tabs(&workspace, cx), (vec![launched()], Some(0)));
    cx.simulate_keystrokes("secondary-shift-t");
    assert_eq!(tabs(&workspace, cx), (vec![launched(), a], Some(1)));
    assert_eq!(screen(&workspace, cx), left);
}

/// A file asked for is opened in its project, even when another took its place while it was read:
/// the screen and the caret stay as they are.
#[gpui_kit::test]
fn a_file_opens_in_the_project_it_was_asked_in(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    std::fs::write(a.join("a.txt"), "a").unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &b, cx);
    let focus = cx.update(|window, cx| window.focused(cx));
    go(&workspace, &a, cx);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.open_file(a.join("a.txt"), None, window, cx);
            w.set_project(b.clone(), window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(files(&workspace, cx), None);
    assert_eq!(cx.update(|window, cx| window.focused(cx)), focus);
    go(&workspace, &a, cx);
    assert_eq!(
        files(&workspace, cx).unwrap(),
        (vec![a.join("a.txt")], "a".into())
    );
}

/// A draft sent for another project's folder goes on there, pane and all; one not sent stays
/// where it was written and is listed with its folder's project.
#[gpui_kit::test]
fn a_draft_is_sent_in_its_own_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &b, cx);
    go(&workspace, &a, cx);
    cx.simulate_keystrokes("secondary-n");
    let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
    let listed =
        |cx: &mut VisualTestContext| workspace.read_with(cx, |w, cx| w.draft_in_tab(&draft, cx));
    assert!(listed(cx));
    draft.update(cx, |d, cx| d.set_folder(b.clone(), cx));
    cx.run_until_parked();
    assert!(!listed(cx));
    assert_eq!(screen(&workspace, cx), (vec![Some(draft.entity_id())], 0));

    cx.simulate_input("go");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        tabs(&workspace, cx).1,
        Some(1),
        "at once, not when it has started"
    );
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
    });
    let session = pane_session(&workspace, 0, cx);
    assert_eq!(tab_of(&workspace, &session, cx), b);
    go(&workspace, &a, cx);
    assert_eq!(screen(&workspace, cx), (vec![None], 0));
}

/// The sessions that need the user, of every project, open or closed, the longest wait first;
/// each call goes to the next, around.
#[gpui_kit::test]
fn waiting_goes_around_every_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    let mut sessions = Vec::new();
    for folder in [&a, &a, &b, &b] {
        go(&workspace, folder, cx);
        sessions.push(start_now(&workspace, cx));
    }
    let now = Instant::now();
    let wait = |ix: usize, state: TurnState, secs: u64, cx: &mut VisualTestContext| {
        sessions[ix].update(cx, |s, _| {
            s.model.state = state;
            s.since = Some(now - Duration::from_secs(secs));
        })
    };
    wait(0, TurnState::NeedsYou, 10, cx);
    wait(1, TurnState::Idle, 90, cx);
    wait(2, TurnState::Error("it broke".into()), 60, cx);
    wait(3, TurnState::NeedsYou, 30, cx);
    go(&workspace, &a, cx);
    cx.simulate_keystrokes("secondary-shift-w secondary-1");
    let order = [2, 3, 0].map(|ix| sessions[ix].entity_id());
    workspace.read_with(cx, |w, cx| {
        let waiting: Vec<_> = w.waiting(cx).iter().map(|s| s.entity_id()).collect();
        assert_eq!(waiting, order);
        assert_eq!([&a, &b].map(|folder| w.waiting_in(folder, cx)), [1, 2]);
    });
    for ix in [2, 3, 0, 2] {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_next_waiting(window, cx)));
        assert_eq!(
            screen(&workspace, cx),
            (vec![Some(sessions[ix].entity_id())], 0)
        );
    }
    // None waits: it stays where it is.
    for ix in [0, 2, 3] {
        wait(ix, TurnState::Idle, 1, cx);
    }
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_next_waiting(window, cx)));
    assert_eq!(
        screen(&workspace, cx),
        (vec![Some(sessions[2].entity_id())], 0)
    );
}

/// A tab moved keeps the one on screen on screen.
#[gpui_kit::test]
fn a_moved_tab_keeps_the_one_on_screen(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    go(&workspace, &b, cx);
    let shift = |from, to, cx: &mut VisualTestContext| {
        workspace.update(cx, |w, cx| w.move_tab(from, to, cx));
        tabs(&workspace, cx)
    };
    let [t, a, b] = [launched(), a, b];
    assert_eq!(
        shift(2, 0, cx),
        (vec![b.clone(), t.clone(), a.clone()], Some(0))
    );
    assert_eq!(
        shift(1, 2, cx),
        (vec![b.clone(), a.clone(), t.clone()], Some(0))
    );
    assert_eq!(
        shift(1, 0, cx),
        (vec![a.clone(), b.clone(), t.clone()], Some(1))
    );
    assert_eq!(shift(0, 9, cx), (vec![a, b, t], Some(1)), "no such place");
}

/// The list, a group's and a work area's count included, is the project's on screen: a group or
/// an area with sessions of two shows in both, one of another's only does not. An empty one shows
/// everywhere, and what was typed in the filter stays behind.
#[gpui_kit::test]
fn the_list_shows_the_project_on_screen(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    let mut sessions = Vec::new();
    for folder in [&a, &a, &a, &b, &b] {
        go(&workspace, folder, cx);
        sessions.push(start_now(&workspace, cx));
    }
    let id =
        |ix: usize, cx: &mut VisualTestContext| sessions[ix].read_with(cx, |s, _| s.id.clone());
    let ids: Vec<_> = (0..5).map(|ix| id(ix, cx)).collect();
    let of = |ixs: &[usize]| ixs.iter().map(|ix| ids[*ix].clone()).collect::<Vec<_>>();
    workspace.update(cx, |w, cx| {
        let group = |name: &str, sessions| wai_settings::SessionGroup {
            name: name.into(),
            collapsed: false,
            sessions,
            color: 0,
        };
        w.groups = vec![
            group("Both", of(&[0, 3])),
            group("Theirs", of(&[1])),
            group("None", vec![]),
        ];
        w.work_areas = vec![wai_settings::WorkArea {
            name: "Pair".into(),
            panes: of(&[2, 4]),
            ..Default::default()
        }];
        cx.notify();
    });
    let drawn = |cx: &mut VisualTestContext| {
        let rows = (0..5usize).filter(|ix| label(("open", *ix), cx).is_some());
        let rows = rows.collect::<Vec<_>>();
        let groups = (0..3usize)
            .filter_map(|ix| label(("group", ix), cx))
            .collect::<Vec<_>>();
        (rows, groups, label(("work-area", 0usize), cx))
    };
    let on_b = drawn(cx);
    assert_eq!(on_b.0, [3, 4]);
    assert_eq!(on_b.1.len(), 2, "{:?}", on_b.1);
    assert!(
        on_b.1[0].contains("Both") && on_b.1[0].contains('1'),
        "{:?}",
        on_b.1
    );
    assert!(on_b.1[1].contains("None"), "{:?}", on_b.1);
    let area = on_b.2.expect("the area has a session here");
    assert!(area.contains("Pair") && area.contains('1'), "{area}");

    cx.simulate_keystrokes("secondary-shift-k");
    cx.simulate_input("nothing like it");
    assert_eq!(drawn(cx).0, Vec::<usize>::new());
    go(&workspace, &a, cx);
    let on_a = drawn(cx);
    assert_eq!((on_a.0, on_a.1.len()), (vec![0, 1, 2], 3));
    go(&workspace, &launched(), cx);
    let on_neither = drawn(cx);
    assert_eq!(
        (on_neither.0, on_neither.1.len(), on_neither.2),
        (vec![], 1, None)
    );
}

/// A project keeps the work area it shows; one closed meanwhile takes no other's place.
#[gpui_kit::test]
fn a_project_keeps_its_work_area(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let sessions = [(); 2].map(|_| start_now(&workspace, cx));
    let ids = sessions
        .each_ref()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()));
    workspace.update(cx, |w, _| {
        let area = |name: &str, panes| wai_settings::WorkArea {
            name: name.into(),
            panes,
            ..Default::default()
        };
        w.work_areas = vec![area("Other", vec![]), area("Pair", ids.to_vec())];
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_area(1, None, window, cx)));
    let left = screen(&workspace, cx);
    assert_eq!(left.0, sessions.each_ref().map(|s| Some(s.entity_id())));

    go(&workspace, &b, cx);
    workspace.read_with(cx, |w, _| assert_eq!(w.shown_area, None));
    workspace.update(cx, |w, cx| w.delete_work_area(0, cx));
    go(&workspace, &a, cx);
    workspace.read_with(cx, |w, _| assert_eq!(w.shown_area, Some(0)));
    assert_eq!(screen(&workspace, cx), left);
}

/// The last run's projects come back in their order, each with its panes and work area; the one
/// on screen is the one worked in last. A folder that is gone gets no tab, and its session stays
/// with the project on screen.
#[gpui_kit::test]
fn projects_come_back_on_relaunch(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (tmp, [a, b, c]) = folders(["a", "b", "c"]);
    let gone = canonical(tmp.path()).join("gone");
    let path = tmp.path().join("state.json");
    let session = |id: &str, cwd: &Path, pane| OpenSession {
        cwd: cwd.into(),
        ..saved("fake", id, pane)
    };
    let state = AppState {
        project: Some(b.clone()),
        projects: Some(vec![c.clone(), gone.clone(), b.clone(), a.clone()]),
        open_sessions: vec![
            session("a1", &a, 1),
            session("a0", &a, 0),
            session("b0", &b, 0),
            session("gone", &gone, 0),
            session("c0", &c, crate::workspace::MAX_PANES),
            session("c1", &c, crate::workspace::MAX_PANES),
        ],
        work_areas: vec![wai_settings::WorkArea {
            name: "Pair".into(),
            panes: vec!["c1".into(), "c0".into()],
            focused: 1,
            ..Default::default()
        }],
        other_tabs: [(
            c.clone(),
            wai_settings::TabState {
                shown_area: Some(0),
                ..Default::default()
            },
        )]
        .into(),
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_in(cx, fake_settings(""), Some(path.clone()), b.clone());
    launch(&workspace, cx);
    let ids = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| {
            let id = |pane: &Pane| pane.session().map(|s| s.read(cx).id.clone());
            (
                w.panes.iter().filter_map(id).collect::<Vec<_>>(),
                w.focused_pane,
                w.shown_area,
            )
        })
    };
    assert_eq!(
        tabs(&workspace, cx),
        (vec![c.clone(), b.clone(), a.clone()], Some(1))
    );
    assert_eq!(ids(cx), (vec!["b0".into()], 0, None));
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.sessions.len(), 6, "none is lost");
        let lost = w.sessions.iter().find(|s| s.read(cx).id == "gone").unwrap();
        assert!(w.in_tab(lost, cx));
    });
    let kept = AppState::load(&path);
    assert_eq!(kept.projects, Some(vec![c.clone(), b.clone(), a.clone()]));
    assert_eq!(kept.other_tabs, state.other_tabs);
    let panes = |state: &AppState| {
        let mut panes: Vec<_> = (state.open_sessions.iter())
            .filter(|s| s.session_id != "gone")
            .map(|s| (s.session_id.clone(), s.pane))
            .collect();
        panes.sort();
        panes
    };
    // The panes of the ones not on screen are saved too: a work area's as it lays them out.
    let laid_out = [("a0", 0), ("a1", 1), ("b0", 0), ("c0", 1), ("c1", 0)];
    assert_eq!(
        panes(&kept),
        laid_out.map(|(id, pane)| (id.to_string(), pane))
    );

    go(&workspace, &a, cx);
    assert_eq!(ids(cx), (vec!["a0".into(), "a1".into()], 0, None));
    go(&workspace, &c, cx);
    assert_eq!(ids(cx), (vec!["c1".into(), "c0".into()], 1, Some(0)));
}

/// A state from before the tabs opens the project it had and one for each other its sessions run
/// in, in their order; every session is in the pane it had, in its own.
#[gpui_kit::test]
fn a_state_from_before_the_tabs_gets_them(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (tmp, [a, b, _]) = folders(["a", "b", "b/sub"]);
    let path = tmp.path().join("state.json");
    let session = |id: &str, cwd: PathBuf, pane: usize| json!({"agent": "fake", "session_id": id, "cwd": cwd, "pane": pane});
    let old = json!({
        "project": b,
        "open_sessions": [
            session("a0", a.clone(), 1),
            session("b0", b.clone(), 0),
            session("b1", b.join("sub"), 2),
        ],
    });
    std::fs::write(&path, old.to_string()).unwrap();
    let (workspace, cx) = open_in(cx, fake_settings(""), Some(path), b.clone());
    launch(&workspace, cx);
    assert_eq!(tabs(&workspace, cx), (vec![b, a.clone()], Some(0)));
    let ids = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| {
            let id = |pane: &Pane| pane.session().map(|s| s.read(cx).id.clone());
            w.panes.iter().filter_map(id).collect::<Vec<_>>()
        })
    };
    assert_eq!(ids(cx), ["b0", "b1"]);
    go(&workspace, &a, cx);
    assert_eq!(ids(cx), ["a0"]);
}

/// "This project" in History has the sessions of the repository's worktrees too, wherever they are.
#[cfg(unix)]
#[gpui_kit::test]
fn history_has_the_worktrees_of_the_project(cx: &mut TestAppContext) {
    use crate::git::tests::{git, repo_with};
    let (tmp, [other]) = folders(["other"]);
    let root = canonical(&repo_with(&tmp.path().join("repo"), &[]));
    let beside = canonical(tmp.path()).join("beside");
    git(
        &root,
        &["worktree", "add", "-b", "b", beside.to_str().unwrap()],
    );
    let flag = format!("--sessions 3 --sessions-cwd {}", wai_agent::quote(&beside));
    let (workspace, cx, _user) = fake_live(cx, &flag);
    workspace.update(cx, |w, cx| w.start_agent(cx));
    wait_until(cx, "the history", |cx| {
        workspace.read_with(cx, |w, _| w.history.len() == 3)
    });
    for (folder, rows) in [(&root, 3), (&other, 0), (&beside, 3)] {
        go(&workspace, folder, cx);
        assert_eq!(history_rows(&workspace, cx), rows, "{folder:?}");
    }
}

/// What ends after they went to another project stays in its own: a fork waits there, with no
/// pane, and the screen stays as it is.
#[gpui_kit::test]
fn a_fork_waits_in_its_own_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    let (agent, id) = session.read_with(cx, |s, _| (s.agent.clone(), s.id.clone()));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.fork(agent, id, None, a.clone(), window, cx);
            w.set_project(b.clone(), window, cx);
        })
    });
    wait_until(cx, "the fork", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() == 2)
    });
    assert_eq!(tabs(&workspace, cx).1, Some(2));
    assert_eq!(screen(&workspace, cx), (vec![None], 0));
    let fork = workspace.read_with(cx, |w, _| w.sessions[1].clone());
    assert_eq!(tab_of(&workspace, &fork, cx), a);
    go(&workspace, &a, cx);
    assert_eq!(screen(&workspace, cx), (vec![Some(session.entity_id())], 0));
}

/// Review shows a session of the project on screen, not the last one focused in another.
#[gpui_kit::test]
fn review_stays_with_its_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let first = start_now(&workspace, cx);
    toggle_review_pane(&workspace, cx);
    go(&workspace, &b, cx);
    let other = start_now(&workspace, cx);
    let reviewed = |cx: &mut VisualTestContext| {
        let review = workspace.read_with(cx, |w, _| w.review().cloned())?;
        review.read_with(cx, |r, _| r.session().cloned())
    };
    assert_eq!(reviewed(cx), None, "each project has its own");
    toggle_review_pane(&workspace, cx);
    assert_eq!(reviewed(cx), Some(other));
    go(&workspace, &a, cx);
    assert_eq!(reviewed(cx), Some(first));
}

/// A row of another project's History dropped on a pane opens in its own project, beside what is
/// there.
#[gpui_kit::test]
fn a_dropped_row_opens_in_its_own_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let flag = format!("--sessions 1 --sessions-cwd {}", wai_agent::quote(&a));
    let (workspace, cx, _user) = fake_live(cx, &flag);
    go(&workspace, &a, cx);
    let there = start_now(&workspace, cx);
    go(&workspace, &b, cx);
    let here = start_now(&workspace, cx);
    wait_until(cx, "the history", |cx| {
        workspace.read_with(cx, |w, _| w.history.len() == 1)
    });
    click("place-history", cx);
    click("all-projects", cx);
    let from = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("history", 0usize)).bounds().center()
    });
    drag_to_pane(from, 0, 0.5, cx);
    cx.run_until_parked();
    assert_eq!(tabs(&workspace, cx).1, Some(1));
    let (panes, focused) = screen(&workspace, cx);
    assert_eq!((panes.len(), focused), (2, 1));
    assert_eq!(panes[0], Some(there.entity_id()));
    go(&workspace, &b, cx);
    assert_eq!(screen(&workspace, cx), (vec![Some(here.entity_id())], 0));
}

/// Files still being read when their project closes, or wai quits, are not lost, and none opens in
/// the project that took its place.
#[gpui_kit::test]
fn files_still_loading_stay_with_their_project(cx: &mut TestAppContext) {
    let (tmp, [a, b]) = folders(["a", "b"]);
    let paths = ["one.txt", "two.txt"].map(|name| a.join(name));
    for path in &paths {
        std::fs::write(path, "text").unwrap();
    }
    cx.executor().allow_parking(); // each project's watcher reports from a real thread
    let state = tmp.path().join("state.json");
    let (workspace, cx) = open_in(cx, Settings::default(), Some(state.clone()), b.clone());
    go(&workspace, &a, cx);
    for path in &paths {
        open_file(&workspace, path, cx);
    }
    cx.simulate_keystrokes("secondary-shift-w");
    assert_eq!(files(&workspace, cx), None);

    // Reopened and saved in the same instant, as a quit does.
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.reopen_tab(window, cx);
            w.save_state(cx);
        })
    });
    let kept = AppState::load(&state);
    assert_eq!(kept.open_files, paths);
    assert_eq!(kept.active_file.as_ref(), Some(&paths[1]));
    cx.run_until_parked();
    assert_eq!(files(&workspace, cx).unwrap().0, paths);

    // Closed again while they are read.
    cx.simulate_keystrokes("secondary-shift-w");
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.reopen_tab(window, cx);
            let ix = w.tabs.active.unwrap();
            w.close_tab(ix, window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(tabs(&workspace, cx).0, [b.as_path()]);
    assert_eq!(files(&workspace, cx), None, "not in the other project");
    go(&workspace, &a, cx);
    assert_eq!(files(&workspace, cx).unwrap().0, paths);

    // Two projects read theirs at once: each gets its own.
    let theirs = b.join("b.txt");
    std::fs::write(&theirs, "text").unwrap();
    go(&workspace, &b, cx);
    open_file(&workspace, &theirs, cx);
    cx.simulate_keystrokes("secondary-shift-w secondary-shift-w");
    assert_eq!(tabs(&workspace, cx).0, Vec::<PathBuf>::new());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.open_tab(&b, window, cx);
            w.open_tab(&a, window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(files(&workspace, cx).unwrap().0, paths);
    go(&workspace, &b, cx);
    assert_eq!(files(&workspace, cx).unwrap().0, [theirs.as_path()]);

    // One asked for in a project that closes before it is read opens nowhere.
    go(&workspace, &a, cx);
    let other = a.join("three.txt");
    std::fs::write(&other, "text").unwrap();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.open_file(other, None, window, cx);
            let ix = w.tabs.active.unwrap();
            w.close_tab(ix, window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(files(&workspace, cx).unwrap().0, [theirs]);
}

/// A draft written in one project for another's folder and shown there leaves the pane it had: it
/// is never in two.
#[gpui_kit::test]
fn a_draft_is_in_one_project(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &b, cx);
    go(&workspace, &a, cx);
    cx.simulate_keystrokes("secondary-n");
    let draft = workspace.read_with(cx, |w, _| w.drafts[0].clone());
    draft.update(cx, |d, cx| d.set_folder(b.clone(), cx));
    go(&workspace, &b, cx);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.show_draft(draft.clone(), window, cx));
    });
    assert_eq!(screen(&workspace, cx), (vec![Some(draft.entity_id())], 0));
    go(&workspace, &a, cx);
    assert_eq!(screen(&workspace, cx), (vec![None], 0));
}

/// What a project's files say is said once, not each time the project shows.
#[gpui_kit::test]
fn a_project_shown_again_repeats_no_notice(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let wai = a.join(".wai");
    std::fs::create_dir(&wai).unwrap();
    std::fs::write(wai.join("templates.toml"), "[[template]]\nprompt = 3\n").unwrap();
    std::fs::write(
        wai.join("extensions.toml"),
        "[[extension]]\nid = \"some-tool\"\nsource = \"https://example.com/some-tool\"\n",
    )
    .unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");
    let notices =
        |cx: &mut VisualTestContext| cx.update(|window, cx| window.notifications(cx).len());
    let before = notices(cx);
    go(&workspace, &a, cx);
    let said = notices(cx);
    assert_eq!(said, before + 2, "the templates' and the extension's");
    go(&workspace, &b, cx);
    go(&workspace, &a, cx);
    assert_eq!(notices(cx), said);
}

/// A state from before the tabs, launched in the folder around its project: the project still has
/// a tab of its own, with its files.
#[gpui_kit::test]
fn a_nested_project_comes_back_in_its_own_tab(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // each project's watcher reports from a real thread
    let (tmp, [outer, inner]) = folders(["outer", "outer/inner"]);
    let file = inner.join("a.txt");
    std::fs::write(&file, "text").unwrap();
    let path = tmp.path().join("state.json");
    let old = json!({"project": inner, "open_files": [file], "active_file": file});
    std::fs::write(&path, old.to_string()).unwrap();
    let (workspace, cx) = open_in(cx, Settings::default(), Some(path), outer.clone());
    launch(&workspace, cx);
    cx.run_until_parked();
    assert_eq!(
        tabs(&workspace, cx),
        (vec![inner.clone(), outer.clone()], Some(1))
    );
    assert_eq!(files(&workspace, cx), None);
    go(&workspace, &inner, cx);
    assert_eq!(files(&workspace, cx).unwrap().0, [file]);
}

/// A file that changed on disk while its project was hidden shows as it is now, even when the
/// folder was watched all along for a work area of both.
#[gpui_kit::test]
fn a_hidden_projects_files_are_read_again(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let file = b.join("b.txt");
    std::fs::write(&file, "old").unwrap();
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &b, cx);
    let theirs = start_now(&workspace, cx);
    open_file(&workspace, &file, cx);
    go(&workspace, &a, cx);
    let ours = start_now(&workspace, cx);
    let ids = [&ours, &theirs].map(|s| s.read_with(cx, |s, _| s.id.clone()));
    workspace.update(cx, |w, _| {
        w.work_areas = vec![wai_settings::WorkArea {
            name: "Pair".into(),
            panes: ids.to_vec(),
            ..Default::default()
        }];
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.show_area(0, Some(&theirs), window, cx)));
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| assert_eq!(w.project, b));
    std::fs::write(&file, "new text").unwrap();
    std::fs::write(b.join("later.txt"), "").unwrap();
    // The watcher told the tab on screen, which has no such file.
    wait_until(cx, "the watcher", |cx| {
        workspace.read_with(cx, |w, cx| {
            let rows = &w.files.read(cx).rows;
            rows.iter().any(|r| r.entry.name == "later.txt")
        })
    });
    go(&workspace, &b, cx);
    wait_until(cx, "the new text", |cx| {
        files(&workspace, cx).is_some_and(|(_, text)| text == "new text")
    });
}

/// A session its extension kept hidden, seen again when that extension goes, gets a tab for its
/// project: it would be in no list without one.
#[gpui_kit::test]
fn a_session_seen_again_gets_a_tab(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    let session = start_now(&workspace, cx);
    // A repository: a plain folder would be the launch project's, which is around it.
    std::fs::create_dir(b.join(".git")).unwrap();
    std::fs::write(b.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    session.update(cx, |s, _| s.cwd = b.clone());
    workspace.update(cx, |w, cx| {
        let gone = wai_ext::ExtId::new("gone").unwrap();
        w.hidden.insert(session.entity_id(), gone);
        w.unhide_orphans(cx);
    });
    assert_eq!(tabs(&workspace, cx), (vec![launched(), a, b], Some(1)));
}

/// A project with no session of its own offers to start one, whatever is open in the others;
/// Home shows with every project closed.
#[gpui_kit::test]
fn a_project_with_no_session_offers_one(cx: &mut TestAppContext) {
    let (_tmp, [a, b]) = folders(["a", "b"]);
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &a, cx);
    start_now(&workspace, cx);
    let offered = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(("new-session", 0usize)).is_some()
        })
    };
    assert!(!offered(cx));
    go(&workspace, &b, cx);
    assert!(offered(cx));
    cx.simulate_keystrokes("secondary-shift-w secondary-shift-w secondary-shift-w");
    assert_eq!(tabs(&workspace, cx), (vec![], None));
    assert!(!offered(cx) && label("home-heading", cx).is_some());
}

/// The one on screen, the open sessions', the other tabs, the closed ones, then History's by date,
/// each once.
#[gpui_kit::test]
fn recent_projects_are_newest_first(cx: &mut TestAppContext) {
    let (_tmp, [a, b, c, old, new]) = folders(["a", "b", "c", "old", "new"]);
    // Repositories: else they belong to the tab around them, the launch's.
    for repo in [&old, &new] {
        std::fs::create_dir(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "").unwrap();
    }
    let (workspace, cx, _user) = fake_live(cx, "");
    go(&workspace, &c, cx);
    cx.simulate_keystrokes("secondary-shift-w");
    go(&workspace, &b, cx);
    start_now(&workspace, cx);
    go(&workspace, &a, cx);
    let row = |id: &str, cwd: &Path, at: &str| {
        let row = SessionSummary {
            id: id.into(),
            cwd: cwd.into(),
            title: None,
            updated_at: Some(at.into()),
        };
        (cwd.to_path_buf(), row)
    };
    workspace.update(cx, |w, _| {
        w.history = vec![
            row("1", &old, "2026-01-02T00:00:00Z"),
            row("2", &b, "2026-01-05T00:00:00Z"),
            row("3", &new, "2026-01-04T00:00:00Z"),
        ]
    });
    let recent = workspace.read_with(cx, |w, cx| w.recent_projects(cx));
    assert_eq!(recent, [a, b, launched(), c, new, old]);
}
