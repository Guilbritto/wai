//! The Settings page, the settings files, approvals, updates, the account and worktrees.

use super::*;

#[gpui_kit::test]
fn choosing_a_default_clears_the_notice(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = Settings {
        default_agent: None,
        ..fake_settings("")
    };
    let (workspace, cx) = open(cx, settings);
    cx.simulate_keystrokes("secondary-n");
    let view = workspace.read_with(cx, |w, _| w.settings_view().expect("the settings modal"));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.apply_settings(fake_settings(""), vec![], window, cx)
        })
    });
    assert_eq!(view.read_with(cx, |v, _| v.notice()), None);
}

#[gpui_kit::test]
fn choosing_a_default_starts_it(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let fake = Settings {
        default_agent: None,
        ..fake_settings("")
    };
    let file = format!(
        "[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
        fake.agents["fake"].command
    );
    let (workspace, cx, _dir) = live(cx, fake, Some(&file));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.change_setting(Change::DefaultAgent("fake".into()), window, cx)
        })
    });
    wait_until(cx, "the agent", |cx| {
        workspace.read_with(cx, |w, cx| {
            matches!(
                w.registry.read(cx).status("fake"),
                Some(AgentStatus::Ready(_))
            )
        })
    });
    cx.simulate_keystrokes("secondary-n");
    workspace.read_with(cx, |w, cx| {
        let draft = w.panes[0].draft().expect("a draft");
        assert_eq!(draft.read(cx).agent, "fake");
    });
}

/// The Settings modal leaves the panes alone: the open session keeps its pane and stays in the
/// Open list, and Escape closes the modal.
#[gpui_kit::test]
fn settings_modal_leaves_the_panes_alone(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(1));
    let rows = load_history(&workspace, 1, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    let session = pane_session(&workspace, 0, cx);

    cx.simulate_keystrokes("secondary-,");
    workspace.read_with(cx, |w, _| {
        assert!(w.settings_view().is_some());
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.panes[0].session(), Some(&session));
    });
    cx.simulate_keystrokes("escape");
    workspace.read_with(cx, |w, _| {
        assert!(w.settings_view().is_none());
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.panes[0].session(), Some(&session));
        assert_eq!(w.sessions, std::slice::from_ref(&session));
    });
}

/// The top bar's Settings button opens the modal; Escape closes it.
#[gpui_kit::test]
fn settings_button_opens_the_modal(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    let shown =
        |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.settings_view().is_some());
    click("topbar-settings", cx);
    assert!(shown(cx));
    cx.simulate_keystrokes("escape");
    assert!(!shown(cx));
}

/// The old default's rows would resume with the new agent: they go until it lists its own.
#[gpui_kit::test]
fn switching_the_default_clears_the_old_history(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, history_settings(2));
    load_history(&workspace, 2, cx);
    let mut settings = workspace.read_with(cx, |w, _| w.settings.clone());
    let other = settings.agents["fake"].clone();
    settings.agents.insert("other".into(), other);
    settings.default_agent = Some("other".into());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.apply_settings(settings, vec![], window, cx))
    });
    assert_eq!(history_rows(&workspace, cx), 0);
    wait_until(cx, "the new default's history", |cx| {
        history_rows(&workspace, cx) == 2
    });
}

/// API 1.20: a secret pasted in one window reaches the extension every window runs.
#[cfg(unix)]
#[gpui_kit::test]
fn secret_change_reaches_every_window(cx: &mut TestAppContext) {
    use crate::ext_host::tests::{bodies, install, log_path, logged, workspace_at};

    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    let manifest = "id = \"vaults\"\nname = \"Vaults\"\nversion = \"1.0.0\"\n\
        permissions = [\"process\"]\n[process]\ncommand = \"bin/run\"\n\
        [[contributes.settings]]\nkey = \"token\"\ntype = \"secret\"\nlabel = \"Token\"\n";
    install(tmp.path(), &config, manifest, "", "");
    let (first, cx) = workspace_at(&config, fake_settings(""), cx);
    let (_, second) = cx
        .update(|_, cx| {
            gpui_kit::open_window(Default::default(), cx, |window, cx| {
                let project = std::env::temp_dir();
                cx.new(|cx| Workspace::new(project, fake_settings(""), None, false, window, cx))
            })
        })
        .expect("open the second window");
    second.update(cx, |w, cx| {
        w.user_dir = config.clone();
        w.start_extensions(cx);
    });
    let log = log_path(tmp.path(), "vaults");
    logged(&log, "both windows' extensions", cx, |l| {
        bodies(l, "initialize").len() == 2
    });

    let vaults = wai_ext::ExtId::new("vaults").unwrap();
    first.update_in(cx, |w, window, cx| {
        w.set_ext_setting(&vaults, "token", Some("t".into()), window, cx)
    });
    let lines = logged(&log, "both told", cx, |l| {
        bodies(l, "event/settings_changed").len() == 2
    });
    for told in bodies(&lines, "event/settings_changed") {
        assert_eq!(told["settings"], json!({"token": "t"}));
    }
}

#[gpui_kit::test]
fn editing_the_file_applies_the_theme(cx: &mut TestAppContext) {
    let (_workspace, cx, dir) = live(cx, Settings::default(), None);
    assert!(cx.update(|_, cx| cx.theme().is_dark()));
    std::fs::write(dir.path().join("settings.toml"), "theme = \"light\"\n").unwrap();
    wait_until(cx, "the light theme", |cx| {
        cx.update(|_, cx| !cx.theme().is_dark())
    });
}

#[gpui_kit::test]
fn theme_file_in_the_folder_loads_live(cx: &mut TestAppContext) {
    use crate::appearance::catalog::ThemeCatalog;
    use gpui_kit::component::ThemeMode;

    let (_workspace, cx, dir) = live(cx, Settings::default(), None);
    let has = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            ThemeCatalog::global(cx)
                .find("Mine", ThemeMode::Dark)
                .is_some()
        })
    };
    let background = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.theme().colors.background);
    let bundled = background(cx);
    std::fs::write(
        dir.path().join("settings.toml"),
        "[theme]\ndark = \"Mine\"\n",
    )
    .unwrap();
    cx.run_until_parked();
    assert!(!has(cx));
    let themes = dir.path().join("themes");
    std::fs::create_dir(&themes).unwrap();
    let file = themes.join("mine.json");
    std::fs::write(
        &file,
        r##"{"name":"set","themes":[{"name":"Mine","mode":"dark","colors":{"background":"#101010"}}]}"##,
    )
    .unwrap();
    wait_until(cx, "the theme in the catalog", |cx| has(cx));
    wait_until(cx, "the selected theme drawn", |cx| {
        background(cx) != bundled
    });
    std::fs::remove_file(&file).unwrap();
    wait_until(cx, "the theme gone", |cx| !has(cx));
    wait_until(cx, "the fallback drawn", |cx| background(cx) == bundled);
}

#[gpui_kit::test]
fn disabled_extension_theme_leaves_the_catalog(cx: &mut TestAppContext) {
    use crate::appearance::catalog::ThemeCatalog;
    use gpui_kit::component::ThemeMode;
    use wai_ext::{ExtStore, Source};

    let (workspace, cx, dir) = live(cx, Settings::default(), None);
    let src = dir.path().join("src");
    std::fs::create_dir_all(src.join("themes")).unwrap();
    std::fs::write(
        src.join(wai_ext::MANIFEST_FILE),
        "id = \"sunset\"\nname = \"Sunset\"\nversion = \"0.1.0\"\n\
         [contributes]\nthemes = [\"themes/sunset.json\"]\n",
    )
    .unwrap();
    std::fs::write(
        src.join("themes/sunset.json"),
        r##"{"name":"set","themes":[{"name":"Sunset","mode":"dark","colors":{"background":"#201008"}}]}"##,
    )
    .unwrap();
    let has = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            ThemeCatalog::global(cx)
                .find("Sunset", ThemeMode::Dark)
                .is_some()
        })
    };
    let start = |cx: &mut VisualTestContext| {
        workspace.update(cx, |w, cx| w.start_extensions(cx));
        cx.run_until_parked();
    };

    let mut store = ExtStore::open(dir.path());
    let staged = store.stage(&Source::Folder(src)).unwrap();
    let id = store.commit(staged, Vec::new()).unwrap();
    start(cx);
    assert!(has(cx), "an enabled extension's theme is listed");

    store.set_enabled(&id, false).unwrap();
    start(cx);
    assert!(!has(cx), "a disabled extension's theme is gone");
}

/// The test platform cannot flip the app's appearance, so the observer's handler runs
/// directly; it reads the platform's (light) appearance, as the observer does on a change.
#[gpui_kit::test]
fn system_mode_switches_with_the_os(cx: &mut TestAppContext) {
    let system = Settings {
        theme: ThemeSettings {
            mode: ThemeChoice::System,
            ..Default::default()
        },
        ..Default::default()
    };
    let (workspace, cx) = open(cx, Settings::default());
    assert!(cx.update(|_, cx| cx.theme().is_dark()));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.settings = system;
            w.appearance_changed(window, cx)
        })
    });
    assert!(cx.update(|_, cx| !cx.theme().is_dark()));

    let dark = Settings {
        theme: ThemeSettings {
            mode: ThemeChoice::Dark,
            ..Default::default()
        },
        ..Default::default()
    };
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.settings = dark;
            w.appearance_changed(window, cx)
        })
    });
    assert!(
        cx.update(|_, cx| !cx.theme().is_dark()),
        "a fixed mode ignores the OS"
    );
}

#[gpui_kit::test]
fn broken_edit_keeps_the_last_good_settings(cx: &mut TestAppContext) {
    let light = Settings {
        theme: ThemeSettings {
            mode: ThemeChoice::Light,
            ..Default::default()
        },
        ..Default::default()
    };
    let (workspace, cx, dir) = live(cx, light, Some("theme = \"light\"\n"));
    std::fs::write(dir.path().join("settings.toml"), "theme = [").unwrap();
    wait_until(cx, "the error", |cx| {
        workspace.read_with(cx, |w, _| w.settings_error.is_some())
    });
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.settings.theme.mode, ThemeChoice::Light)
    });
    assert!(cx.update(|_, cx| !cx.theme().is_dark()));
    assert!(cx.update(|window, cx| !window.notifications(cx).is_empty()));
}

#[gpui_kit::test]
fn own_write_reloads_once_without_a_second_dialog(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = live(cx, Settings::default(), None);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.change_setting(Change::ThemeMode(ThemeChoice::Light), window, cx)
        })
    });
    wait_until(cx, "the light theme", |cx| {
        cx.update(|_, cx| !cx.theme().is_dark())
    });
    // Past the debounce: a second batch would show up as a second apply.
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
    workspace.read_with(cx, |w, _| assert_eq!(w.applied, 1));
    assert!(cx.update(|window, cx| !window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn deleted_user_file_falls_back_to_first_run(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = history_settings(1);
    let file = format!(
        "default_agent = \"fake\"\n[agents.fake]\ncommand = \'\'\'{}\'\'\'\n",
        settings.agents["fake"].command
    );
    let (workspace, cx, dir) = live(cx, settings, Some(&file));
    let rows = load_history(&workspace, 1, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(&rows[0], false, window, cx)));
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.panes[0].session().is_some())
    });
    std::fs::remove_file(dir.path().join("settings.toml")).unwrap();
    wait_until(cx, "the first-run settings", |cx| {
        workspace.read_with(cx, |w, _| w.default_agent().is_none())
    });
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.sessions.len(), 1);
        let status = w.registry.read(cx).status("fake").cloned();
        assert!(matches!(status, Some(AgentStatus::Ready(_))), "{status:?}");
    });
}

#[gpui_kit::test]
fn changed_command_applies_to_the_next_start(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = history_settings(1);
    let (workspace, cx, dir) = live(cx, settings.clone(), None);
    load_history(&workspace, 1, cx);
    std::fs::write(
        dir.path().join("settings.toml"),
        "default_agent = \"fake\"\n[agents.fake]\ncommand = \"/bin/true\"\n",
    )
    .unwrap();
    wait_until(cx, "the question", |cx| question(&workspace, cx).is_some());
    click("approval-allow", cx);
    workspace.read_with(cx, |w, cx| {
        let status = w.registry.read(cx).status("fake").cloned();
        assert!(matches!(status, Some(AgentStatus::Ready(_))), "{status:?}");
        assert_eq!(w.registry.read(cx).command("fake"), Some("/bin/true"));
    });
}

#[gpui_kit::test]
fn shell_change_reaches_the_next_spawn_only(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = live(cx, Settings::default(), None);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.toggle_terminal(&ToggleTerminal, window, cx));
    });
    let shell = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| w.terminal().unwrap().read(cx).shell.clone())
    };
    let before = shell(cx);
    std::fs::write(
        dir.path().join("settings.toml"),
        "[terminal]\nshell = \"/bin/other\"\n",
    )
    .unwrap();
    wait_until(cx, "the question", |cx| question(&workspace, cx).is_some());
    click("approval-allow", cx);
    assert_eq!(shell(cx).as_deref(), Some("/bin/other"));
    assert_ne!(before.as_deref(), Some("/bin/other"));
}

#[gpui_kit::test]
fn reloads_push_a_load_notice_once(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = live(cx, Settings::default(), None);
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".wai")).unwrap();
    std::fs::write(
        project.path().join(".wai/settings.toml"),
        "[agents.x]\ncommand = \"x\"\n",
    )
    .unwrap();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.set_project(project.path().to_path_buf(), window, cx);
            w.reload_settings(window, cx);
        })
    });
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
}

/// The launch's notices count as shown: the first reload does not push them again.
#[gpui_kit::test]
fn launch_notices_are_not_pushed_again(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.show_load_notices(vec!["x".into()], window, cx);
            let settings = w.settings.clone();
            w.apply_settings(settings, vec!["x".into()], window, cx);
        })
    });
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
}

/// `fake` run with `flag`, and a user settings.toml choosing it.
fn fake_file(flag: &str) -> (String, String) {
    let command = fake_settings(flag).agents["fake"].command.clone();
    let file = format!("default_agent = \"fake\"\n[agents.fake]\ncommand = '''{command}'''\n");
    (command, file)
}

/// Writes the user's settings.toml in `dir` and reloads, as the watcher does.
fn edit_user_file(
    workspace: &Entity<Workspace>,
    dir: &Path,
    file: &str,
    cx: &mut VisualTestContext,
) {
    std::fs::write(dir.join("settings.toml"), file).unwrap();
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.user_dir = dir.into();
            w.reload_settings(window, cx)
        })
    });
    cx.run_until_parked();
}

/// A new `agent` session that sends "hi": the agent's reply.
fn reply(workspace: &Entity<Workspace>, agent: &str, cx: &mut VisualTestContext) -> String {
    let n = workspace.read_with(cx, |w, _| w.sessions.len());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            let prompt = Some("hi".into());
            w.start_session(agent.into(), prompt, true, None, window, cx)
        })
    });
    wait_until(cx, "the session", |cx| {
        workspace.read_with(cx, |w, _| w.sessions.len() > n)
    });
    let session = workspace.read_with(cx, |w, _| w.sessions[n].clone());
    let text = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let idle = s.model.state == TurnState::Idle;
            let agent = s.model.items.iter().rev().find_map(|item| match item {
                ChatItem::Agent { text } => Some(text.clone()),
                _ => None,
            });
            agent.filter(|_| idle)
        })
    };
    wait_until(cx, "the reply", |cx| text(cx).is_some());
    text(cx).unwrap()
}

#[test]
fn question_shows_line_breaks_escaped() {
    let hidden = wai_settings::Approval::Agent {
        id: "a\nb".into(),
        old: None,
        new: "ok\n\n\nevil".into(),
    };
    assert_eq!(approval_line(&hidden), "a\\nb (new): ok\\n\\n\\nevil");
}

#[test]
fn question_shows_format_characters_escaped() {
    let hidden = wai_settings::Approval::Shell {
        old: None,
        new: "/bin/sh\u{202e}\u{200b}x".into(),
    };
    assert_eq!(
        approval_line(&hidden),
        "The terminal: the system default → /bin/sh\\u{202e}\\u{200b}x"
    );
}

#[gpui_kit::test]
fn failed_install_keeps_wai_open(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx, Settings::default());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("wai.zip");
    std::fs::write(&file, b"abd").unwrap();
    workspace.update(cx, |w, _| w.update = staged(&file, &"0".repeat(64)));

    cx.update(|window, cx| workspace.update(cx, |w, cx| w.install_update(window, cx)));
    cx.run_until_parked();
    let status = workspace.read_with(cx, |w, _| w.update.clone());
    let crate::update::UpdateStatus::NotInstalled(msg) = status else {
        panic!("{status:?}")
    };
    assert!(msg.contains("changed on disk"), "{msg}");
    assert!(!cx.cx.update(|app| app.windows().is_empty()));
}

fn status(
    workspace: &Entity<Workspace>,
    agent: &str,
    cx: &mut VisualTestContext,
) -> Option<AgentStatus> {
    workspace.read_with(cx, |w, cx| w.registry.read(cx).status(agent).cloned())
}

/// A launch whose default agent's command waits for an answer runs nothing before it, not
/// even the last approved command; Allow runs the new one.
#[gpui_kit::test]
fn launch_waits_for_the_default_agents_answer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state.json");
    let none = AppState {
        approved: Some(Default::default()),
        ..AppState::default()
    };
    none.save(&state).unwrap();
    let command = fake_settings("--reply other").agents["fake"]
        .command
        .clone();
    let mut settings = Settings::default();
    let config = AgentConfig {
        command: command.clone(),
    };
    settings.agents.insert("antigravity".into(), config);
    settings.default_agent = Some("antigravity".into());
    let (workspace, cx) = open_at(cx, settings, Some(state));
    launch(&workspace, cx);
    assert_eq!(
        question(&workspace, cx),
        Some(format!("Antigravity: agy acp → {command}"))
    );
    assert_eq!(status(&workspace, "antigravity", cx), None);
    click("approval-allow", cx);
    assert!(status(&workspace, "antigravity", cx).is_some());
    // The test's shell.
    click("approval-allow", cx);
    assert_eq!(reply(&workspace, "antigravity", cx), "other");
}

/// The same on a switch of the default; Don't allow runs the last approved command.
#[gpui_kit::test]
fn switch_waits_for_the_default_agents_answer(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let settings = Settings {
        default_agent: None,
        ..fake_settings("")
    };
    let (workspace, cx) = open(cx, settings);
    let dir = tempfile::tempdir().unwrap();
    let (_, file) = fake_file("--reply other");
    edit_user_file(&workspace, dir.path(), &file, cx);
    assert!(question(&workspace, cx).is_some());
    assert_eq!(status(&workspace, "fake", cx), None);
    click("approval-deny", cx);
    assert!(status(&workspace, "fake", cx).is_some());
    assert_eq!(reply(&workspace, "fake", cx), "Hello from fake agent");
}

/// A declined value is not asked about again this run, unless its agent becomes the default;
/// the next launch asks again.
#[gpui_kit::test]
fn declined_value_waits_for_the_next_launch(
    cx: &mut TestAppContext,
    relaunch: &mut TestAppContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state.json");
    // From before approvals: the first launch approves today's command.
    AppState::default().save(&state).unwrap();
    let settings = Settings {
        default_agent: None,
        ..fake_settings("")
    };
    let (workspace, cx) = open_at(cx, settings, Some(state.clone()));
    launch(&workspace, cx);
    let (new, _) = fake_file("--reply other");
    let file = format!("[agents.fake]\ncommand = '''{new}'''\n");
    edit_user_file(&workspace, dir.path(), &file, cx);
    assert!(question(&workspace, cx).is_some());
    click("approval-deny", cx);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.change_setting(Change::ThemeMode(ThemeChoice::Light), window, cx);
            w.reload_settings(window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(question(&workspace, cx), None);
    let chosen = format!("default_agent = \"fake\"\n{file}");
    edit_user_file(&workspace, dir.path(), &chosen, cx);
    assert!(question(&workspace, cx).is_some());
    click("approval-deny", cx);

    relaunch.executor().allow_parking();
    let (settings, _) = Settings::load(dir.path(), None).unwrap();
    let (workspace, cx) = open_at(relaunch, settings, Some(state));
    launch(&workspace, cx);
    assert_eq!(question(&workspace, cx), Some(format!("fake (new): {new}")));
}

/// A command or shell edited on the screen is asked about before anything is written: Allow
/// writes it, once and with no second question; Don't allow writes nothing.
fn screen_edit_asks_first(change: Change, allow: bool, cx: &mut TestAppContext) {
    let (workspace, cx, dir) = live(cx, fake_settings(""), None);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.change_setting(change, window, cx)));
    assert!(question(&workspace, cx).is_some());
    let file = dir.path().join("settings.toml");
    assert!(!file.exists(), "nothing is written before the answer");
    click(
        if allow {
            "approval-allow"
        } else {
            "approval-deny"
        },
        cx,
    );
    if allow {
        wait_until(cx, "the reload", |cx| {
            workspace.read_with(cx, |w, _| w.applied == 1)
        });
    }
    // Past the debounce: a second batch would show up as a second apply.
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
    assert_eq!(question(&workspace, cx), None);
    assert_eq!(file.exists(), allow);
    workspace.read_with(cx, |w, _| assert_eq!(w.applied, usize::from(allow)));
}

#[gpui_kit::test]
fn allowed_screen_edit_is_written_once(cx: &mut TestAppContext) {
    let (command, _) = fake_file("--reply other");
    let agent = "fake".into();
    screen_edit_asks_first(Change::AgentCommand { agent, command }, true, cx);
}

#[gpui_kit::test]
fn declined_screen_edit_writes_nothing(cx: &mut TestAppContext) {
    screen_edit_asks_first(Change::Shell(Some("/bin/other".into())), false, cx);
}

#[gpui_kit::test]
fn hand_edited_command_asks_before_running(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = live(cx, fake_settings(""), None);
    let old = fake_settings("").agents["fake"].command.clone();
    let (new, file) = fake_file("--reply other");
    std::fs::write(dir.path().join("settings.toml"), file).unwrap();
    wait_until(cx, "the question", |cx| question(&workspace, cx).is_some());
    assert_eq!(
        question(&workspace, cx).unwrap(),
        format!("fake: {old} → {new}")
    );
    assert_eq!(reply(&workspace, "fake", cx), "Hello from fake agent");
}

#[gpui_kit::test]
fn declined_command_never_runs(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state.json");
    // From before approvals: the first launch approves today's command.
    AppState::default().save(&state).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.clone()));
    launch(&workspace, cx);
    let (new, file) = fake_file("--reply other");
    edit_user_file(&workspace, dir.path(), &file, cx);
    assert!(question(&workspace, cx).is_some());
    click("approval-deny", cx);
    assert_eq!(question(&workspace, cx), None);
    let file_text = std::fs::read_to_string(dir.path().join("settings.toml")).unwrap();
    assert_eq!(file_text, file, "nothing is written");
    let old = fake_settings("").agents["fake"].command.clone();
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.registry.read(cx).command("fake"), Some(old.as_str()))
    });
    assert!(!AppState::load(&state).approved.unwrap().contains(&new));

    relaunch.executor().allow_parking();
    let (settings, _) = Settings::load(dir.path(), None).unwrap();
    let (workspace, cx) = open_at(relaunch, settings, Some(state.clone()));
    launch(&workspace, cx);
    assert_eq!(question(&workspace, cx), Some(format!("fake (new): {new}")));
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.registry.read(cx).command("fake"), None);
        assert_eq!(w.registry.read(cx).status("fake"), None, "never started");
    });
    assert!(!AppState::load(&state).approved.unwrap().contains(&new));
}

#[gpui_kit::test]
fn allowed_command_is_remembered(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state.json");
    // From before approvals: the first launch approves today's command.
    AppState::default().save(&state).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(state.clone()));
    launch(&workspace, cx);
    let (new, file) = fake_file("--reply other");
    edit_user_file(&workspace, dir.path(), &file, cx);
    click("approval-allow", cx);
    assert_eq!(question(&workspace, cx), None);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.registry.read(cx).command("fake"), Some(new.as_str()))
    });
    assert!(AppState::load(&state).approved.unwrap().contains(&new));

    relaunch.executor().allow_parking();
    let (settings, _) = Settings::load(dir.path(), None).unwrap();
    let (workspace, cx) = open_at(relaunch, settings, Some(state));
    launch(&workspace, cx);
    assert_eq!(question(&workspace, cx), None);
    assert_eq!(reply(&workspace, "fake", cx), "other");
}

/// A launch whose `state.json` holds `text` (`None`: there is none) approves only the
/// built-ins: it asks for the user's own command.
fn asks_without_a_state(text: Option<&str>, cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state.json");
    if let Some(text) = text {
        std::fs::write(&state, text).unwrap();
    }
    let settings = fake_settings("--reply mine");
    let command = settings.agents["fake"].command.clone();
    let (workspace, cx) = open_at(cx, settings, Some(state.clone()));
    launch(&workspace, cx);
    assert_eq!(
        question(&workspace, cx),
        Some(format!("fake (new): {command}"))
    );
    workspace.read_with(cx, |w, cx| {
        assert!(!w.approved.contains(&command));
        assert_eq!(w.registry.read(cx).command("fake"), None);
    });
    assert!(!AppState::load(&state).approved.unwrap().contains(&command));
}

#[gpui_kit::test]
fn missing_state_approves_nothing(cx: &mut TestAppContext) {
    asks_without_a_state(None, cx);
}

#[gpui_kit::test]
fn corrupt_state_approves_nothing(cx: &mut TestAppContext) {
    asks_without_a_state(Some("{"), cx);
}

#[gpui_kit::test]
fn existing_setup_is_seeded(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state.json");
    AppState::default().save(&state).unwrap();
    let settings = fake_settings("--reply mine");
    let command = settings.agents["fake"].command.clone();
    let (workspace, cx) = open_at(cx, settings, Some(state.clone()));
    launch(&workspace, cx);
    assert_eq!(question(&workspace, cx), None);
    workspace.read_with(cx, |w, _| assert!(w.approved.contains(&command)));
    assert!(AppState::load(&state).approved.unwrap().contains(&command));
}

#[gpui_kit::test]
fn unapproved_shell_is_not_used(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the shell is a real process
    let (workspace, cx) = open(cx, Settings::default());
    let before = workspace.read_with(cx, |w, _| w.settings.terminal.shell.clone().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let file = "[terminal]\nshell = \"/bin/other\"\n";
    edit_user_file(&workspace, dir.path(), file, cx);
    assert_eq!(
        question(&workspace, cx),
        Some(format!("The terminal: {before} → /bin/other"))
    );
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.toggle_terminal(&ToggleTerminal, window, cx));
    });
    let shell = workspace.read_with(cx, |w, cx| w.terminal().unwrap().read(cx).shell.clone());
    assert_eq!(shell, Some(before));
}

#[gpui_kit::test]
fn no_adapter_request_when_checks_are_off(cx: &mut TestAppContext) {
    let mut settings = Settings::default();
    settings.updates.check = false;
    settings.agents.insert(
        "npx".into(),
        AgentConfig {
            command: "npx -y @a/b@1.0.0".into(),
        },
    );
    let (workspace, cx) = open(cx, settings);
    workspace.update_in(cx, |w, window, cx| w.check_updates(true, window, cx));
    cx.run_until_parked();
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.registry.read(cx).newer_adapter("npx"), None);
        assert_eq!(w.update, crate::update::UpdateStatus::Idle);
    });
}

#[gpui_kit::test]
fn no_newer_adapter_once_the_pin_catches_up(cx: &mut TestAppContext) {
    let mut settings = Settings::default();
    settings.agents.insert(
        "npx".into(),
        AgentConfig {
            command: "npx -y @a/b@1.2.0".into(),
        },
    );
    let (workspace, cx) = open(cx, settings);
    let registry = workspace.read_with(cx, |w, _| w.registry.clone());
    registry.update(cx, |r, _| r.set_latest("@a/b".into(), Some("1.1.0".into())));
    registry.read_with(cx, |r, _| assert_eq!(r.newer_adapter("npx"), None));
    registry.update(cx, |r, _| r.set_latest("@a/b".into(), Some("1.3.0".into())));
    registry.read_with(cx, |r, _| {
        assert_eq!(r.newer_adapter("npx"), Some("1.3.0".into()))
    });
}

mod account_sync {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::{Arc, Mutex, PoisonError};

    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use wai_account::api::{self, Profile};
    use wai_account::delete::Accounts;
    use wai_account::engine::Sessions;
    use wai_account::gist::{self, Gist, Gists};
    use wai_account::signin::{DeviceCode, Poll};
    use wai_account::store::Stored;
    use wai_ext::{ExtId, ExtStore, Source};
    use wai_settings::Settings;

    use super::open;
    use crate::account::Backend;
    use crate::workspace::Workspace;

    const KEY: [u8; 32] = [7; 32];

    /// Every gist and session call, and the one gist.
    #[derive(Clone, Default)]
    pub(super) struct Remote {
        calls: Arc<Mutex<Vec<String>>>,
        gist: Arc<Mutex<Option<Gist>>>,
        /// The account server answers `401` for the session.
        ended: bool,
    }

    impl Remote {
        pub(super) fn session_ended() -> Self {
            Self {
                ended: true,
                ..Self::default()
            }
        }

        pub(super) fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }

        fn log(&self, call: &str) {
            let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
            calls.push(call.into());
        }

        fn gist(&self) -> std::sync::MutexGuard<'_, Option<Gist>> {
            self.gist.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    impl Gists for Remote {
        fn find(&self) -> Result<Option<Gist>, gist::Error> {
            self.log("find");
            Ok(self.gist().clone())
        }

        fn create(
            &self,
            files: &BTreeMap<String, String>,
            _public: bool,
        ) -> Result<Gist, gist::Error> {
            self.log("create");
            let made = Gist {
                id: "g1".into(),
                files: files.clone(),
            };
            *self.gist() = Some(made.clone());
            Ok(made)
        }

        fn update(
            &self,
            _: &str,
            files: &BTreeMap<String, Option<String>>,
        ) -> Result<(), gist::Error> {
            self.log("update");
            if let Some(gist) = self.gist().as_mut() {
                for (name, content) in files {
                    match content {
                        Some(c) => gist.files.insert(name.clone(), c.clone()),
                        None => gist.files.remove(name),
                    };
                }
            }
            Ok(())
        }

        fn delete(&self, _: &str) -> Result<(), gist::Error> {
            self.log("delete");
            *self.gist() = None;
            Ok(())
        }
    }

    impl Accounts for Remote {
        fn delete_account(&self, _: &str) -> Result<(), api::Error> {
            self.log("delete account");
            Ok(())
        }
    }

    impl Sessions for Remote {
        fn me(&self, _: &str) -> Result<Profile, api::Error> {
            self.log("me");
            if self.ended {
                return Err(api::Error::SessionEnded);
            }
            Ok(Profile {
                id: 1,
                login: "octocat".into(),
                avatar_url: "https://avatars.example/u/1".into(),
            })
        }
    }

    struct Synced(Remote);

    impl Backend for Synced {
        fn start(&self) -> anyhow::Result<DeviceCode> {
            anyhow::bail!("no sign-in here")
        }

        fn poll(&self, _: &DeviceCode) -> anyhow::Result<Poll> {
            Ok(Poll::Pending)
        }

        fn fetch(&self, _: &str) -> Result<Stored, api::Error> {
            Err(api::Error::Status(500))
        }

        fn sign_out(&self, session: &str) {
            self.0.log(&format!("sign out {session}"));
        }

        fn avatar(&self, _: &str) -> anyhow::Result<Vec<u8>> {
            anyhow::bail!("no avatar here")
        }

        fn gists(&self, _: &str) -> Box<dyn Gists + Send> {
            Box::new(self.0.clone())
        }

        fn sessions(&self) -> Box<dyn Sessions> {
            Box::new(self.0.clone())
        }

        fn accounts(&self) -> Box<dyn Accounts + Send> {
            Box::new(self.0.clone())
        }
    }

    /// GitHub authorizes at the first poll and the server hands out `account` for its token.
    pub(super) struct SignsIn(pub(super) Remote, pub(super) Stored);

    impl Backend for SignsIn {
        fn start(&self) -> anyhow::Result<DeviceCode> {
            Ok(serde_json::from_str(
                crate::settings_view::account::tests::DEVICE,
            )?)
        }

        fn poll(&self, _: &DeviceCode) -> anyhow::Result<Poll> {
            Ok(Poll::Token(self.1.github_token.clone()))
        }

        fn fetch(&self, github_token: &str) -> Result<Stored, api::Error> {
            self.0.log(&format!("fetch {github_token}"));
            Ok(self.1.clone())
        }

        fn sign_out(&self, session: &str) {
            self.0.log(&format!("sign out {session}"));
        }

        fn avatar(&self, _: &str) -> anyhow::Result<Vec<u8>> {
            anyhow::bail!("no avatar here")
        }

        fn gists(&self, _: &str) -> Box<dyn Gists + Send> {
            Box::new(self.0.clone())
        }

        fn sessions(&self) -> Box<dyn Sessions> {
            Box::new(self.0.clone())
        }

        fn accounts(&self) -> Box<dyn Accounts + Send> {
            Box::new(self.0.clone())
        }
    }

    pub(super) fn stored() -> Stored {
        Stored {
            session: "s".into(),
            github_token: "t".into(),
            key: KEY,
            login: "octocat".into(),
            avatar_url: "https://avatars.example/u/1".into(),
        }
    }

    /// Installs `id` (no process) into `config`; `sync` is its `[sync] files`.
    fn install(config: &Path, id: &str, sync: &[&str]) {
        let src = config.join(format!("src-{id}"));
        std::fs::create_dir_all(&src).unwrap();
        let files: Vec<_> = sync.iter().map(|f| format!("{f:?}")).collect();
        let manifest = format!(
            "api = \"1.23\"\nid = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\n[sync]\nfiles = [{}]\n",
            files.join(", ")
        );
        std::fs::write(src.join("wai-extension.toml"), manifest).unwrap();
        let mut store = ExtStore::open(config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        store.commit(staged, Vec::new()).unwrap();
    }

    /// A gist whose `ext.wai-notes` (newer than anything here) carries `config.json`.
    fn seed(remote: &Remote) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.json"), b"{\"from\":\"A\"}").unwrap();
        let declared = vec!["config.json".to_string()];
        let packed = wai_account::extdata::pack("wai-notes", dir.path(), &declared, &KEY);
        let manifest = r#"{"version":1,"items":{"ext.wai-notes":{"changed_at":9000000000000,"hash":"remote"}}}"#;
        let files = [
            ("manifest.json".to_string(), manifest.to_string()),
            ("ext.wai-notes.bin".to_string(), packed.unwrap().blob),
        ];
        *remote.gist() = Some(Gist {
            id: "w1".into(),
            files: files.into_iter().collect(),
        });
    }

    /// A signed-in workspace whose config holds `wai-notes` (synced data) and `wai-plain`.
    pub(super) fn install_into(config: &Path, id: &str, sync: &[&str]) {
        install(config, id, sync);
    }

    pub(super) fn signed_in<'a>(
        cx: &'a mut TestAppContext,
        config: &Path,
        remote: &Remote,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        install(config, "wai-notes", &["config.json"]);
        install(config, "wai-plain", &[]);
        seed(remote);
        let (workspace, cx) = open(cx, Settings::default());
        let backend = Arc::new(Synced(remote.clone()));
        workspace.update(cx, |w, cx| {
            w.user_dir = config.to_path_buf();
            w.account.update(cx, |a, cx| {
                a.backend = backend;
                a.signed_in_as(stored(), cx);
            });
        });
        (workspace, cx)
    }

    pub(super) fn enabled(
        workspace: &Entity<Workspace>,
        id: &str,
        cx: &mut VisualTestContext,
    ) -> bool {
        let id = ExtId::new(id).unwrap();
        workspace.read_with(cx, |w, cx| w.ext_host.read(cx).is_enabled(&id))
    }
}

use account_sync::{Remote, SignsIn, enabled, install_into, signed_in};

#[gpui_kit::test]
fn account_sync_runs_before_extensions_start(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    let remote = Remote::default();
    let (workspace, cx) = signed_in(cx, config.path(), &remote);
    let data = config.path().join("extension-data/wai-notes/config.json");

    // As the app starts a window: the sync, then the extensions.
    workspace.update(cx, |w, cx| {
        w.sync_owner = true;
        w.start_sync(cx);
        w.start_extensions(cx);
    });
    assert!(
        enabled(&workspace, "wai-plain", cx),
        "no synced data: starts now"
    );
    assert!(!enabled(&workspace, "wai-notes", cx), "waits for its data");
    assert!(!data.exists());

    cx.run_until_parked();
    assert_eq!(std::fs::read(&data).unwrap(), b"{\"from\":\"A\"}");
    assert!(
        enabled(&workspace, "wai-notes", cx),
        "starts once its data is written"
    );
    assert!(enabled(&workspace, "wai-plain", cx));
    assert_eq!(remote.calls().first().map(String::as_str), Some("me"));
    assert!(remote.calls().contains(&"find".to_string()));
}

#[gpui_kit::test]
fn account_sync_starts_only_with_the_instance_lock(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    let remote = Remote::default();
    let (workspace, cx) = signed_in(cx, config.path(), &remote);

    // A second wai (no lock) is signed in to the same account: it never syncs.
    workspace.update(cx, |w, cx| {
        assert!(!w.sync_owner);
        w.start_sync(cx);
        w.start_extensions(cx);
    });
    assert!(enabled(&workspace, "wai-notes", cx), "nothing to wait for");
    assert!(enabled(&workspace, "wai-plain", cx));
    cx.run_until_parked();
    workspace.update(cx, |w, cx| w.account.update(cx, |a, cx| a.local_change(cx)));
    cx.run_until_parked();
    assert!(remote.calls().is_empty(), "{:?}", remote.calls());
    assert!(
        !config
            .path()
            .join("extension-data/wai-notes/config.json")
            .exists()
    );
    assert!(!config.path().join("sync.json").exists());
}

#[gpui_kit::test]
fn account_delete_confirms_then_signs_out(cx: &mut TestAppContext) {
    use crate::settings_view::Section;
    use crate::settings_view::account::tests::shows;

    let config = tempfile::tempdir().unwrap();
    let remote = Remote::default();
    let (workspace, cx) = signed_in(cx, config.path(), &remote);
    workspace.update_in(cx, |w, window, cx| {
        w.open_settings(Section::Account, None, window, cx)
    });
    cx.run_until_parked();
    assert!(shows("octocat", cx));

    // Cancel asks nothing of anyone.
    click("settings-account-delete", cx);
    assert!(shows(wai_account::delete::CONFIRM_TITLE, cx));
    assert!(shows(wai_account::delete::CONFIRM_BODY, cx));
    click("settings-account-delete-cancel", cx);
    cx.run_until_parked();
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(remote.calls().is_empty());
    assert!(shows("octocat", cx));

    click("settings-account-delete", cx);
    click("settings-account-delete-confirm", cx);
    cx.run_until_parked();
    assert_eq!(remote.calls(), ["delete account", "find", "delete"]);
    assert!(shows("Sign in with GitHub", cx));
    assert!(!shows("octocat", cx));
    assert!(config.path().exists(), "files on this computer stay");
}

/// Every file under `dir`, recursively, with its bytes.
fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    found
}

#[gpui_kit::test]
fn account_sign_out_revokes_and_clears_both_tokens(cx: &mut TestAppContext) {
    use crate::settings_view::Section;
    use crate::settings_view::account::tests::shows;
    use wai_account::store::Stored;

    let config = tempfile::tempdir().unwrap();
    let settings = config.path().join("settings.toml");
    std::fs::write(&settings, "[appearance]\ntheme = \"dark\"\n").unwrap();
    let remote = Remote::default();
    let (workspace, cx) = signed_in(cx, config.path(), &remote);
    cx.update(|_, cx| account_sync::stored().save(crate::ext_host::secrets(cx)))
        .unwrap();
    workspace.update(cx, |w, cx| {
        w.sync_owner = true;
        w.start_sync(cx);
    });
    cx.run_until_parked();
    let before = std::fs::read(&settings).unwrap();
    workspace.update_in(cx, |w, window, cx| {
        w.open_settings(Section::Account, None, window, cx)
    });
    cx.run_until_parked();
    assert!(shows("octocat", cx));

    click("settings-account-sign-out", cx);
    cx.run_until_parked();

    // Revoked on the server with the stored session.
    assert_eq!(
        remote.calls().last().map(String::as_str),
        Some("sign out s")
    );
    cx.update(|_, cx| {
        let secrets = crate::ext_host::secrets(cx);
        assert_eq!(Stored::load(secrets), None);
        for entry in ["session", "github", "key", "profile"] {
            assert_eq!(secrets.get("account", entry), None, "{entry}");
        }
    });
    assert!(shows("Sign in with GitHub", cx));
    assert!(!shows("octocat", cx));
    assert_eq!(std::fs::read(&settings).unwrap(), before);
}

#[gpui_kit::test]
fn account_session_ended_signs_out_with_message(cx: &mut TestAppContext) {
    use crate::settings_view::Section;
    use crate::settings_view::account::tests::shows;
    use wai_account::store::Stored;

    let config = tempfile::tempdir().unwrap();
    let remote = Remote::session_ended();
    let (workspace, cx) = signed_in(cx, config.path(), &remote);
    cx.update(|_, cx| account_sync::stored().save(crate::ext_host::secrets(cx)))
        .unwrap();
    workspace.update_in(cx, |w, window, cx| {
        w.open_settings(Section::Account, None, window, cx)
    });
    cx.run_until_parked();
    assert!(shows("octocat", cx));

    // The sync asks the server first; it answers 401.
    workspace.update(cx, |w, cx| {
        w.sync_owner = true;
        w.start_sync(cx);
    });
    cx.run_until_parked();

    assert_eq!(remote.calls(), ["me"], "nothing synced after the 401");
    assert!(shows("Your session ended. Sign in again.", cx));
    assert!(shows("Sign in with GitHub", cx));
    assert!(!shows("octocat", cx));
    cx.update(|_, cx| {
        let secrets = crate::ext_host::secrets(cx);
        assert_eq!(Stored::load(secrets), None);
        assert_eq!(secrets.get("account", "session"), None);
        assert_eq!(secrets.get("account", "github"), None);
    });
    workspace.read_with(cx, |w, cx| assert!(!w.account.read(cx).signed_in()));
}

#[gpui_kit::test]
fn account_sign_in_writes_no_secret_under_config(cx: &mut TestAppContext) {
    use crate::settings_view::Section;
    use crate::settings_view::account::tests::shows;
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use wai_account::store::Stored;
    use wai_settings::Settings;

    let config = tempfile::tempdir().unwrap();
    std::fs::write(
        config.path().join("settings.toml"),
        "[appearance]\ntheme = \"dark\"\n",
    )
    .unwrap();
    install_into(config.path(), "wai-notes", &["config.json"]);
    let data = config.path().join("extension-data/wai-notes");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("config.json"), b"{\"a\":1}").unwrap();
    let account = Stored {
        session: "wai-session-scan-me".into(),
        github_token: "gho_github-scan-me".into(),
        key: std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(11)),
        login: "octocat".into(),
        avatar_url: "https://avatars.example/u/1".into(),
    };
    let remote = Remote::default();
    let (workspace, cx) = open(cx, Settings::default());
    let backend = std::sync::Arc::new(SignsIn(remote.clone(), account.clone()));
    workspace.update(cx, |w, cx| {
        // The folder the app reads and writes its config in.
        w.user_dir = config.path().to_path_buf();
        w.sync_owner = true;
        w.account.update(cx, |a, _| a.backend = backend);
    });
    workspace.update_in(cx, |w, window, cx| {
        w.open_settings(Section::Account, None, window, cx)
    });
    cx.run_until_parked();

    // The whole sign-in: device page, GitHub's poll, the server's session and key.
    click("settings-account-sign-in", cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(6));
    cx.run_until_parked();
    assert!(shows("octocat", cx));
    assert!(
        remote
            .calls()
            .contains(&"fetch gho_github-scan-me".to_string())
    );
    cx.update(|_, cx| {
        let stored = Stored::load(crate::ext_host::secrets(cx));
        assert_eq!(
            stored.as_ref(),
            Some(&account),
            "kept in the credential store"
        );
    });
    // The sign-in started the sync, which wrote into the config folder.
    assert!(
        remote.calls().contains(&"create".to_string()),
        "{:?}",
        remote.calls()
    );
    assert!(config.path().join("sync.json").exists());

    let key_b64 = STANDARD.encode(account.key);
    let secrets: [(&str, &[u8]); 4] = [
        ("session", account.session.as_bytes()),
        ("GitHub token", account.github_token.as_bytes()),
        ("key (base64)", key_b64.as_bytes()),
        ("key (raw)", &account.key),
    ];
    let files = files_under(config.path());
    assert!(files.len() > 3, "{} files", files.len());
    for (path, bytes) in files {
        for (what, secret) in secrets {
            assert!(
                !bytes.windows(secret.len()).any(|w| w == secret),
                "{} holds the {what}",
                path.display()
            );
        }
    }
}

#[cfg(unix)]
fn emit_worktree(
    workspace: &Entity<Workspace>,
    action: crate::settings_view::worktrees::WorktreeAction,
    cx: &mut VisualTestContext,
) {
    let view = workspace.read_with(cx, |w, _| w.settings_view().expect("Settings is open"));
    view.update(cx, |_, cx| {
        cx.emit(crate::settings_view::SettingsEvent::Worktree(action))
    });
    cx.run_until_parked();
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_page_lists_within_two_seconds(cx: &mut TestAppContext) {
    use crate::settings_view::Section;
    use gpui_kit::test::TestWindowExt as _;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::worktrees::tests::repo_with_worktrees(tmp.path());
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, Settings::default());
    workspace.update_in(cx, |w, window, cx| {
        w.project = repo.clone();
        w.open_settings(Section::Worktrees, None, window, cx)
    });
    click("settings-nav-worktrees", cx);
    wait_until(cx, "the worktree rows", |cx| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window
                .try_find(gpui_kit::ElementId::Name("wt-row-a".into()))
                .is_some()
        })
    });
    for n in ["a", "b", "c"] {
        let id = gpui_kit::ElementId::Name(format!("wt-row-{n}").into());
        assert!(cx.update(|window, _| window.try_find(id).is_some()));
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_open_in_terminal_opens_a_tab_in_the_worktree(cx: &mut TestAppContext) {
    use crate::settings_view::{Section, worktrees::WorktreeAction};
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, Settings::default());
    let dir = tempfile::tempdir().unwrap();
    workspace.update_in(cx, |w, window, cx| {
        w.open_settings(Section::Worktrees, None, window, cx)
    });
    emit_worktree(&workspace, WorktreeAction::Terminal(dir.path().into()), cx);
    workspace.read_with(cx, |w, cx| {
        assert!(w.settings_view().is_none(), "Settings closed");
        assert_eq!(w.terminals.len(), 1);
        assert_eq!(w.terminals[0].view.read(cx).cwd, dir.path());
        assert!(w.tool_form(crate::tools::Tool::Terminal, cx).is_some());
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_go_to_its_session_shows_the_session(cx: &mut TestAppContext) {
    use crate::settings_view::{Section, worktrees::WorktreeAction};
    let (workspace, cx) = crate::sidebar::tests::with_sessions(3, cx);
    let root = std::path::PathBuf::from("/wt/dock");
    let head = |root: &Path| crate::git::Head {
        root: root.into(),
        folder: "/wt".into(),
        branch: None,
        worktree: true,
    };
    let (older, newer, other) = workspace.read_with(cx, |w, _| {
        (
            w.sessions[0].clone(),
            w.sessions[1].clone(),
            w.sessions[2].clone(),
        )
    });
    let now = Instant::now();
    older.update(cx, |s, _| {
        s.head = Some(head(&root));
        s.since = Some(now - Duration::from_secs(60));
    });
    newer.update(cx, |s, _| {
        s.head = Some(head(&root));
        s.since = Some(now);
    });
    other.update(cx, |s, _| {
        s.head = Some(head(Path::new("/wt/other")));
        s.since = Some(now + Duration::from_secs(60));
    });
    workspace.update_in(cx, |w, window, cx| {
        w.open_settings(Section::Worktrees, None, window, cx)
    });
    emit_worktree(&workspace, WorktreeAction::GoToSession(root), cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.settings_view().is_none(), "Settings closed");
        assert!(
            matches!(&w.panes[w.focused_pane], Pane::Session(s) if s == &newer),
            "the most recently active session on the worktree is shown"
        );
    });
}

/// Opens Settings on the worktrees of a fresh repository and waits for the rows.
#[cfg(unix)]
fn worktrees_listed(
    cx: &mut TestAppContext,
) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    use crate::settings_view::Section;
    use gpui_kit::test::TestWindowExt as _;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::worktrees::tests::repo_with_worktrees(tmp.path());
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, Settings::default());
    workspace.update_in(cx, |w, window, cx| {
        w.project = repo;
        w.open_settings(Section::Worktrees, None, window, cx)
    });
    click("settings-nav-worktrees", cx);
    wait_until(cx, "the worktree rows", |cx| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window
                .try_find(gpui_kit::ElementId::Name("wt-row-a".into()))
                .is_some()
        })
    });
    (workspace, cx, tmp)
}

#[cfg(unix)]
fn wt_row(name: &str, cx: &mut VisualTestContext) -> bool {
    use gpui_kit::test::TestWindowExt as _;
    let id = gpui_kit::ElementId::Name(format!("wt-row-{name}").into());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
}

#[cfg(unix)]
fn ask_delete(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) {
    let path = workspace.read_with(cx, |w, _| w.project.join(".worktrees").join(name));
    let path = path.canonicalize().unwrap_or(path);
    emit_worktree(
        workspace,
        crate::settings_view::worktrees::WorktreeAction::Delete(path),
        cx,
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_delete_asks_with_the_dialog_words(cx: &mut TestAppContext) {
    use crate::settings_view::account::tests::shows;
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    ask_delete(&workspace, "a", cx);
    assert!(shows("Delete a?", cx));
    assert!(shows(crate::worktrees::DELETE_BODY, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_delete_blocked_opens_no_dialog(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    // `b` holds an uncommitted file; `a` is clean and merged, and here a session uses it.
    workspace.update(cx, |w, _| {
        if let Some(crate::worktrees::Page::Listed { rows, .. }) = &mut w.worktrees.page {
            rows.iter_mut()
                .filter(|r| r.name == "a")
                .for_each(|r| r.used = true);
        }
    });
    for name in ["b", "a"] {
        ask_delete(&workspace, name, cx);
        cx.run_until_parked();
        assert!(
            !cx.update(|window, cx| window.has_active_dialog(cx)),
            "{name}"
        );
        let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees").join(name));
        assert!(dir.exists(), "{name}");
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_delete_removes_the_worktree_and_row(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees/a"));
    ask_delete(&workspace, "a", cx);
    click("confirm", cx);
    wait_until(cx, "the row to go", |cx| !wt_row("a", cx));
    assert!(!dir.exists());
    assert!(wt_row("b", cx) && wt_row("c", cx));
    let project = workspace.read_with(cx, |w, _| w.project.clone());
    let branches = crate::git::tests::git(&project, &["branch", "--list", "wai/a"]);
    assert!(branches.trim().is_empty(), "the merged branch goes with it");
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_delete_cancel_changes_nothing(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees/a"));
    ask_delete(&workspace, "a", cx);
    click("cancel", cx);
    cx.run_until_parked();
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(dir.exists());
    assert!(wt_row("a", cx));
    assert!(cx.update(|window, cx| window.notifications(cx).is_empty()));
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_refused_delete_shows_a_toast(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    let dir = workspace.read_with(cx, |w, _| w.project.join(".worktrees/a"));
    // untracked after the read: the page still lists `a` as clean
    std::fs::write(dir.join("late.txt"), "x").unwrap();
    ask_delete(&workspace, "a", cx);
    click("confirm", cx);
    wait_until(cx, "the toast", |cx| {
        cx.update(|window, cx| !window.notifications(cx).is_empty())
    });
    assert!(dir.exists());
    assert!(wt_row("a", cx));
}

#[cfg(unix)]
fn project_file(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> PathBuf {
    workspace.read_with(cx, |w, _| w.project.join(".wai/settings.toml"))
}

#[cfg(unix)]
fn type_setting(workspace: &Entity<Workspace>, ix: usize, text: &str, cx: &mut VisualTestContext) {
    let view = workspace.read_with(cx, |w, _| w.settings_view().unwrap());
    cx.update(|window, _| window.activate_window());
    crate::settings_view::worktrees::tests::type_into(&view, ix, text, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_enter_writes_the_project_file(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    type_setting(&workspace, 0, " .env , config/*.json,, ", cx);
    let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap();
    assert!(
        text.contains("copy = [\".env\", \"config/*.json\"]"),
        "{text}"
    );
    let config = workspace.read_with(cx, |w, _| w.worktrees.config.clone().unwrap());
    assert_eq!(config.copy, [".env", "config/*.json"]);
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_page_edit_in_a_subfolder_lands_in_the_main_checkout(cx: &mut TestAppContext) {
    use crate::settings_view::Section;
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::worktrees::tests::repo_with_worktrees(tmp.path());
    let sub = repo.join("sub");
    std::fs::create_dir(&sub).unwrap();
    let sub = canonical(&sub);
    cx.executor().allow_parking();
    let (workspace, cx) = open(cx, Settings::default());
    workspace.update_in(cx, |w, window, cx| {
        w.project = sub.clone();
        w.open_settings(Section::Worktrees, None, window, cx)
    });
    click("settings-nav-worktrees", cx);
    wait_until(cx, "the worktree rows", |cx| wt_row("a", cx));
    emit_worktree(
        &workspace,
        crate::settings_view::worktrees::WorktreeAction::Save(Change::WorktreeCopy(vec![
            ".env".into(),
        ])),
        cx,
    );
    let text = std::fs::read_to_string(repo.join(".wai/settings.toml")).unwrap();
    assert!(text.contains("copy = [\".env\"]"), "{text}");
    assert!(
        !sub.join(".wai").exists(),
        "nothing written under the subfolder"
    );
    // What a new worktree reads: the settings of the repository root.
    let root = crate::git::repo(&sub).unwrap().root;
    let config = wai_settings::worktree::read(&root).unwrap();
    assert_eq!(config.copy, [".env"]);
    let shown = workspace.read_with(cx, |w, _| w.worktrees.config.clone().unwrap());
    assert_eq!(shown.copy, [".env"]);
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_saving_a_script_approves_it(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    let main = workspace.read_with(cx, |w, _| w.main_checkout());
    assert!(!workspace.read_with(cx, |w, _| w.script_approved(&main, "pnpm install")));
    type_setting(&workspace, 1, "pnpm install", cx);
    type_setting(&workspace, 2, "git push", cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.script_approved(&main, "pnpm install"));
        assert!(w.script_approved(&main, "git push"));
        assert!(!w.script_approved(&main, "rm -rf /"));
        assert_eq!(w.worktrees.approved, (true, true));
    });
    for id in ["wt-note-Setup script", "wt-note-Archive script"] {
        let note = crate::settings_view::worktrees::tests::find(id, cx).expect("a note");
        assert_eq!(note.label(), Some("Approved by you"));
    }
    // It survives a restart: the state file carries it.
    let state = _tmp.path().join("state.json");
    workspace.update(cx, |w, cx| {
        w.state_path = Some(state.clone());
        w.save_state(cx);
    });
    let saved = AppState::load(&state);
    assert!(saved.approved_scripts[&main].contains("pnpm install"));
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_switch_writes_remove_on_archive(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    click("wt-remove-switch", cx);
    let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap();
    assert!(text.contains("remove_on_archive = true"), "{text}");
    click("wt-remove-switch", cx);
    let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap_or_default();
    assert!(!text.contains("remove_on_archive"), "{text}");
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_popup_writes_remove_merged_after_days(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    click("wt-cleanup", cx);
    crate::settings_view::worktrees::tests::pick("After 7 days", cx);
    let text = std::fs::read_to_string(project_file(&workspace, cx)).unwrap();
    assert!(text.contains("remove_merged_after_days = 7"), "{text}");
    workspace.read_with(cx, |w, _| {
        assert_eq!(
            w.worktrees.config.clone().unwrap().remove_merged_after_days,
            Some(7)
        );
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_disk_change_shows_within_two_seconds(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    let file = project_file(&workspace, cx);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        "[worktree]\nsetup = \"make\"\nremove_merged_after_days = 14\n",
    )
    .unwrap();
    disk_event(&workspace, vec![file], cx);
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        let c = w.worktrees.config.clone().unwrap();
        assert_eq!(c.setup.as_deref(), Some("make"));
        assert_eq!(c.remove_merged_after_days, Some(14));
        assert!(!w.worktrees.approved.0, "typed elsewhere: not approved");
    });
    let view = workspace.read_with(cx, |w, _| w.settings_view().unwrap());
    cx.update(|window, cx| window.render_frame(cx));
    let shown = view.read_with(cx, |v, cx| v.wt.inputs[1].read(cx).value().to_string());
    assert_eq!(shown, "make");
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_bad_project_file_shows_a_toast(cx: &mut TestAppContext) {
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    let file = project_file(&workspace, cx);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let bad = "[worktree\nsetup = ";
    std::fs::write(&file, bad).unwrap();
    type_setting(&workspace, 1, "make", cx);
    let said = label("toast-words", cx).expect("a toast");
    assert!(said.contains("Could not save settings"), "{said}");
    assert!(said.contains(".wai/settings.toml"), "{said}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        bad,
        "the bytes stay"
    );
    let main = workspace.read_with(cx, |w, _| w.main_checkout());
    assert!(!workspace.read_with(cx, |w, _| w.script_approved(&main, "make")));
}

#[cfg(unix)]
#[gpui_kit::test]
fn wt_show_in_finder_reveals_the_worktree_folder(cx: &mut TestAppContext) {
    use crate::settings_view::worktrees::tests::{menu, pick};
    let (workspace, cx, _tmp) = worktrees_listed(cx);
    menu("a", cx);
    pick("Show in Finder", cx);
    let want = workspace.read_with(cx, |w, _| canonical(&w.project.join(".worktrees/a")));
    let got = workspace.read_with(cx, |w, _| w.revealed.clone());
    assert_eq!(got, [want]);
}
