//! The scripted runs and the offscreen captures (`WAI_SHOT*`) of `demo` and `screenshot` builds.

#[cfg(feature = "screenshot")]
use std::path::PathBuf;
use std::time::Duration;

#[cfg(feature = "screenshot")]
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

#[cfg(feature = "demo")]
use super::NewSession;
#[cfg(feature = "screenshot")]
use super::OpenPalette;
#[cfg(feature = "screenshot")]
use crate::settings_view::Section;
#[cfg(feature = "demo")]
use crate::workspace::Workspace;

/// Opens the first extension panel as a tool (`WAI_SHOT_PANEL`).
#[cfg(feature = "demo")]
pub(super) fn open_first_panel(
    window: AnyWindowHandle,
    workspace: &Entity<Workspace>,
    cx: &mut AsyncApp,
) {
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| {
                let first = w.ext_host.read(cx).panels().first();
                if let Some(panel) = first.map(|p| p.view.entity_id()) {
                    w.open_tool(crate::tools::Tool::Ext(panel), window, cx);
                }
            });
        })
        .ok();
}

/// Scripted run (screen locked, no keyboard): after 2 s, opens a session and types `prompt`.
#[cfg(feature = "demo")]
pub(super) fn send_prompt(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    prompt: String,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        executor.timer(Duration::from_secs(2)).await;
        window
            .update(cx, |_, window, cx| {
                window.dispatch_action(Box::new(NewSession), cx)
            })
            .ok();
        // ponytail: a script-only wait; the product never polls.
        while workspace.read_with(cx, |w, _| w.panes[0].draft().is_none()) {
            executor.timer(Duration::from_millis(50)).await;
        }
        window
            .update(cx, |_, window, cx| type_text(&prompt, window, cx))
            .ok();
    })
    .detach();
}

/// Scripted run (`WAI_SHOT_OPEN=<files>`): after 1 s, opens `files` (comma-separated, relative
/// to the project) in the editor, the one read last focused; each logs its main-thread time.
#[cfg(feature = "demo")]
pub(super) fn open_files(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    files: String,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(1)).await;
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| {
                    for file in files.split(',') {
                        w.open_file(w.project.join(file), None, window, cx);
                    }
                })
            })
            .ok();
    })
    .detach();
}

/// Scripted run: shows the terminal and types `command` and Enter into it
/// (`WAI_SHOT_TERMINAL=<command>`, after 2 s).
#[cfg(feature = "demo")]
pub(super) async fn run_in_terminal(window: AnyWindowHandle, command: &str, cx: &mut AsyncApp) {
    let executor = cx.background_executor().clone();
    window
        .update(cx, |_, window, cx| {
            // Its key: unlike an action, it reaches a pane that opened but is not drawn yet.
            let key = Keystroke::parse_with_os("ctrl-`", cx.platform_info().os).expect("a key");
            window.dispatch_keystroke(key, cx);
        })
        .ok();
    executor.timer(Duration::from_millis(500)).await;
    window
        .update(cx, |_, window, cx| type_text(command, window, cx))
        .ok();
    executor.timer(Duration::from_millis(500)).await;
}

/// Types `text` and Enter into the focused element, as the keyboard would.
#[cfg(feature = "demo")]
fn type_text(text: &str, window: &mut Window, cx: &mut App) {
    let os = cx.platform_info().os;
    for ch in text.chars() {
        let key = if ch == ' ' {
            "space".into()
        } else {
            ch.to_string()
        };
        let mut keystroke = Keystroke::parse_with_os(&key, os).expect("a typed character");
        keystroke.key_char = Some(ch.to_string());
        window.dispatch_keystroke(keystroke, cx);
    }
    let enter = Keystroke::parse_with_os("enter", os).expect("enter");
    window.dispatch_keystroke(enter, cx);
}

/// Saves the window to `path` and quits, offscreen so it also works with the screen locked.
/// With `WAI_SHOT_PROMPT`, once that turn needs the user (a permission or question card) or ends
/// with an Edits block (fase-2-edits.png); otherwise after 2 s,
/// with the terminal panel shown and `echo wai` run in it.
/// `WAI_SHOT=docs/screens/fase-1-sidebar.png WAI_SHOT_PROMPT=… WAI_SHOT_SIDE=1` with a fake
/// agent run with `--sessions 8 --ask-permission --reply-file …`.
/// `WAI_SHOT_AGENTS=1` (with `WAI_SHOT_PROMPT`): the Agents tab (fase-2-agents.png).
/// `WAI_SHOT_FILES=<dir>`: the Files tab with `<dir>` (relative to the project) expanded, and
/// no terminal (fase-2-files.png).
/// `WAI_SHOT_EDITOR=1` (with `WAI_SHOT_OPEN`): the Files tab with `crates/wai/src` expanded,
/// the terminal under the editor, and the "changed on disk" banner on the active tab.
/// `WAI_SHOT_SEARCH=<query>`: the Search tab with `<query>` searched.
/// `WAI_SHOT_SETTINGS=<page key>[?<search>]`: Settings open on that page (`ai`, `appearance`,
/// `mcp`...), with the search typed.
/// `WAI_SHOT_TEMPLATES=1`: the open template menu (fase-2-templates.png).
/// `WAI_SHOT_SCROLLBACK=<command>`: the terminal scrolled back with a selection
/// (fase-2-terminal.png).
/// `WAI_SHOT_CONSENT=<absolute extension folder>`: the Extensions view with the consent dialog
/// for that folder (fase-3-consent.png).
/// `WAI_SHOT_EXTENSIONS=<id>[:<tab>][@available]`: Settings > Extensions on that extension and tab.
/// `WAI_SHOT_PANEL=1`: the first extension panel's tab, an enabled extension having rendered it
/// (fase-3-panel.png).
/// `WAI_SHOT_PALETTE=1`: the command palette open (fase-3-palette.png).
/// `WAI_SHOT_DRAFT=1`: the new-session draft (fix-draft.png).
/// `WAI_SHOT_TREE=<file.json>` (and `WAI_SHOT_SIZE=<w>x<h>`): that panel tree alone, in a 1320x620 window, drawn as a wide
/// sidebar panel is (see `shot_tree`).
/// `WAI_SHOT_LIFECYCLE=inbox|snoozed`: see `lifecycle_shot`. Light or dark follows the settings'
/// `[theme] mode`, so run it with a throwaway `HOME` whose `.config/wai/settings.toml` holds
/// the fake agent (`--sessions 15`) and the mode.
/// `WAI_SHOT_AGENT_TOOLS=children`: see `agent_tools_shot`, run like `WAI_SHOT_LIFECYCLE` with the
/// fake agent at `--sessions 12` and `WAI_SHOT_SIZE=1512x982`.
/// `WAI_SHOT_SUBAGENTS=running|folded|needs`: see `subagents_shot`, run like `WAI_SHOT_AGENT_TOOLS`
/// with the fake agent at `--sessions 9` and `WAI_SHOT_SIZE=1512x982`.
/// `WAI_SHOT_REVIEW=1`: see `review_shot`, run like `WAI_SHOT_LIFECYCLE` with the fake agent at
/// `--sessions 13`.
/// `WAI_SHOT_SOURCE_CONTROL=staged|menu|pr|failed`: see `source_control_shot`, run like
/// `WAI_SHOT_REVIEW` with the fake agent at `--sessions 16`.
/// `WAI_SHOT_WORKTREES=page|setup`: see `worktrees_shot`, run like `WAI_SHOT_SOURCE_CONTROL` with
/// the fake agent at `--sessions 12`, a throwaway repository and a `gh` on the `PATH`.
/// `WAI_SHOT_HISTORY=1`, with any of the above: the sidebar's History tab.
/// `WAI_SHOT_DRAWER=<part of its title>`, with any of the above that has subagents: that one's
/// drawer over the conversation. `WAI_SHOT_NOTICES=1`: four notices end it, two of a failure.
/// `WAI_SHOT_DRAG=left|center|right`: see `drag_open_row`.
/// `WAI_SHOT_TOAST=1|all`: five toasts, the newest showing alone or, `all`, the pointer over it.
/// `WAI_SHOT_USAGE=52,83`, with any of the above: how much of the 5-hour and of the weekly limit
/// is used; `52,83,near` or `52,83,rejected`: what the agent says of the weekly one.
/// `WAI_SHOT_UPDATE=ready|available|failed`: the update the footer has.
///
/// `WAI_SHOT_UI=<step>,<step>...`: what the pointer and the keys do before the picture is taken, so
/// a hover, a menu or a panel needs no hook of its own. It runs once the scene of the variables
/// above is ready (`WAI_SHOT_TREE` too); with none of them, on the restored window as it opens,
/// without the terminal. 150 ms of frames follow each step:
/// - `hover:<id>`, `click:<id>`, `rclick:<id>` (the secondary button), `dblclick:<id>`,
///   `press:<id>` (the button stays down);
/// - `move:<x>x<y>`: the pointer to that point of the window, in its own pixels; `drag:<x>x<y>`
///   with the button that `press` left down;
/// - `scroll:<id>:<dy>`: the wheel over it, `dy` pixels down, up when negative;
/// - `key:<keystroke>`, as `bind_keys` writes them: `key:cmd-k`, `key:escape`, `key:cmd-,`;
/// - `type:<text>` into what has the focus: no commas, `+` for a space;
/// - `wait:<ms>`: a tooltip shows after 500 ms and a hover card after 600.
///
/// An `<id>` is what the code gives to `.id()`, on an element registered with `.test_support()`:
/// `topbar-review`, or `open#2` for the pair `("open", 2)`. Of several, the first on screen from
/// the top left. One that is not on screen lists those that are on stderr, and the next step runs.
/// The pointer stays where the last step left it, in the picture too.
/// `WAI_SHOT_UI=hover:topbar-review,wait:600` shows that button's tooltip, and
/// `WAI_SHOT_SUBAGENTS=running WAI_SHOT_UI=rclick:open#2` a row's menu.
#[cfg(feature = "screenshot")]
pub(super) fn screenshot(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    path: String,
    cx: &mut App,
) {
    let chat = std::env::var("WAI_SHOT_PROMPT").is_ok();
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        executor.timer(Duration::from_secs(2)).await;
        if chat {
            let needs_you = |w: &Workspace, cx: &App| {
                w.panes[0].session().is_some_and(|s| {
                    let model = &s.read(cx).model;
                    model.state == crate::chat::TurnState::NeedsYou
                        || (model.state == crate::chat::TurnState::Idle
                            && (model.items.iter()).any(|i| {
                                matches!(
                                    i,
                                    crate::chat::ChatItem::Edits { .. }
                                        | crate::chat::ChatItem::Agent { .. }
                                )
                            }))
                })
            };
            while !workspace.read_with(cx, needs_you) {
                executor.timer(Duration::from_millis(50)).await;
            }
            // `WAI_SHOT_SIDE`: the first history row opens to the side (fase-1-sidebar.png).
            if std::env::var("WAI_SHOT_SIDE").is_ok() {
                for _ in 0..80 {
                    if workspace.read_with(cx, |w, _| !w.history_rows().is_empty()) {
                        break;
                    }
                    executor.timer(Duration::from_millis(50)).await;
                }
                window
                    .update(cx, |_, window, cx| {
                        workspace.update(cx, |w, cx| {
                            if let Some(row) = w.history_rows().first().map(|&row| row.clone()) {
                                w.resume(&row, true, window, cx);
                            }
                        })
                    })
                    .ok();
                executor.timer(Duration::from_millis(500)).await;
            }
            // `WAI_SHOT_SPLIT`: a second session beside the first.
            if std::env::var("WAI_SHOT_SPLIT").is_ok() {
                window
                    .update(cx, |_, window, cx| {
                        workspace.update(cx, |w, cx| {
                            if let Some(agent) = w.default_agent() {
                                w.start_session(agent, None, true, None, window, cx);
                            }
                            // The first session beside the new one.
                            if let Some(first) = w.sessions.first().cloned() {
                                w.show(first, true, window, cx);
                            }
                        })
                    })
                    .ok();
                executor.timer(Duration::from_secs(3)).await;
            }
            // `WAI_SHOT_AGENTS`: Room (all session cards).
            if std::env::var("WAI_SHOT_AGENTS").is_ok() {
                window
                    .update(cx, |_, window, cx| {
                        workspace.update(cx, |w, cx| {
                            w.show_place(crate::workspace::Place::Room, window, cx);
                        })
                    })
                    .ok();
                executor.timer(Duration::from_millis(500)).await;
            }
        } else if std::env::var("WAI_SHOT_EDITOR").is_ok() {
            executor.timer(Duration::from_secs(1)).await;
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| {
                        w.open_tool(crate::tools::Tool::Files, window, cx);
                        for dir in ["crates", "crates/wai", "crates/wai/src"] {
                            let dir = w.project.join(dir);
                            w.files.update(cx, |files, cx| files.toggle(dir, cx));
                        }
                    });
                })
                .ok();
            run_in_terminal(window, "echo wai", cx).await;
            workspace.update(cx, |w, cx| {
                for pane in &w.panes {
                    if let crate::workspace::Pane::Editor(pane) = pane {
                        let tab = pane.read(cx).tabs[pane.read(cx).active].clone();
                        tab.update(cx, |tab, cx| {
                            tab.disk_changed = true;
                            tab.dirty = true;
                            cx.notify();
                        });
                    }
                }
            });
            executor.timer(Duration::from_millis(500)).await;
        } else if let Ok(query) = std::env::var("WAI_SHOT_SEARCH") {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| {
                        w.search_project(&crate::app::SearchProject, window, cx);
                        w.search
                            .update(cx, |search, cx| search.type_query(&query, window, cx));
                    })
                })
                .ok();
            executor.timer(Duration::from_secs(1)).await;
        } else if let Ok(spec) = std::env::var("WAI_SHOT_SETTINGS") {
            let (key, query) = spec.split_once('?').unwrap_or((&spec, ""));
            let section = crate::settings_view::NAV
                .iter()
                .flat_map(|(_, sections)| sections.iter().copied())
                .find(|s| s.key() == key)
                .unwrap_or(crate::settings_view::Section::Ai);
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| {
                        w.open_settings(section, None, window, cx);
                        if let Some(view) = w.settings_view() {
                            view.update(cx, |v, cx| {
                                v.search.update(cx, |s, cx| s.set_value(query, window, cx))
                            });
                        }
                    })
                })
                .ok();
            executor.timer(Duration::from_secs(2)).await;
        } else if std::env::var("WAI_SHOT_TEMPLATES").is_ok() {
            // `WAI_SHOT_TEMPLATES=1`: the "New from template" menu open (fase-2-templates.png).
            window
                .update(cx, |_, window, cx| {
                    window.draw(cx).clear(cx);
                    gpui_kit::test::TestWindowExt::click(window, "sidebar-templates", cx)
                })
                .ok();
            executor.timer(Duration::from_millis(500)).await;
        } else if let Ok(dir) = std::env::var("WAI_SHOT_CONSENT") {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| {
                        let view = w.show_extensions(window, cx);
                        let source = wai_ext::Source::Folder(dir.into());
                        view.update(cx, |v, cx| v.review(source, None, window, cx));
                    })
                })
                .ok();
            executor.timer(Duration::from_secs(1)).await;
        } else if let Ok(spec) = std::env::var("WAI_SHOT_EXTENSIONS") {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| {
                        let view = w.show_extensions(window, cx);
                        view.update(cx, |v, cx| v.pick(&spec, cx));
                    })
                })
                .ok();
            executor.timer(Duration::from_secs(1)).await;
        } else if std::env::var("WAI_SHOT_REVIEW").is_ok() {
            review_shot((window, workspace.clone()), cx).await;
        } else if let Ok(state) = std::env::var("WAI_SHOT_WORKTREES") {
            worktrees_shot((window, workspace.clone()), &state, cx).await;
        } else if let Ok(state) = std::env::var("WAI_SHOT_SOURCE_CONTROL") {
            source_control_shot((window, workspace.clone()), &state, cx).await;
        } else if std::env::var("WAI_SHOT_AGENT_TOOLS").is_ok_and(|kind| kind == "children") {
            agent_tools_shot((window, workspace.clone()), cx).await;
        } else if let Ok(kind) = std::env::var("WAI_SHOT_SUBAGENTS") {
            subagents_shot((window, workspace.clone()), &kind, cx).await;
        } else if let Ok(kind) = std::env::var("WAI_SHOT_LIFECYCLE") {
            lifecycle_shot((window, workspace.clone()), &kind, cx).await;
        } else if let Ok(kind) = std::env::var("WAI_SHOT_DIALOG") {
            // The clone sheet lives in a draft: open one first.
            if kind.starts_with("clone") {
                window
                    .update(cx, |_, window, cx| {
                        window.dispatch_action(Box::new(NewSession), cx)
                    })
                    .ok();
                while workspace.read_with(cx, |w, _| w.panes[0].draft().is_none()) {
                    executor.timer(Duration::from_millis(50)).await;
                }
                window
                    .update(cx, |_, window, cx| {
                        let draft = workspace.read(cx).panes[0].draft().cloned();
                        if let Some(draft) = draft {
                            draft.update(cx, |d, cx| d.clone_dialog(window, cx));
                        }
                    })
                    .ok();
                executor.timer(Duration::from_millis(500)).await;
                if kind == "clone-error" {
                    window
                        .update(cx, |_, window, cx| {
                            window.draw(cx).clear(cx);
                            gpui_kit::test::TestWindowExt::click(window, "clone-choose", cx)
                        })
                        .ok();
                }
            }
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| match kind.as_str() {
                        "confirm" => w.confirm(
                            "This session is still working".into(),
                            "Archiving it stops its turn. Archive it anyway?",
                            "Archive",
                            |_, _, _| {},
                            window,
                            cx,
                        ),
                        "elsewhere" => {
                            let summary = wai_agent::SessionSummary {
                                id: "shot".into(),
                                cwd: w.project.clone(),
                                title: Some("Palette fuzzy ranking".into()),
                                updated_at: None,
                            };
                            w.warn_elsewhere(summary, |_, _, _| {}, window, cx)
                        }
                        "approval" => {
                            let approval = wai_settings::Approval::Shell {
                                old: None,
                                new: "/opt/homebrew/bin/fish".into(),
                            };
                            w.ask_approval(vec![approval], window, cx)
                        }
                        _ => {}
                    })
                })
                .ok();
            executor.timer(Duration::from_millis(800)).await;
        } else if std::env::var("WAI_SHOT_EMPTY").is_ok() {
            // `WAI_SHOT_EMPTY=1`: the empty pane once the agent is ready (the first-run card), or
            // with an agent whose CLI is missing (its not-installed card).
            executor.timer(Duration::from_secs(2)).await;
        } else if let Ok(toasts) = std::env::var("WAI_SHOT_TOAST") {
            window
                .update(cx, |_, window, cx| {
                    use crate::campo::toast;
                    let notes = [
                        toast::needs_you("Fix flaky ext_host tests needs you", cx)
                            .message("Claude wants to edit 2 files.")
                            .autohide(false),
                        toast::warn("At most 8 terminals", cx)
                            .message("Close one to open another.")
                            .autohide(false),
                        toast::fail("Could not install Remote", cx)
                            .message("The download failed. Check your network and try again.")
                            .autohide(false),
                        toast::done("Updated Routines to 0.4.0", cx).autohide(false),
                        toast::info("wai 0.34.0 is available", cx)
                            .message("It downloads in the background.")
                            .autohide(false),
                    ];
                    for note in notes {
                        window.push_notification(note, cx);
                    }
                })
                .ok();
            // The newest alone, or with the pointer over it: all of them, in a column.
            if toasts == "all" {
                draw_frames(window, cx).await;
                window
                    .update(cx, |_, window, cx| {
                        use gpui_kit::test::TestWindowExt as _;
                        let over = MouseMoveEvent {
                            position: window.find("toast-words").bounds().center(),
                            pressed_button: None,
                            modifiers: Modifiers::none(),
                        };
                        window.dispatch_event(over.to_platform_input(), cx);
                    })
                    .ok();
            }
        } else if std::env::var("WAI_SHOT_PALETTE").is_ok() {
            window
                .update(cx, |_, window, cx| {
                    window.dispatch_action(Box::new(OpenPalette), cx)
                })
                .ok();
            executor.timer(Duration::from_millis(500)).await;
        } else if std::env::var("WAI_SHOT_PANEL").is_ok() {
            open_first_panel(window, &workspace, cx);
            executor.timer(Duration::from_millis(500)).await;
        } else if let Ok(dir) = std::env::var("WAI_SHOT_FILES") {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| {
                        w.open_tool(crate::tools::Tool::Files, window, cx);
                        let dir = w.project.join(dir);
                        w.files.update(cx, |files, cx| files.toggle(dir, cx));
                    })
                })
                .ok();
            executor.timer(Duration::from_millis(500)).await;
        } else if let Ok(zone) = std::env::var("WAI_SHOT_DRAG") {
            drag_open_row((window, workspace.clone()), &zone, cx).await;
        } else if let Ok(command) = std::env::var("WAI_SHOT_SCROLLBACK") {
            // `WAI_SHOT_SCROLLBACK=<command>`: its output scrolled back 20 lines, one row
            // selected (fase-2-terminal.png).
            run_in_terminal(window, &command, cx).await;
            executor.timer(Duration::from_millis(500)).await;
            workspace.update(cx, |w, cx| {
                if let Some(terminal) = w.terminal() {
                    terminal.update(cx, |t, cx| t.show_history(20, 3, cx));
                }
            });
        } else if std::env::var("WAI_SHOT_DRAFT").is_err() {
            if std::env::var("WAI_SHOT_UI").is_ok() {
                // The restored window as it opens, once the agent is ready.
                executor.timer(Duration::from_secs(2)).await;
            } else {
                run_in_terminal(window, "echo wai", cx).await;
            }
        }
        // `WAI_SHOT_DRAFT=1`: the new-session draft, nothing sent.
        if std::env::var("WAI_SHOT_DRAFT").is_ok() {
            window
                .update(cx, |_, window, cx| {
                    window.dispatch_action(Box::new(NewSession), cx)
                })
                .ok();
            while workspace.read_with(cx, |w, _| w.panes[0].draft().is_none()) {
                executor.timer(Duration::from_millis(50)).await;
            }
            executor.timer(Duration::from_millis(500)).await;
        }
        if std::env::var("WAI_SHOT_HISTORY").is_ok() {
            workspace.update(cx, |w, cx| {
                w.place = crate::workspace::Place::History;
                cx.notify();
            });
        }
        footer_shot(&workspace, cx);
        let focused = workspace.read_with(cx, |w, _| w.panes[w.focused_pane].session().cloned());
        if let Some(session) = focused {
            conversation_shot(&session, cx);
        }
        git_read(&workspace, cx).await;
        draw_frames(window, cx).await;
        if let Ok(steps) = std::env::var("WAI_SHOT_UI") {
            ui_steps(&steps, window, cx).await;
        }
        let image = window.update(cx, |_, window, _| window.render_to_image());
        match image.and_then(|image| Ok(image?.save(&path)?)) {
            Ok(()) => eprintln!("wai: screenshot saved to {path}"),
            Err(e) => eprintln!("wai: screenshot failed: {e}"),
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// `WAI_SHOT_USAGE` and `WAI_SHOT_UPDATE`.
#[cfg(feature = "screenshot")]
fn footer_shot(workspace: &Entity<Workspace>, cx: &mut AsyncApp) {
    use crate::update::{Release, Staged, UpdateStatus};
    use crate::usage::{Level, Limit, RateLimit};
    let limits = [(Limit::FiveHours, 2 * 3600), (Limit::Week, 3 * 24 * 3600)];
    let used = std::env::var("WAI_SHOT_USAGE").unwrap_or_default();
    let levels =
        (limits.into_iter().zip(used.split(','))).filter_map(|((limit, left), percent)| {
            let level = Level {
                percent: percent.parse().ok()?,
                resets_at: Some(crate::lifecycle::unix_now() + left),
            };
            Some((limit, level))
        });
    let status = match used.split(',').nth(2) {
        Some("near") => "allowed_warning",
        Some("rejected") => "rejected",
        _ => "allowed",
    };
    let usage = RateLimit {
        status: status.into(),
        limit: Some(Limit::Week),
        levels: levels.collect(),
        ..Default::default()
    };
    let tag = "v9.0.0".to_string();
    let update = std::env::var("WAI_SHOT_UPDATE").unwrap_or_default();
    let update = match update.as_str() {
        "ready" => UpdateStatus::Ready(Staged {
            tag,
            file: "wai.zip".into(),
            sha256: String::new(),
        }),
        "available" => UpdateStatus::Available {
            release: Release {
                assets: Vec::new(),
                tag,
                page: "https://example.com".into(),
            },
            why: Some("This copy cannot update itself: its folder is read-only".into()),
        },
        "failed" => UpdateStatus::NotInstalled("The disk is full (os error 28)".into()),
        _ => UpdateStatus::Idle,
    };
    workspace.update(cx, |w, cx| {
        w.set_update(update, cx);
        if !usage.levels.is_empty() {
            w.set_rate_limit(usage, cx);
        }
    });
}

/// `WAI_SHOT_NOTICES` and `WAI_SHOT_DRAWER`, on the focused session.
#[cfg(feature = "screenshot")]
fn conversation_shot(session: &Entity<crate::chat::ChatSession>, cx: &mut AsyncApp) {
    use crate::chat::NoticeKind::{Error, Info};
    let notices = std::env::var("WAI_SHOT_NOTICES").is_ok();
    let drawer = std::env::var("WAI_SHOT_DRAWER").ok();
    session.update(cx, |s, cx| {
        if notices {
            s.update_model(cx, |m| {
                m.notice("Cancelled".into(), Info);
                let text = "The agent runs with no sandbox: a command it runs can change any file you can. Settings has a switch for it.";
                m.notice(text.into(), Info);
                m.notice("Could not switch Model: the agent refused it".into(), Error);
                let text = "Agent exited: thread 'main' panicked at src/main.rs:42:9: called `Option::unwrap()` on a `None` value";
                m.notice(text.into(), Error);
            });
        }
        if let Some(title) = drawer {
            let sub = (s.model.subagents.iter()).find(|sub| sub.title.contains(&title));
            let id = sub.map(|sub| sub.id.clone());
            s.open_drawer(id, cx);
        }
    });
}

/// Waits (10 s at most) for `count` resumed sessions, each with its folder's branch: a read that
/// lands later would undo what the hook sets.
#[cfg(feature = "screenshot")]
async fn resumed(workspace: &Entity<Workspace>, count: usize, cx: &mut AsyncApp) {
    for _ in 0..200 {
        let ready = workspace.read_with(cx, |w, cx| {
            w.sessions.len() >= count && w.sessions.iter().all(|s| s.read(cx).head.is_some())
        });
        if ready {
            return;
        }
        let executor = cx.background_executor().clone();
        executor.timer(Duration::from_millis(50)).await;
    }
}

/// Waits (10 s at most) until Git answered what the panes show: a session's branch and changes, a
/// draft's branches.
#[cfg(feature = "screenshot")]
async fn git_read(workspace: &Entity<Workspace>, cx: &mut AsyncApp) {
    for _ in 0..200 {
        let reading = workspace.read_with(cx, |w, cx| {
            w.panes.iter().any(|pane| {
                let session = pane.session().map(|s| s.read(cx));
                // With the branch comes Source control, which reads the changes.
                session.is_some_and(|s| {
                    let sc = s.source_control.as_ref();
                    sc.is_none_or(|sc| !sc.read(cx).loaded())
                }) || pane.draft().is_some_and(|d| d.read(cx).reading)
            })
        });
        if !reading {
            return;
        }
        let executor = cx.background_executor().clone();
        executor.timer(Duration::from_millis(50)).await;
    }
}

/// `WAI_SHOT_TREE`: the panel tree in `json` (the `panel` value an extension sends), on the
/// window's frame, saved to `png` after 1 s; wai quits.
#[cfg(feature = "screenshot")]
struct ShotTree(Entity<crate::ext_panel::ExtPanel>);

#[cfg(feature = "screenshot")]
impl Render for ShotTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_1()
            .py_3()
            .bg(crate::aurora::frame(cx))
            .child(self.0.clone())
    }
}

#[cfg(feature = "screenshot")]
pub(super) fn shot_tree(json: PathBuf, png: String, options: WindowOptions, cx: &mut App) {
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&json).expect("read WAI_SHOT_TREE"))
            .expect("WAI_SHOT_TREE json");
    // `WAI_SHOT_SIZE=<w>x<h>` resizes the window (default 1320x620).
    let (w, h) = (std::env::var("WAI_SHOT_SIZE").ok())
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((1320., 620.));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(w), px(h)),
            cx,
        ))),
        ..options
    };
    let (window, _) = gpui_kit::open_window(options, cx, |_, cx| {
        let panel = cx.new(|_| crate::ext_panel::ExtPanel::new("WayCarbon".into()));
        panel.update(cx, |p, cx| p.set_tree(wai_ext::panel::parse(&value), cx));
        cx.new(|_| ShotTree(panel))
    })
    .expect("open window");
    cx.activate(true);
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        executor.timer(Duration::from_secs(1)).await;
        for _ in 0..3 {
            window
                .update(cx, |_, window, cx| window.draw(cx).clear(cx))
                .ok();
            executor.timer(Duration::from_millis(100)).await;
        }
        if let Ok(steps) = std::env::var("WAI_SHOT_UI") {
            ui_steps(&steps, window, cx).await;
        }
        let image = window.update(cx, |_, window, _| window.render_to_image());
        match image.and_then(|image| Ok(image?.save(&png)?)) {
            Ok(()) => eprintln!("wai: screenshot saved to {png}"),
            Err(e) => eprintln!("wai: screenshot failed: {e}"),
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// `WAI_SHOT_AGENT_TOOLS=children`: twelve resumed fake sessions, three of them opened by "Release
/// notes for 0.34" (one of those opened a fourth), spread over the sidebar's sections.
#[cfg(feature = "screenshot")]
async fn agent_tools_shot(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    cx: &mut AsyncApp,
) {
    use crate::chat::{ChatItem, EditedFile, TurnState};
    use crate::lifecycle::{self, Lifecycle, Preset};
    const COUNT: usize = 12;
    if let Some((w, h)) = (std::env::var("WAI_SHOT_SIZE").ok()).and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        window
            .update(cx, |_, window, _| window.resize(size(px(w), px(h))))
            .ok();
    }
    let executor = cx.background_executor().clone();
    workspace.update(cx, |w, cx| w.start_agent(cx));
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.history_rows().len() >= COUNT) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let rows: Vec<_> = workspace.read_with(cx, |w, _| {
        w.history_rows().into_iter().take(COUNT).cloned().collect()
    });
    for row in &rows {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.resume(row, false, window, cx))
            })
            .ok();
    }
    resumed(&workspace, rows.len(), cx).await;
    executor.timer(Duration::from_millis(4000)).await;
    // (title, seconds since the last change, opener)
    let capture = [
        ("Fix flaky ext_host tests", 42, None),
        ("Release notes for 0.34", 270, None),
        ("Notes: fixes section", 130, Some(1)),
        ("Check the fix links", 60, Some(2)),
        ("Notes: Familiar section", 20, Some(1)),
        ("Notes: extensions section", 180, Some(1)),
        ("Palette fuzzy ranking", 3600, None),
        ("Theme import from Zed", 728, None),
        ("Updater retries on 502", 41 * 60, None),
        ("Routines: weekly digest", 3 * 3600, None),
        ("Bump GPUI to 0.4", 86400, None),
        ("Remote QR pairing", 3 * 86400, None),
    ];
    let edit = |path: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: Some(String::new()),
        new_text: "changed\n".into(),
    };
    let tool = |id: &str, title: &str, kind: &str, status, diffs| {
        ChatItem::Tool(crate::chat::ToolItem {
            id: id.into(),
            title: title.into(),
            kind: kind.into(),
            status,
            text: String::new(),
            diffs,
            locations: Vec::new(),
            first_sight: Vec::new(),
            expanded: false,
            subagent: None,
        })
    };
    let ago = |secs: u64| std::time::Instant::now().checked_sub(Duration::from_secs(secs));
    let tomorrow = lifecycle::preset_until(Preset::Tomorrow, chrono::Local::now())
        .map_or(lifecycle::unix_now() + 86400, |t| t.timestamp());
    let sessions: Vec<_> = workspace.read_with(cx, |w, _| w.sessions.clone());
    let ids: Vec<String> = sessions
        .iter()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()))
        .collect();
    for (ix, (session, (title, secs, opener))) in sessions.iter().zip(capture).enumerate() {
        session.update(cx, |s, cx| {
            s.rename(Some(title.into()), cx);
            s.agent = "claude".into();
            s.since = ago(secs);
            s.opened_by = opener.map(|o: usize| ids[o].clone());
            s.model.state = match ix {
                1 | 2 | 7 => TurnState::Working,
                0 | 4 => TurnState::NeedsYou,
                6 => TurnState::Error("Agent exited".into()),
                _ => TurnState::Idle,
            };
            match ix {
                0 | 4 => {
                    let files: Vec<_> = if ix == 0 {
                        vec![edit("ext_host/mod.rs"), edit("ext_host/tests.rs")]
                    } else {
                        vec![edit("CHANGELOG.md")]
                    };
                    let first = files[0].clone();
                    s.model.items.push(tool(
                        "t0",
                        "Edit",
                        "edit",
                        wai_agent::ToolStatus::InProgress,
                        files,
                    ));
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 1,
                        session: s.id.clone(),
                        tool_call_id: "t0".into(),
                        title: "Edit".into(),
                        diff: Some(first),
                        options: Vec::new(),
                        subagent: None,
                    });
                }
                1 | 2 | 7 => {
                    let doing = match ix {
                        1 => "wai, worktree release-notes",
                        2 => "wai, worktree notes-fixes",
                        _ => "wai, worktree theme-import",
                    };
                    s.model.items.push(tool(
                        "w1",
                        doing,
                        "other",
                        wai_agent::ToolStatus::InProgress,
                        Vec::new(),
                    ));
                }
                3 | 5 | 8 | 9 => {
                    s.model.done = true;
                    let files: &[&str] = match ix {
                        5 => &["CHANGELOG.md"],
                        8 => &["update.rs", "net.rs", "retry.rs"],
                        _ => &[],
                    };
                    if !files.is_empty() {
                        s.model.items = vec![ChatItem::User { text: "Go.".into() }];
                        s.model.items.push(tool(
                            "t5",
                            "Edit",
                            "edit",
                            wai_agent::ToolStatus::Completed,
                            files.iter().map(|f| edit(f)).collect(),
                        ));
                        s.model.items.push(ChatItem::Edits {
                            turn: 0,
                            files: (files.iter().enumerate())
                                .map(|(step, path)| EditedFile {
                                    path: (*path).into(),
                                    steps: vec![step],
                                    reverted: 0,
                                    failed: None,
                                })
                                .collect(),
                        });
                    }
                    if ix == 9 {
                        s.set_pr(
                            Some(wai_settings::PullRequest {
                                number: 41,
                                ..Default::default()
                            }),
                            cx,
                        );
                    }
                }
                10 => s.set_lifecycle(
                    Lifecycle::Snoozed {
                        until: tomorrow,
                        at: lifecycle::unix_now(),
                    },
                    cx,
                ),
                11 => s.set_lifecycle(Lifecycle::Done, cx),
                _ => {}
            }
            s.sync_all(cx);
            cx.notify();
        });
    }
    start_turns(&sessions, cx);
    window
        .update(cx, |_, window, cx| {
            let shown = sessions[1].clone();
            workspace.update(cx, |w, cx| w.show(shown, false, window, cx))
        })
        .ok();
    executor.timer(Duration::from_millis(1000)).await;
}

/// Gives a turn to each session a capture shows at work, so its status line is the real one, and
/// how full its context is.
#[cfg(feature = "screenshot")]
fn start_turns(sessions: &[Entity<crate::chat::ChatSession>], cx: &mut AsyncApp) {
    use crate::chat::TurnState::{NeedsYou, Working};
    for session in sessions {
        session.update(cx, |s, _| {
            s.model.in_turn = matches!(s.model.state, Working | NeedsYou);
            s.model.usage = Some(crate::chat::UsageInfo {
                used: 84_000,
                size: 200_000,
                cost_usd: Some(0.42),
            });
        });
    }
}

/// `WAI_SHOT_SUBAGENTS=running|folded|needs`: resumed fake sessions with Claude subagents under
/// "Release notes for 0.34" (and the others), as the `r15-*` captures draw them. `running` shows
/// two active subagent rows, `folded` an idle fold and a chip with a dot, `needs` a subagent
/// waiting on a permission.
#[cfg(feature = "screenshot")]
async fn subagents_shot(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    kind: &str,
    cx: &mut AsyncApp,
) {
    use crate::chat::{ChatItem, EditedFile, TurnState};
    use crate::lifecycle::{self, Lifecycle, Preset};
    use wai_agent::{SessionEvent, SubagentPatch, SubagentState};
    if let Some((w, h)) = (std::env::var("WAI_SHOT_SIZE").ok()).and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        window
            .update(cx, |_, window, _| window.resize(size(px(w), px(h))))
            .ok();
    }
    let needs = kind == "needs";
    let folded = kind == "folded";
    // (title, seconds since the last change, opener)
    let mut capture: Vec<(&str, u64, Option<usize>)> = Vec::new();
    if needs {
        capture.push(("Release notes for 0.34", 42, None));
        capture.push(("Notes: fixes section", 130, Some(0)));
        capture.push(("Palette fuzzy ranking", 3600, None));
    } else {
        capture.push(("Fix flaky ext_host tests", 42, None));
        capture.push(("Release notes for 0.34", 270, None));
    }
    capture.extend([
        ("Theme import from Zed", 728, None),
        ("Bump GPUI to 0.4", 531, None),
        ("Updater retries on 502", 41 * 60, None),
        ("Routines: weekly digest", 3 * 3600, None),
        ("Docs for API 1.25", 2 * 3600, None),
        ("Remote QR pairing", 3 * 86400, None),
    ]);
    let count = capture.len();
    let executor = cx.background_executor().clone();
    workspace.update(cx, |w, cx| w.start_agent(cx));
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.history_rows().len() >= count) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let rows: Vec<_> = workspace.read_with(cx, |w, _| {
        w.history_rows().into_iter().take(count).cloned().collect()
    });
    for row in &rows {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.resume(row, false, window, cx))
            })
            .ok();
    }
    resumed(&workspace, rows.len(), cx).await;
    executor.timer(Duration::from_millis(4000)).await;
    let edit = |path: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: Some(String::new()),
        new_text: "changed\n".into(),
    };
    let tool = |id: &str, title: &str, kind: &str, status, diffs, subagent: Option<&str>| {
        ChatItem::Tool(crate::chat::ToolItem {
            id: id.into(),
            title: title.into(),
            kind: kind.into(),
            status,
            text: String::new(),
            diffs,
            locations: Vec::new(),
            first_sight: Vec::new(),
            expanded: false,
            subagent: subagent.map(Into::into),
        })
    };
    let ago = |secs: u64| std::time::Instant::now().checked_sub(Duration::from_secs(secs));
    let tomorrow = lifecycle::preset_until(Preset::Tomorrow, chrono::Local::now())
        .map_or(lifecycle::unix_now() + 86400, |t| t.timestamp());
    let sessions: Vec<_> = workspace.read_with(cx, |w, _| w.sessions.clone());
    let ids: Vec<String> = sessions
        .iter()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()))
        .collect();
    // One subagent: (id, title, state, seconds since it started, seconds since its last event,
    // what it said, the tool it runs).
    type Sub<'a> = (
        &'a str,
        &'a str,
        SubagentState,
        u64,
        u64,
        Option<&'a str>,
        Option<&'a str>,
    );
    let add = |s: &mut crate::chat::ChatSession,
               (id, title, state, started, silent, said, running): Sub,
               cx: &mut gpui::Context<crate::chat::ChatSession>| {
        s.handle_event(
            &SessionEvent::Subagent(SubagentPatch {
                id: id.into(),
                title: Some(title.into()),
                description: Some(title.into()),
                state: Some(state),
                used: None,
                can_stop: Some(true),
            }),
            cx,
        );
        if let Some(text) = running {
            s.model.items.push(tool(
                &format!("c-{id}"),
                text,
                "search",
                wai_agent::ToolStatus::InProgress,
                Vec::new(),
                Some(id),
            ));
        }
        if let Some(sub) = s.model.subagents.iter_mut().find(|a| a.id == id) {
            if let Some(at) = ago(started) {
                sub.started = at;
            }
            if let Some(at) = ago(silent) {
                sub.last_event = at;
            }
            if let Some(text) = said {
                sub.said.push(crate::chat::model::Said::Text(text.into()));
            }
        }
    };
    let running = SubagentState::Running;
    for (session, (title, secs, opener)) in sessions.iter().zip(capture) {
        session.update(cx, |s, cx| {
            s.rename(Some(title.into()), cx);
            s.agent = "claude".into();
            s.since = ago(secs);
            s.opened_by = opener.map(|o: usize| ids[o].clone());
            s.model.state = TurnState::Idle;
            match title {
                "Fix flaky ext_host tests" if folded => {
                    s.model.state = TurnState::Working;
                    add(
                        s,
                        (
                            "fx-e",
                            "Explore",
                            SubagentState::NeedsYou,
                            42,
                            1,
                            None,
                            Some("Run cargo test?"),
                        ),
                        cx,
                    );
                    add(
                        s,
                        (
                            "fx-g",
                            "general-purpose",
                            running,
                            90,
                            5,
                            Some("Read the logs"),
                            None,
                        ),
                        cx,
                    );
                    add(
                        s,
                        (
                            "fx-p",
                            "Plan",
                            running,
                            70,
                            8,
                            Some("Wrote the steps"),
                            None,
                        ),
                        cx,
                    );
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 2,
                        session: s.id.clone(),
                        tool_call_id: "c-fx-e".into(),
                        title: "Run cargo test?".into(),
                        diff: None,
                        options: Vec::new(),
                        subagent: Some("fx-e".into()),
                    });
                }
                "Fix flaky ext_host tests" => {
                    s.model.state = TurnState::NeedsYou;
                    let files = vec![edit("ext_host/mod.rs"), edit("ext_host/tests.rs")];
                    let first = files[0].clone();
                    s.model.items.push(tool(
                        "t0",
                        "Edit",
                        "edit",
                        wai_agent::ToolStatus::InProgress,
                        files,
                        None,
                    ));
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 1,
                        session: s.id.clone(),
                        tool_call_id: "t0".into(),
                        title: "Edit".into(),
                        diff: Some(first),
                        options: Vec::new(),
                        subagent: None,
                    });
                }
                "Release notes for 0.34" => {
                    s.model.state = if needs {
                        TurnState::NeedsYou
                    } else {
                        TurnState::Working
                    };
                    s.model.items.push(ChatItem::User {
                        text: "Draft the release notes for 0.34.".into(),
                    });
                    s.set_rows_open(true, false, cx);
                    if needs {
                        add(
                            s,
                            (
                                "rn-e",
                                "Explore",
                                SubagentState::NeedsYou,
                                42,
                                1,
                                None,
                                Some("Run cargo test?"),
                            ),
                            cx,
                        );
                        add(
                            s,
                            (
                                "rn-g",
                                "general-purpose",
                                running,
                                65,
                                5,
                                Some("Checked 9 links"),
                                None,
                            ),
                            cx,
                        );
                        s.model.on_permission(wai_agent::PermissionRequest {
                            id: 3,
                            session: s.id.clone(),
                            tool_call_id: "c-rn-e".into(),
                            title: "Run cargo test?".into(),
                            diff: None,
                            options: Vec::new(),
                            subagent: Some("rn-e".into()),
                        });
                    } else {
                        add(
                            s,
                            (
                                "rn-e",
                                "Explore",
                                running,
                                130,
                                3,
                                None,
                                Some("Grep NEST_STEP"),
                            ),
                            cx,
                        );
                        if folded {
                            add(
                                s,
                                (
                                    "rn-1",
                                    "Plan",
                                    running,
                                    500,
                                    120,
                                    Some("Wrote the steps"),
                                    None,
                                ),
                                cx,
                            );
                            add(
                                s,
                                (
                                    "rn-2",
                                    "general-purpose",
                                    running,
                                    700,
                                    130,
                                    Some("Checked fixtures"),
                                    None,
                                ),
                                cx,
                            );
                            add(
                                s,
                                (
                                    "rn-3",
                                    "Explore",
                                    running,
                                    900,
                                    140,
                                    Some("Read the notes"),
                                    None,
                                ),
                                cx,
                            );
                        } else {
                            add(
                                s,
                                (
                                    "rn-g",
                                    "general-purpose",
                                    running,
                                    65,
                                    5,
                                    Some("Checked 9 links"),
                                    None,
                                ),
                                cx,
                            );
                        }
                    }
                    s.model.items.push(tool(
                        "w1",
                        "Running a tool",
                        "other",
                        wai_agent::ToolStatus::InProgress,
                        Vec::new(),
                        None,
                    ));
                }
                "Notes: fixes section" => {
                    s.model.state = TurnState::Working;
                    s.model.items.push(tool(
                        "w1",
                        "wai, worktree notes-fixes",
                        "other",
                        wai_agent::ToolStatus::InProgress,
                        Vec::new(),
                        None,
                    ));
                }
                "Palette fuzzy ranking" => s.model.state = TurnState::Error("Agent exited".into()),
                "Theme import from Zed" => {
                    s.model.state = TurnState::Working;
                    s.model.items.push(tool(
                        "w1",
                        "wai, worktree theme-import",
                        "other",
                        wai_agent::ToolStatus::InProgress,
                        Vec::new(),
                        None,
                    ));
                    if folded {
                        s.set_rows_open(true, true, cx);
                        add(
                            s,
                            (
                                "ti-1",
                                "Plan",
                                running,
                                360,
                                200,
                                Some("Wrote the steps"),
                                None,
                            ),
                            cx,
                        );
                        add(
                            s,
                            (
                                "ti-2",
                                "general-purpose",
                                running,
                                540,
                                300,
                                Some("Checked fixtures"),
                                None,
                            ),
                            cx,
                        );
                    } else if !needs {
                        add(
                            s,
                            (
                                "ti-1",
                                "Plan",
                                running,
                                360,
                                4,
                                Some("Wrote the steps"),
                                None,
                            ),
                            cx,
                        );
                        add(
                            s,
                            (
                                "ti-2",
                                "general-purpose",
                                running,
                                540,
                                9,
                                Some("Checked fixtures"),
                                None,
                            ),
                            cx,
                        );
                    }
                }
                "Bump GPUI to 0.4" => {
                    s.model.state = TurnState::Working;
                    s.model.items.push(tool(
                        "w1",
                        "wai, worktree gpui-bump",
                        "other",
                        wai_agent::ToolStatus::InProgress,
                        Vec::new(),
                        None,
                    ));
                    if folded {
                        add(
                            s,
                            (
                                "bg-1",
                                "Explore",
                                running,
                                300,
                                6,
                                Some("Read the changelog"),
                                None,
                            ),
                            cx,
                        );
                    }
                }
                "Updater retries on 502" => {
                    s.model.done = true;
                    let files = ["update.rs", "net.rs", "retry.rs"];
                    s.model.items = vec![ChatItem::User { text: "Go.".into() }];
                    s.model.items.push(tool(
                        "t5",
                        "Edit",
                        "edit",
                        wai_agent::ToolStatus::Completed,
                        files.iter().map(|f| edit(f)).collect(),
                        None,
                    ));
                    s.model.items.push(ChatItem::Edits {
                        turn: 0,
                        files: (files.iter().enumerate())
                            .map(|(step, path)| EditedFile {
                                path: (*path).into(),
                                steps: vec![step],
                                reverted: 0,
                                failed: None,
                            })
                            .collect(),
                    });
                }
                "Routines: weekly digest" => {
                    s.model.done = true;
                    s.set_pr(
                        Some(wai_settings::PullRequest {
                            number: 41,
                            ..Default::default()
                        }),
                        cx,
                    );
                }
                "Docs for API 1.25" => {
                    s.set_pr(
                        Some(wai_settings::PullRequest {
                            number: 44,
                            until_checks: true,
                            ..Default::default()
                        }),
                        cx,
                    );
                    s.set_lifecycle(
                        Lifecycle::Snoozed {
                            until: tomorrow,
                            at: lifecycle::unix_now(),
                        },
                        cx,
                    );
                }
                "Remote QR pairing" => s.set_lifecycle(Lifecycle::Done, cx),
                _ => {}
            }
            s.sync_all(cx);
            cx.notify();
        });
    }
    start_turns(&sessions, cx);
    window
        .update(cx, |_, window, cx| {
            let shown = sessions[usize::from(!needs)].clone();
            workspace.update(cx, |w, cx| w.show(shown, false, window, cx))
        })
        .ok();
    executor.timer(Duration::from_millis(1000)).await;
}

/// R89, scripted: the last Open row dragged over the first pane's `zone` (`left`, `center` or
/// `right`) and held, the zone lit under the preview; with `WAI_SHOT_DROP=1`, dropped there.
/// Each pointer event gets its own update, as a real pointer's do.
/// `WAI_SHOT_LIFECYCLE`: 15 resumed fake sessions spread over the sidebar's sections. `inbox`
/// shows a needs-you session (Why It Needs You in the inspector) and an active row's menu with
/// the Snooze submenu open; `snoozed` shows a snoozed session (banner) and the Undo toast of
/// another one marked done.
#[cfg(feature = "screenshot")]
async fn lifecycle_shot(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    kind: &str,
    cx: &mut AsyncApp,
) {
    use crate::chat::TurnState;
    use crate::lifecycle::{self, Lifecycle, Preset};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    const COUNT: usize = 15;
    // The OS keeps a window inside the screen: ask again for the size the capture needs.
    if let Some((w, h)) = (std::env::var("WAI_SHOT_SIZE").ok()).and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        window
            .update(cx, |_, window, _| window.resize(size(px(w), px(h))))
            .ok();
    }
    let executor = cx.background_executor().clone();
    workspace.update(cx, |w, cx| w.start_agent(cx));
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.history_rows().len() >= COUNT) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let rows: Vec<_> = workspace.read_with(cx, |w, _| {
        w.history_rows().into_iter().take(COUNT).cloned().collect()
    });
    for row in &rows {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.resume(row, false, window, cx))
            })
            .ok();
    }
    resumed(&workspace, rows.len(), cx).await;
    executor.timer(Duration::from_millis(4000)).await;
    let now = chrono::Local::now();
    let at = lifecycle::unix_now();
    let until = |preset| lifecycle::preset_until(preset, now).map_or(at + 3600, |t| t.timestamp());
    let titles = [
        "Release notes for 0.34",
        "Allow the release script to push tags",
        "Fix flaky ext_host tests",
        "Draft the release notes",
        "Review the inbox spec",
        "Remote QR pairing",
        "Write the lifecycle plan",
        "Bump GPUI to 0.4",
        "Palette fuzzy ranking",
        "Tidy the settings pages",
        "Move the update check",
        "Changelog format",
        "Tag the release",
        "Publish the notes",
        "Import the theme",
    ];
    let ago = |secs: u64| std::time::Instant::now().checked_sub(Duration::from_secs(secs));
    let diff = |path: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: Some(String::new()),
        new_text: "changed\n".into(),
    };
    let tool = |id: &str, status, diffs: Vec<wai_agent::FileDiff>| {
        crate::chat::ChatItem::Tool(crate::chat::ToolItem {
            id: id.into(),
            title: "Edit".into(),
            kind: "edit".into(),
            status,
            text: String::new(),
            diffs,
            locations: Vec::new(),
            first_sight: Vec::new(),
            expanded: false,
            subagent: None,
        })
    };
    // A finished conversation: the prompt, one read-only tool row, the agent's reply.
    let talk = |prompt: &str, row: &str, reply: &str| {
        use crate::chat::ChatItem;
        let mut read = tool("r1", wai_agent::ToolStatus::Completed, Vec::new());
        if let ChatItem::Tool(t) = &mut read {
            t.title = row.into();
            t.kind = "read".into();
        }
        [
            ChatItem::User {
                text: prompt.into(),
            },
            read,
            ChatItem::Agent { text: reply.into() },
        ]
    };
    let sessions: Vec<_> = workspace.read_with(cx, |w, _| w.sessions.clone());
    for (ix, (session, title)) in sessions.iter().zip(titles).enumerate() {
        session.update(cx, |s, cx| {
            s.rename(Some(title.into()), cx);
            s.agent = "claude".into();
            s.model.state = match ix {
                3 => TurnState::Working,
                2 => TurnState::Error("Agent exited".into()),
                0 | 1 => TurnState::NeedsYou,
                _ => TurnState::Idle,
            };
            s.since = ago(match ix {
                0 => 70,
                1 => 40,
                2 => 300,
                3 => 42,
                4 => 41 * 60,
                5 => 2 * 3600,
                6 => 12 * 60,
                7 => 24 * 3600,
                8 => 2 * 3600,
                _ => 3 * 86400,
            });
            if ix == 7 {
                s.model.items = Vec::from(talk(
                    "Bump GPUI to 0.4 once the IME crash fix is released.",
                    "Checked the GPUI releases",
                    "The IME fix is merged upstream, but 0.4.0 is not tagged yet. There is nothing to bump until the tag exists, so I stopped here.",
                ));
            }
            match ix {
                0 => {
                    s.model.items = Vec::from(talk(
                        "Write the release notes for 0.34 from the pull requests merged since 0.33.",
                        "Read 14 merged pull requests",
                        "I grouped the 14 pull requests into fixes, the Familiar and extensions. I asked a subagent to check how the last three releases were written before I draft.",
                    ));
                    s.model.subagents.push(crate::chat::Subagent {
                        id: "explore".into(),
                        title: "Explore".into(),
                        kind: Some("Explore".into()),
                        state: wai_agent::SubagentState::NeedsYou,
                        used: None,
                        started: ago(70).unwrap_or_else(std::time::Instant::now),
                        ended: None,
                        turn: 0,
                        said: Vec::new(),
                        plan: Vec::new(),
                        last_event: std::time::Instant::now(),
                        can_stop: false,
                    });
                    s.model.on_question(wai_agent::QuestionRequest {
                    id: 1,
                    session: s.id.clone(),
                    message: "which changelog format to follow".into(),
                    fields: vec![wai_agent::QuestionField {
                        key: "format".into(),
                        title: "Which changelog format?".into(),
                        description: None,
                        required: true,
                        kind: wai_agent::FieldKind::SingleChoice(
                            [
                                (
                                    "Keep a Changelog",
                                    "Sections per release: Added, Changed, Fixed",
                                ),
                                (
                                    "GitHub release notes",
                                    "Generated from the merged pull requests",
                                ),
                                ("Same as 0.33", "Reuse the last release's layout"),
                            ]
                            .map(|(label, description)| wai_agent::Choice {
                                value: label.into(),
                                label: label.into(),
                                description: Some(description.into()),
                            })
                            .to_vec(),
                        ),
                    }],
                    subagent: Some("explore".into()),
                    });
                }
                1 => {
                    s.model.items.push(tool(
                        "t1",
                        wai_agent::ToolStatus::InProgress,
                        vec![diff("CHANGELOG.md"), diff("docs/release.md")],
                    ));
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 2,
                        session: s.id.clone(),
                        tool_call_id: "t1".into(),
                        title: "Edit".into(),
                        diff: Some(diff("CHANGELOG.md")),
                        options: Vec::new(),
                        subagent: None,
                    });
                }
                4 => {
                    // "Finished, 3 files changed" counts only a completed turn's diffs under an
                    // Edits block, after a user message.
                    use crate::chat::{ChatItem, EditedFile};
                    s.model.done = true;
                    // The history the fake agent resumed would make this the second turn.
                    s.model.items = vec![ChatItem::User {
                        text: "Retry the updater on a 502.".into(),
                    }];
                    s.model.items.push(tool(
                        "t4",
                        wai_agent::ToolStatus::Completed,
                        vec![diff("a.rs"), diff("b.rs"), diff("c.rs")],
                    ));
                    s.model.items.push(ChatItem::Edits {
                        turn: 0,
                        files: ["a.rs", "b.rs", "c.rs"]
                            .into_iter()
                            .enumerate()
                            .map(|(step, path)| EditedFile {
                                path: path.into(),
                                steps: vec![step],
                                reverted: 0,
                                failed: None,
                            })
                            .collect(),
                    });
                }
                5 => s.model.done = true,
                6 => s.model.plan_written = true,
                7 | 8 => s.set_lifecycle(
                    Lifecycle::Snoozed {
                        until: until(if ix == 7 {
                            Preset::Tomorrow
                        } else {
                            Preset::Monday
                        }),
                        at,
                    },
                    cx,
                ),
                9 | 10 => s.set_lifecycle(Lifecycle::Done, cx),
                _ => {}
            }
            s.sync_all(cx);
            cx.notify();
        });
    }
    start_turns(&sessions, cx);
    let ids: Vec<String> = sessions
        .iter()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()))
        .collect();
    workspace.update(cx, |w, cx| {
        w.groups = vec![wai_settings::SessionGroup {
            name: "Release 0.34".into(),
            collapsed: true,
            sessions: ids[11..14].to_vec(),
            color: 0,
        }];
        w.work_areas = vec![wai_settings::WorkArea {
            name: "theme-import".into(),
            collapsed: true,
            panes: vec![ids[14].clone()],
            focused: 0,
        }];
        cx.notify();
    });
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_draft(
                    "claude".into(),
                    Some("Split bottom bar items".into()),
                    window,
                    cx,
                )
            })
        })
        .ok();
    let shown = match kind {
        "snoozed" => &sessions[7],
        _ => &sessions[0],
    };
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| w.show(shown.clone(), false, window, cx))
        })
        .ok();
    executor.timer(Duration::from_millis(500)).await;
    if kind == "snoozed" {
        window
            .update(cx, |_, window, cx| {
                let done = sessions[5].clone();
                workspace.update(cx, |w, cx| w.mark_done(&done, window, cx))
            })
            .ok();
        return executor.timer(Duration::from_millis(800)).await;
    }
    // Right-click the first active row, then open its Snooze submenu.
    let none = Modifiers::none();
    let center = |name: Option<&str>, cx: &mut AsyncApp| {
        window
            .update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                match name {
                    None => window
                        .try_find(("open", 4usize))
                        .map(|e| e.bounds().center()),
                    Some(name) => {
                        let mut items = window.find_all_by_role(gpui_kit::Role::MenuItem);
                        items.retain(|i| i.label().is_some_and(|l| l.starts_with(name)));
                        items.first().map(|e| e.bounds().center())
                    }
                }
            })
            .ok()
            .flatten()
    };
    let Some(row) = center(None, cx) else {
        return eprintln!("wai: no Open row to open the menu on");
    };
    let events = [
        MouseMoveEvent {
            position: row,
            pressed_button: None,
            modifiers: none,
        }
        .to_platform_input(),
        MouseDownEvent {
            button: MouseButton::Right,
            position: row,
            modifiers: none,
            click_count: 1,
            first_mouse: false,
        }
        .to_platform_input(),
        MouseUpEvent {
            button: MouseButton::Right,
            position: row,
            modifiers: none,
            click_count: 1,
        }
        .to_platform_input(),
    ];
    for event in events {
        window
            .update(cx, |_, window, cx| {
                window.dispatch_event(event, cx);
                window.draw(cx).clear(cx);
            })
            .ok();
        executor.timer(Duration::from_millis(100)).await;
    }
    let Some(snooze) = center(Some("Snooze"), cx) else {
        return eprintln!("wai: no Snooze item in the row menu");
    };
    let events = [
        MouseMoveEvent {
            position: snooze,
            pressed_button: None,
            modifiers: none,
        }
        .to_platform_input(),
        MouseDownEvent {
            button: MouseButton::Left,
            position: snooze,
            modifiers: none,
            click_count: 1,
            first_mouse: false,
        }
        .to_platform_input(),
        MouseUpEvent {
            button: MouseButton::Left,
            position: snooze,
            modifiers: none,
            click_count: 1,
        }
        .to_platform_input(),
    ];
    for event in events {
        window
            .update(cx, |_, window, cx| {
                window.dispatch_event(event, cx);
                window.draw(cx).clear(cx);
            })
            .ok();
        executor.timer(Duration::from_millis(100)).await;
    }
    executor.timer(Duration::from_millis(500)).await;
}

/// A throwaway repository on branch `theme-import`: three files changed since HEAD, and two more
/// committed since `main`.
#[cfg(feature = "screenshot")]
fn review_repo() -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("wai-shot-review-{}", std::process::id()))
        .join("wai");
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .current_dir(&dir)
            .args(["-c", "user.name=wai", "-c", "user.email=wai@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .expect("run git");
        assert!(done.status.success(), "git {args:?}");
    };
    let write = |path: &str, text: String| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let filler = |n: usize| {
        (1..=n)
            .map(|i| format!("    // step {i}\n"))
            .collect::<String>()
    };
    let zed = |changed: bool| {
        let mut text = format!(
            "fn syntax(json: &Json, theme: &mut Theme) -> Result<()> {{\n{}",
            filler(54)
        );
        text += "    let syntax = json.style.syntax;\n    for (key, style) in syntax {\n";
        if changed {
            text += "        let Some(ours) = map_key(&key) else {\n            continue;\n        };\n";
        }
        text += "        theme.syntax.insert(ours, style.into());\n    }\n";
        if changed {
            text += "    let color = Hsla::from_hex(&hex[..7])?;\n    let alpha = 1.0;\n";
        }
        text += "    Ok(color.opacity(alpha))\n}\n";
        text + &filler(8)
    };
    let module = |changed: bool| {
        let mut text = filler(11) + "pub mod builtin;\n";
        text += match changed {
            true => {
                "pub mod zed;\n\npub fn load(path: &Path) -> Result<Theme> {\n    if ext(path) == \"json\" { return zed::load(path); }\n"
            }
            false => "\npub fn load(path: &Path) -> Theme {\n",
        };
        text + "    builtin::load(path)\n}\n" + &filler(8)
    };
    std::fs::create_dir_all(&dir).unwrap();
    git(&["init", "-q", "-b", "main"]);
    write("crates/wai/src/theme/zed.rs", zed(false));
    write("crates/wai/src/theme/mod.rs", module(false));
    write(
        "crates/wai/src/theme/zed_keys.rs",
        "const KEYS: [&str; 2] = [\"a\", \"b\"];\n".into(),
    );
    write(
        "crates/wai/src/theme/palette.rs",
        "pub const BASE: u32 = 1;\n".into(),
    );
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    git(&["checkout", "-q", "-b", "theme-import"]);
    write(
        "crates/wai/src/theme/palette.rs",
        "pub const BASE: u32 = 2;\npub const SOFT: u32 = 3;\n".into(),
    );
    write(
        "crates/wai/tests/theme_import.rs",
        "#[test]\nfn imports() {}\n".into(),
    );
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "palette"]);
    write("crates/wai/src/theme/zed.rs", zed(true));
    write("crates/wai/src/theme/mod.rs", module(true));
    write(
        "crates/wai/src/theme/zed_keys.rs",
        "const KEYS: [&str; 3] = [\"a\", \"b\", \"c\"];\nconst SKIPPED: usize = 2;\n".into(),
    );
    wai_settings::canonical(&dir)
}

/// `WAI_SHOT_REVIEW`: thirteen resumed fake sessions spread over the sidebar's sections as in the
/// capture (Needs You, Active, Snoozed, Done, a draft, a group and a work area); "Theme import
/// from Zed" is shown with its
/// folder a throwaway repository (`review_repo`), Review open on Uncommitted with two saved
/// comments, the box open under lines 63 and 64 with text, and the pointer on an added line of
/// `mod.rs` (13 when the fold leaves it in view). The inspector is closed, as in the capture.
/// The gestures are the user's: a scroll, a drag over the line numbers, typing, a hover.
#[cfg(feature = "screenshot")]
async fn review_shot((window, workspace): (AnyWindowHandle, Entity<Workspace>), cx: &mut AsyncApp) {
    use crate::chat::{ChatItem, TurnState};
    use crate::lifecycle::{self, Lifecycle, Preset};
    use gpui_kit::test::TestWindowExt as _;
    const COUNT: usize = 13;
    // The OS keeps a window inside the screen: ask again for the size the capture needs.
    if let Some((w, h)) = (std::env::var("WAI_SHOT_SIZE").ok()).and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        window
            .update(cx, |_, window, _| window.resize(size(px(w), px(h))))
            .ok();
    }
    let executor = cx.background_executor().clone();
    workspace.update(cx, |w, cx| w.start_agent(cx));
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.history_rows().len() >= COUNT) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let rows: Vec<_> = workspace.read_with(cx, |w, _| {
        w.history_rows().into_iter().take(COUNT).cloned().collect()
    });
    for row in &rows {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.resume(row, false, window, cx))
            })
            .ok();
    }
    resumed(&workspace, rows.len(), cx).await;
    executor.timer(Duration::from_millis(3000)).await;
    let repo = review_repo();
    let titles = [
        "Fix flaky ext_host tests",
        "Release notes for 0.34",
        "Theme import from Zed",
        "Updater retries on 502",
        "Routines: weekly digest",
        "Terminal tab reorder",
        "Bump GPUI to 0.4",
        "Remote QR pairing",
        "Tag the release",
        "Publish the notes",
        "Changelog format",
        "Move the update check",
        "Import the theme",
    ];
    let edit = |path: &str, new: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: Some(String::new()),
        new_text: new.into(),
    };
    let tool = |id: &str, status, diffs| {
        ChatItem::Tool(crate::chat::ToolItem {
            id: id.into(),
            title: "Edit".into(),
            kind: "edit".into(),
            status,
            text: String::new(),
            diffs,
            locations: Vec::new(),
            first_sight: Vec::new(),
            expanded: false,
            subagent: None,
        })
    };
    let ago = |secs: u64| std::time::Instant::now().checked_sub(Duration::from_secs(secs));
    let tomorrow = lifecycle::preset_until(Preset::Tomorrow, chrono::Local::now())
        .map_or(lifecycle::unix_now() + 86400, |t| t.timestamp());
    let sessions: Vec<_> = workspace.read_with(cx, |w, _| w.sessions.clone());
    for (ix, (session, title)) in sessions.iter().zip(titles).enumerate() {
        let theme = title.starts_with("Theme");
        let head = crate::git::head(&repo);
        session.update(cx, |s, cx| {
            s.rename(Some(title.into()), cx);
            s.agent = "claude".into();
            s.model.state = TurnState::Idle;
            s.since = ago(
                [42, 72, 8 * 60, 41 * 60, 3 * 3600, 5 * 60, 86400, 3 * 86400][ix.min(7)],
            );
            match ix {
                // Needs You: "Wants to edit 2 files".
                0 => {
                    s.model.state = TurnState::NeedsYou;
                    s.model.items.push(tool(
                        "t0",
                        wai_agent::ToolStatus::InProgress,
                        vec![edit("ext_host/mod.rs", "a\n"), edit("ext_host/tests.rs", "b\n")],
                    ));
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 1,
                        session: s.id.clone(),
                        tool_call_id: "t0".into(),
                        title: "Edit".into(),
                        diff: Some(edit("ext_host/mod.rs", "a\n")),
                        options: Vec::new(),
                        subagent: None,
                    });
                }
                // Needs You: "Explore asks: which changelog format to follow".
                1 => {
                    s.model.state = TurnState::NeedsYou;
                    s.model.subagents.push(crate::chat::Subagent {
                        id: "explore".into(),
                        title: "Explore".into(),
                        kind: Some("Explore".into()),
                        state: wai_agent::SubagentState::NeedsYou,
                        used: None,
                        started: ago(72).unwrap_or_else(std::time::Instant::now),
                        ended: None,
                        turn: 0,
                        said: Vec::new(),
                        plan: Vec::new(),
                        last_event: std::time::Instant::now(),
                        can_stop: false,
                    });
                    s.model.on_question(wai_agent::QuestionRequest {
                        id: 2,
                        session: s.id.clone(),
                        message: "which changelog format to follow".into(),
                        fields: Vec::new(),
                        subagent: Some("explore".into()),
                    });
                }
                2 => s.model.done = true,
                // "Finished, 3 files changed": a completed turn's diffs under an Edits block.
                3 => {
                    use crate::chat::EditedFile;
                    s.model.done = true;
                    let files = ["update.rs", "net.rs", "retry.rs"];
                    s.model.items = vec![ChatItem::User {
                        text: "Retry the updater on a 502.".into(),
                    }];
                    let diffs = files.iter().map(|f| edit(f, "changed\n")).collect();
                    s.model.items.push(tool("t3", wai_agent::ToolStatus::Completed, diffs));
                    s.model.items.push(ChatItem::Edits {
                        turn: 0,
                        files: (files.iter().enumerate())
                            .map(|(step, path)| EditedFile {
                                path: (*path).into(),
                                steps: vec![step],
                                reverted: 0,
                                failed: None,
                            })
                            .collect(),
                    });
                }
                5 => s.model.plan_written = true,
                6 => s.set_lifecycle(
                    Lifecycle::Snoozed {
                        until: tomorrow,
                        at: lifecycle::unix_now(),
                    },
                    cx,
                ),
                7 => s.set_lifecycle(Lifecycle::Done, cx),
                _ => {}
            }
            if theme {
                s.cwd = repo.clone();
                // The resume made one on the fake agent's folder.
                s.source_control = None;
                s.set_home(head, cx);
                s.model.items = vec![
                    ChatItem::User {
                        text: "Import Zed themes from a theme JSON file.".into(),
                    },
                    ChatItem::Tool(crate::chat::ToolItem {
                        id: "e1".into(),
                        title: "Edit".into(),
                        kind: "edit".into(),
                        status: wai_agent::ToolStatus::Completed,
                        text: String::new(),
                        diffs: vec![
                            edit(
                                "crates/wai/src/theme/zed.rs",
                                "        let Some(ours) = map_key(&key) else {\n            continue;\n        };\n",
                            ),
                            edit("crates/wai/src/theme/mod.rs", "pub mod zed;\n"),
                        ],
                        locations: Vec::new(),
                        first_sight: Vec::new(),
                        expanded: false,
                        subagent: None,
                    }),
                    // "Finished, 2 files changed" in the sidebar and "Edited 2 files" here.
                    ChatItem::Edits {
                        turn: 0,
                        files: ["crates/wai/src/theme/zed.rs", "crates/wai/src/theme/mod.rs"]
                            .into_iter()
                            .enumerate()
                            .map(|(step, path)| crate::chat::EditedFile {
                                path: path.into(),
                                steps: vec![step],
                                reverted: 0,
                                failed: None,
                            })
                            .collect(),
                    },
                    ChatItem::Agent {
                        text: "Added `ZedTheme::from_json` and mapped 41 of its syntax keys to ours. Two keys have no match yet, so they fall back to the default palette.".into(),
                    },
                ];
            }
            s.sync_all(cx);
            cx.notify();
        });
    }
    let ids: Vec<String> = sessions
        .iter()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()))
        .collect();
    workspace.update(cx, |w, cx| {
        w.groups = vec![wai_settings::SessionGroup {
            name: "Release 0.34".into(),
            collapsed: true,
            sessions: ids[8..12].to_vec(),
            color: 0,
        }];
        w.work_areas = vec![wai_settings::WorkArea {
            name: "theme-import".into(),
            collapsed: true,
            panes: vec![ids[12].clone()],
            focused: 0,
        }];
        cx.notify();
    });
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_draft(
                    "claude".into(),
                    Some("Split bottom bar items".into()),
                    window,
                    cx,
                )
            })
        })
        .ok();
    let theme = sessions[2].clone();
    let comment = |path: &str, start, end, text: &str| wai_settings::ReviewComment {
        path: path.into(),
        start,
        end,
        text: text.into(),
    };
    theme.update(cx, |s, cx| {
        s.set_comments(
            vec![
                comment(
                    "crates/wai/src/theme/zed.rs",
                    58,
                    60,
                    "Keep the fallback, but log each unmapped key once so we can find them later.",
                ),
                comment(
                    "crates/wai/src/theme/mod.rs",
                    16,
                    16,
                    "Our own themes are JSON too. Check for the Zed schema key instead of the extension.",
                ),
            ],
            cx,
        )
    });
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| {
                w.close_tool(crate::tools::Tool::Summary, window, cx);
                w.show(theme.clone(), false, window, cx);
                w.open_review(window, cx);
            })
        })
        .ok();
    let review = workspace.read_with(cx, |w, _| w.review().cloned());
    let Some(review) = review else {
        return eprintln!("wai: Review did not open");
    };
    for _ in 0..100 {
        if review.read_with(cx, |r, _| !r.busy() && r.count() == Some(3)) {
            break;
        }
        executor.timer(Duration::from_millis(100)).await;
    }
    executor.timer(Duration::from_millis(500)).await;
    // The list row that shows line `number` (the numbers shown here are unique per row).
    let row = |number: &str, cx: &mut AsyncApp| {
        window
            .update(cx, |_, window, cx| {
                window.render_frame(cx);
                (0..120usize).find(|ix| {
                    (window.try_find(("review-number", *ix)))
                        .is_some_and(|e| e.label() == Some(number))
                })
            })
            .ok()
            .flatten()
    };
    // Scrolls until line `number` is listed with a row under it (the box sits under 64).
    let scroll_to = |number: &str, cx: &mut AsyncApp| {
        for _ in 0..60 {
            if row(number, cx).is_some() {
                return;
            }
            review.update(cx, |r, _| r.scroll_by(px(20.)));
        }
    };
    scroll_to("64", cx);
    let (Some(from), Some(to)) = (row("63", cx), row("64", cx)) else {
        return eprintln!("wai: lines 63 and 64 are not listed");
    };
    window
        .update(cx, |_, window, cx| {
            window.drag_to(("review-number", from), ("review-number", to), cx);
        })
        .ok();
    scroll_to("65", cx);
    window
        .update(cx, |_, window, cx| {
            window.click("review-box-field", cx);
            window.input(
                "Read the alpha from the last two hex digits instead of forcing 1.0.",
                cx,
            );
            window.render_frame(cx);
        })
        .ok();
    executor.timer(Duration::from_millis(300)).await;
    if let Some(line) = ["13", "15", "16"].into_iter().find_map(|n| row(n, cx)) {
        window
            .update(cx, |_, window, cx| {
                window.hover(("review-row", line), cx);
                window.render_frame(cx);
            })
            .ok();
    }
    executor.timer(Duration::from_millis(300)).await;
}

/// A throwaway repository for `WAI_SHOT_SOURCE_CONTROL`: branch `fix/updater-502` pushed to a
/// bare `origin`, a committed `updater.rs` and `CHANGELOG.md`. `staged` and `menu` add
/// `CHANGELOG.md` edited (+2 -2) and `.wai/notes.md` untracked, `updater.rs` edited (+38 -6) and
/// `updater/tests.rs` added (+54), both staged; `pr` the first two only; `failed` leaves it clean.
/// `menu` also has one commit not pushed, so Push and Undo Last Commit are live.
#[cfg(feature = "screenshot")]
fn source_control_repo(state: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("wai-shot-sc-{}", std::process::id()));
    let (dir, origin) = (root.join("wai"), root.join("origin.git"));
    // An older run may have had this process id.
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&dir).unwrap();
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .current_dir(&dir)
            .args(["-c", "user.name=wai", "-c", "user.email=wai@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .expect("run git");
        assert!(done.status.success(), "git {args:?}");
    };
    let write = |path: &str, text: String| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let lines = |prefix: &str, from: usize, to: usize| {
        (from..=to)
            .map(|i| format!("{prefix} {i}\n"))
            .collect::<String>()
    };
    git(&["init", "-q", "-b", "fix/updater-502"]);
    write("crates/wai/src/updater.rs", lines("    let step =", 1, 50));
    write(
        "CHANGELOG.md",
        format!("# Changelog\n\n## 0.34\n{}", lines("- entry", 1, 8)),
    );
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    git(&["branch", "main"]); // the default branch, so the PR items do not read "On the default branch"
    git(&["init", "-q", "--bare", origin.to_str().unwrap()]);
    git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    git(&["push", "-q", "-u", "origin", "fix/updater-502"]);
    if state == "menu" {
        write("crates/wai/src/net.rs", lines("    let net =", 1, 12));
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "net"]);
    }
    if state == "failed" {
        return dir;
    }
    write(
        "CHANGELOG.md",
        format!(
            "# Changelog\n\n## 0.34\n- Retry update downloads on 502\n- Retry delay is injectable\n{}",
            lines("- entry", 3, 8)
        ),
    );
    write(
        ".wai/notes.md",
        "# Notes\n\n- retry three times\n- backoff 1s, 2s, 4s\n".into(),
    );
    if state != "pr" {
        write(
            "crates/wai/src/updater.rs",
            format!(
                "{}{}",
                lines("    let step =", 7, 50),
                lines("    let retry =", 1, 38)
            ),
        );
        write(
            "crates/wai/src/updater/tests.rs",
            lines("    let case =", 1, 54),
        );
        git(&["add", "crates"]);
    }
    if state == "partly" {
        write("crates/wai/src/updater.rs", lines("    let step =", 5, 50));
    }
    dir
}

/// `WAI_SHOT_SOURCE_CONTROL=staged|partly|menu|pr|failed`: the commit-pr screens, run like
/// `WAI_SHOT_REVIEW` (fake agent at `--sessions 16`, `[theme] mode` for light or dark). Sixteen
/// resumed sessions fill the sidebar as in the captures; "Updater retries on 502" is focused with
/// the inspector and Review open on a throwaway repository (`source_control_repo`) and a set
/// `PullRequest` (`gh` is off, nothing is read). `staged`: Staged and Changes, empty message;
/// `partly`: a file of Staged changed again; `menu`: a drafted message and the split button's
/// menu; `pr`: Stage all, PR #42 with checks running; `failed`: failed checks, Watching and the
/// wake's event row, with a plan of five steps, a subagent and little context left.
#[cfg(feature = "screenshot")]
async fn source_control_shot(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    state: &str,
    cx: &mut AsyncApp,
) {
    use crate::chat::{ChatItem, EditedFile, ToolItem, TurnState};
    use crate::lifecycle::{self, Lifecycle, Preset};
    use gpui_kit::test::TestWindowExt as _;
    use wai_settings::{Check, CheckStatus, PullRequest};
    const COUNT: usize = 16;
    let failed = state == "failed";
    if let Some((w, h)) = (std::env::var("WAI_SHOT_SIZE").ok()).and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        window
            .update(cx, |_, window, _| window.resize(size(px(w), px(h))))
            .ok();
    }
    let executor = cx.background_executor().clone();
    workspace.update(cx, |w, cx| {
        // Nothing reads `gh`: the pull requests below are as set.
        w.gh = None;
        w.start_agent(cx)
    });
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.history_rows().len() >= COUNT) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let rows: Vec<_> = workspace.read_with(cx, |w, _| {
        w.history_rows().into_iter().take(COUNT).cloned().collect()
    });
    for row in &rows {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.resume(row, false, window, cx))
            })
            .ok();
    }
    resumed(&workspace, rows.len(), cx).await;
    executor.timer(Duration::from_millis(3000)).await;
    let repo = source_control_repo(state);
    let titles = [
        "Fix flaky ext_host tests",
        "Release notes for 0.34",
        "Palette fuzzy ranking",
        "Theme import from Zed",
        "Updater retries on 502",
        "Routines: weekly digest",
        "Terminal tab reorder",
        "Bump GPUI to 0.4",
        "Docs for API 1.25",
        "Remote QR pairing",
        "Lazy session restore",
        "Tag the release",
        "Publish the notes",
        "Changelog format",
        "Move the update check",
        "Import the theme",
    ];
    let edit = |path: &str, new: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: Some(String::new()),
        new_text: new.into(),
    };
    let tool = |id: &str, title: &str, kind: &str, text: &str, status, diffs| {
        ChatItem::Tool(ToolItem {
            id: id.into(),
            title: title.into(),
            kind: kind.into(),
            status,
            text: text.into(),
            diffs,
            locations: Vec::new(),
            first_sight: Vec::new(),
            expanded: false,
            subagent: None,
        })
    };
    let ago = |secs: u64| std::time::Instant::now().checked_sub(Duration::from_secs(secs));
    let now = lifecycle::unix_now();
    let tomorrow = lifecycle::preset_until(Preset::Tomorrow, chrono::Local::now())
        .map_or(now + 86400, |t| t.timestamp());
    let pr = |number: u64, title: &str, edit: &dyn Fn(&mut PullRequest)| {
        let mut pr = PullRequest {
            number,
            url: format!("https://github.com/waycarbon/wai/pull/{number}"),
            title: title.into(),
            head: "fix/updater-502".into(),
            base: "main".into(),
            watching: true,
            baselined: true,
            ..PullRequest::default()
        };
        edit(&mut pr);
        pr
    };
    let check = |name: &str, status, took: i64| Check {
        name: name.into(),
        status,
        started: Some(now - 600),
        finished: Some(now - 600 + took),
        ..Check::default()
    };
    let running = |n: usize| -> Vec<Check> {
        (0..n)
            .map(|i| Check {
                name: format!("check {i}"),
                started: Some(now - 40),
                ..Check::default()
            })
            .collect()
    };
    let failed_checks = || {
        let mut checks = vec![
            check("clippy", CheckStatus::Failed, 72),
            check("test (windows-latest)", CheckStatus::Failed, 400),
        ];
        checks.extend((0..5).map(|i| check(&format!("ok {i}"), CheckStatus::Passed, 60)));
        checks
    };
    let sessions: Vec<_> = workspace.read_with(cx, |w, _| w.sessions.clone());
    for (ix, (session, title)) in sessions.iter().zip(titles).enumerate() {
        let head = crate::git::head(&repo);
        session.update(cx, |s, cx| {
            s.rename(Some(title.into()), cx);
            s.agent = "claude".into();
            s.model.state = TurnState::Idle;
            s.since = ago(
                [
                    42, 72, 3600, 728, 41 * 60, 3 * 3600, 5 * 60, 86400, 2 * 3600, 3 * 86400,
                    2 * 86400,
                ][ix.min(10)],
            );
            match ix {
                0 => {
                    s.model.state = TurnState::NeedsYou;
                    s.model.items.push(tool(
                        "t0",
                        "Edit",
                        "edit",
                        "",
                        wai_agent::ToolStatus::InProgress,
                        vec![edit("ext_host/mod.rs", "a\n"), edit("ext_host/tests.rs", "b\n")],
                    ));
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 1,
                        session: s.id.clone(),
                        tool_call_id: "t0".into(),
                        title: "Edit".into(),
                        diff: Some(edit("ext_host/mod.rs", "a\n")),
                        options: Vec::new(),
                        subagent: None,
                    });
                }
                1 => {
                    s.model.state = TurnState::NeedsYou;
                    s.model.subagents.push(crate::chat::Subagent {
                        id: "explore".into(),
                        title: "Explore".into(),
                        kind: Some("Explore".into()),
                        state: wai_agent::SubagentState::NeedsYou,
                        used: None,
                        started: ago(72).unwrap_or_else(std::time::Instant::now),
                        ended: None,
                        turn: 0,
                        said: Vec::new(),
                        plan: Vec::new(),
                        last_event: std::time::Instant::now(),
                        can_stop: false,
                    });
                    s.model.on_question(wai_agent::QuestionRequest {
                        id: 2,
                        session: s.id.clone(),
                        message: "which changelog format to follow".into(),
                        fields: Vec::new(),
                        subagent: Some("explore".into()),
                    });
                }
                2 => s.model.state = TurnState::Error("exit 1".into()),
                3 => s.model.state = TurnState::Working,
                4 => {
                    let files = ["updater.rs", "net.rs", "retry.rs"];
                    s.cwd = repo.clone();
                    // The resume made one on the fake agent's folder.
                    s.source_control = None;
                    s.set_home(head, cx);
                    s.model.done = !failed;
                    s.model.state = match failed {
                        true => TurnState::Working,
                        false => TurnState::Idle,
                    };
                    if failed {
                        s.since = ago(134);
                    }
                    let diffs = files.iter().map(|f| edit(f, "changed\n")).collect();
                    s.model.items = vec![
                        ChatItem::User {
                            text: "The updater gives up on the first 502 from the release CDN. Make it retry.".into(),
                        },
                        tool("t4", "Edit", "edit", "", wai_agent::ToolStatus::Completed, diffs),
                        ChatItem::Edits {
                            turn: 0,
                            files: (files.iter().enumerate())
                                .map(|(step, path)| EditedFile {
                                    path: (*path).into(),
                                    steps: vec![step],
                                    reverted: 0,
                                    failed: None,
                                })
                                .collect(),
                        },
                        tool(
                            "t4b",
                            "Ran the updater tests",
                            "execute",
                            "12 passed",
                            wai_agent::ToolStatus::Completed,
                            Vec::new(),
                        ),
                        ChatItem::Agent {
                            text: "Downloads now retry three times with backoff before the error shows. The tests cover a 502 followed by a success, and three 502s in a row.".into(),
                        },
                    ];
                    let linked = match state {
                        "failed" => pr(42, "Retry update downloads on 502", &|p| {
                            p.checks = failed_checks()
                        }),
                        "pr" => pr(42, "Retry update downloads on 502", &|p| {
                            p.checks = running(7)
                        }),
                        _ => PullRequest::default(),
                    };
                    if linked.number != 0 {
                        s.set_pr(Some(linked.clone()), cx);
                    }
                    s.model.apply(&wai_agent::SessionEvent::Usage {
                        used: if failed { 168_000 } else { 146_000 },
                        size: 200_000,
                        cost_usd: Some(0.42),
                        rate_limit: None,
                    });
                    if failed {
                        let steps = [
                            ("Read the updater and its tests", "completed"),
                            ("Find what CI runs on Windows", "completed"),
                            ("Fix the unused binding", "completed"),
                            ("Make the retry delay injectable, so no test sleeps", "in_progress"),
                            ("Run the whole suite", "pending"),
                        ];
                        s.model.plan = steps
                            .map(|(content, status)| wai_agent::PlanEntry {
                                content: content.into(),
                                status: status.into(),
                            })
                            .into();
                        s.model.subagents.push(crate::chat::Subagent {
                            id: "explore".into(),
                            title: "Explore".into(),
                            kind: Some("Explore".into()),
                            state: wai_agent::SubagentState::Running,
                            used: None,
                            started: ago(48).unwrap_or_else(std::time::Instant::now),
                            ended: None,
                            turn: 0,
                            said: Vec::new(),
                            plan: Vec::new(),
                            last_event: std::time::Instant::now(),
                            can_stop: true,
                        });
                        let wake = crate::pr::Wake {
                            failed: vec![
                                check("clippy", CheckStatus::Failed, 72),
                                check("test (windows-latest)", CheckStatus::Failed, 400),
                            ],
                            passed: 5,
                            ..crate::pr::Wake::default()
                        };
                        s.model.items.push(ChatItem::User {
                            text: crate::pr::wake_message(&wake, &linked),
                        });
                        s.model.items.push(ChatItem::Agent {
                            text: "Clippy flags an unused `attempt` binding, and the Windows test times out because the backoff really sleeps. I'm making the delay injectable so the test runs instantly.".into(),
                        });
                        s.model.items.push(tool(
                            "t4c",
                            "Edit updater.rs",
                            "edit",
                            "",
                            wai_agent::ToolStatus::InProgress,
                            Vec::new(),
                        ));
                    }
                }
                5 => {
                    s.model.done = true;
                    s.set_pr(Some(pr(41, "Weekly digest", &|_| {})), cx);
                }
                6 => s.model.plan_written = true,
                7 => s.set_lifecycle(
                    Lifecycle::Snoozed {
                        until: tomorrow,
                        at: now,
                    },
                    cx,
                ),
                8 => {
                    s.set_pr(
                        Some(pr(44, "Document API 1.25", &|p| {
                            p.checks = running(2);
                            p.until_checks = true;
                        })),
                        cx,
                    );
                    s.set_lifecycle(
                        Lifecycle::Snoozed {
                            until: i64::MAX,
                            at: now,
                        },
                        cx,
                    );
                }
                9 => s.set_lifecycle(Lifecycle::Done, cx),
                10 => {
                    s.set_pr(
                        Some(pr(40, "Restore sessions lazily", &|p| {
                            p.state = wai_settings::PrState::Merged
                        })),
                        cx,
                    );
                    s.set_lifecycle(Lifecycle::Done, cx);
                }
                _ => {}
            }
            s.sync_all(cx);
            cx.notify();
        });
    }
    start_turns(&sessions, cx);
    let ids: Vec<String> = sessions
        .iter()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()))
        .collect();
    workspace.update(cx, |w, cx| {
        w.groups = vec![wai_settings::SessionGroup {
            name: "Release 0.34".into(),
            collapsed: true,
            sessions: ids[11..15].to_vec(),
            color: 0,
        }];
        w.work_areas = vec![wai_settings::WorkArea {
            name: "theme-import".into(),
            collapsed: true,
            panes: vec![ids[15].clone()],
            focused: 0,
        }];
        if failed {
            // The capture lists Updater first under Working, without Palette and Remote QR.
            w.sessions.swap(3, 4);
            w.sessions
                .retain(|s| ![&ids[2], &ids[9]].contains(&&s.read(cx).id));
        }
        cx.notify();
    });
    let focus = sessions[4].clone();
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_draft(
                    "claude".into(),
                    Some("Split bottom bar items".into()),
                    window,
                    cx,
                );
                w.show(focus.clone(), false, window, cx);
                w.open_tool(crate::tools::Tool::Summary, window, cx);
                w.refresh_source_control(cx);
                w.open_review(window, cx);
            })
        })
        .ok();
    executor.timer(Duration::from_millis(1500)).await;
    let message = "fix: retry update downloads on 502\n\nThe updater gave up on the first 502 from the release CDN. It now retries three times with backoff before it shows the error.";
    if state == "menu" {
        let sc = focus.read_with(cx, |s, _| s.source_control.clone());
        let input = sc.and_then(|sc| sc.read_with(cx, |sc, _| sc.message.clone()));
        let Some(input) = input else {
            return eprintln!("wai: the message box is not drawn");
        };
        window
            .update(cx, |_, window, cx| {
                input.update(cx, |i, cx| i.set_value(message, window, cx));
                window.render_frame(cx);
            })
            .ok();
        executor.timer(Duration::from_millis(500)).await;
        // The chevron: the button right of the primary one.
        let at = window
            .update(cx, |_, window, cx| {
                window.render_frame(cx);
                let primary = window.try_find("sc-primary")?.bounds();
                Some(point(primary.right() + px(16.), primary.center().y))
            })
            .ok()
            .flatten();
        let Some(at) = at else {
            return eprintln!("wai: no primary button");
        };
        let moved = MouseMoveEvent {
            position: at,
            pressed_button: None,
            modifiers: Modifiers::none(),
        };
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
        };
        for event in [
            moved.to_platform_input(),
            down.to_platform_input(),
            up.to_platform_input(),
        ] {
            window
                .update(cx, |_, window, cx| {
                    window.dispatch_event(event, cx);
                    window.draw(cx).clear(cx);
                })
                .ok();
            executor.timer(Duration::from_millis(80)).await;
        }
    }
    executor.timer(Duration::from_millis(1000)).await;
}

/// `WAI_SHOT_WORKTREES=page|setup`, light or dark by `[theme] mode`. The repository, its worktrees,
/// the project file and `gh` are real (the script builds them); only what a click or a wait
/// would reach is set here. `page`: Settings > Worktrees with the row menu of `theme-import`
/// open. `setup`: a worktree session sent from a draft, so `dock-dark` is really created and
/// its files copied, and its setup card waits for an answer, over a sidebar of resumed
/// sessions; the inspector is open.
#[cfg(feature = "screenshot")]
async fn worktrees_shot(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    state: &str,
    cx: &mut AsyncApp,
) {
    use crate::chat::{ChatItem, TurnState};
    use crate::lifecycle::{self, Lifecycle, Preset};
    use gpui_kit::test::TestWindowExt as _;
    const COUNT: usize = 12;
    if let Some((w, h)) = (std::env::var("WAI_SHOT_SIZE").ok()).and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        window
            .update(cx, |_, window, _| window.resize(size(px(w), px(h))))
            .ok();
    }
    let executor = cx.background_executor().clone();
    if state == "page" {
        // One open session in the `theme-import` worktree: its menu shows "Go to its session"
        // and a disabled "Delete worktree…".
        workspace.update(cx, |w, cx| w.start_agent(cx));
        for _ in 0..200 {
            if workspace.read_with(cx, |w, _| !w.history_rows().is_empty()) {
                break;
            }
            executor.timer(Duration::from_millis(50)).await;
        }
        let row = workspace.read_with(cx, |w, _| {
            let mut row = w.history_rows().first().map(|&r| r.clone())?;
            row.cwd = w.project.join(".worktrees/theme-import");
            Some(row)
        });
        if let Some(row) = row {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |w, cx| w.resume_now(&row, false, window, cx))
                })
                .ok();
        }
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| {
                    w.open_settings(Section::Worktrees, None, window, cx)
                })
            })
            .ok();
        // The nav row is what reads the list.
        executor.timer(Duration::from_millis(500)).await;
        window
            .update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                window.click("settings-nav-worktrees", cx)
            })
            .ok();
        for _ in 0..100 {
            let drawn = window.update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                window.try_find("wt-actions-button-theme-import").is_some()
            });
            if drawn.is_ok_and(|d| d) {
                break;
            }
            executor.timer(Duration::from_millis(100)).await;
        }
        window
            .update(cx, |_, window, cx| {
                window.click("wt-actions-button-theme-import", cx)
            })
            .ok();
        executor.timer(Duration::from_millis(1000)).await;
        return;
    }
    workspace.update(cx, |w, cx| w.start_agent(cx));
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.history_rows().len() >= COUNT) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let rows: Vec<_> = workspace.read_with(cx, |w, _| {
        w.history_rows().into_iter().take(COUNT).cloned().collect()
    });
    for row in &rows {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.resume(row, false, window, cx))
            })
            .ok();
    }
    resumed(&workspace, rows.len(), cx).await;
    executor.timer(Duration::from_millis(3000)).await;
    let titles = [
        "Fix flaky ext_host tests",
        "Release notes for 0.34",
        "Theme import from Zed",
        "Updater retries on 502",
        "Terminal tab reorder",
        "Bump GPUI to 0.4",
        "Remote QR pairing",
        "Tag the release",
        "Publish the notes",
        "Changelog format",
        "Move the update check",
        "Import the theme",
    ];
    let edit = |path: &str| wai_agent::FileDiff {
        path: path.into(),
        old_text: Some(String::new()),
        new_text: "a\n".into(),
    };
    let ago = |secs: u64| std::time::Instant::now().checked_sub(Duration::from_secs(secs));
    let now = lifecycle::unix_now();
    let tomorrow = lifecycle::preset_until(Preset::Tomorrow, chrono::Local::now())
        .map_or(now + 86400, |t| t.timestamp());
    let sessions: Vec<_> = workspace.read_with(cx, |w, _| w.sessions.clone());
    for (ix, (session, title)) in sessions.iter().zip(titles).enumerate() {
        session.update(cx, |s, cx| {
            s.rename(Some(title.into()), cx);
            s.agent = "claude".into();
            s.model.state = TurnState::Idle;
            s.since = ago([42, 72, 728, 41 * 60, 5 * 60, 86400, 3 * 86400][ix.min(6)]);
            match ix {
                0 => {
                    s.model.state = TurnState::NeedsYou;
                    s.model.items.push(ChatItem::Tool(crate::chat::ToolItem {
                        id: "t0".into(),
                        title: "Edit".into(),
                        kind: "edit".into(),
                        status: wai_agent::ToolStatus::InProgress,
                        text: String::new(),
                        diffs: vec![edit("ext_host/mod.rs"), edit("ext_host/tests.rs")],
                        locations: Vec::new(),
                        first_sight: Vec::new(),
                        expanded: false,
                        subagent: None,
                    }));
                    s.model.on_permission(wai_agent::PermissionRequest {
                        id: 1,
                        session: s.id.clone(),
                        tool_call_id: "t0".into(),
                        title: "Edit".into(),
                        diff: Some(edit("ext_host/mod.rs")),
                        options: Vec::new(),
                        subagent: None,
                    });
                }
                1 => {
                    s.model.state = TurnState::NeedsYou;
                    s.model.on_question(wai_agent::QuestionRequest {
                        id: 2,
                        session: s.id.clone(),
                        message: "which changelog format to follow".into(),
                        fields: Vec::new(),
                        subagent: None,
                    });
                }
                2 => s.model.state = TurnState::Working,
                3 => s.model.done = true,
                4 => s.model.plan_written = true,
                5 => s.set_lifecycle(
                    Lifecycle::Snoozed {
                        until: tomorrow,
                        at: now,
                    },
                    cx,
                ),
                6 => s.set_lifecycle(Lifecycle::Done, cx),
                _ => {}
            }
            s.sync_all(cx);
            cx.notify();
        });
    }
    let ids: Vec<String> = sessions
        .iter()
        .map(|s| s.read_with(cx, |s, _| s.id.clone()))
        .collect();
    workspace.update(cx, |w, cx| {
        w.groups = vec![wai_settings::SessionGroup {
            name: "Release 0.34".into(),
            collapsed: true,
            sessions: ids[7..11].to_vec(),
            color: 0,
        }];
        w.work_areas = vec![wai_settings::WorkArea {
            name: "theme-import".into(),
            collapsed: true,
            panes: vec![ids[11].clone()],
            focused: 0,
        }];
        cx.notify();
    });
    // The drafts: one in the list, one sent into a new worktree.
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_draft(
                    "claude".into(),
                    Some("Split bottom bar items".into()),
                    window,
                    cx,
                );
                w.open_draft("claude".into(), Some("dock dark".into()), window, cx);
                w.open_tool(crate::tools::Tool::Summary, window, cx);
            })
        })
        .ok();
    let draft = workspace.read_with(cx, |w, _| w.drafts.last().cloned());
    let Some(draft) = draft else {
        return eprintln!("wai: no draft");
    };
    for _ in 0..100 {
        if draft.read_with(cx, |d, _| d.repo.is_some()) {
            break;
        }
        executor.timer(Duration::from_millis(100)).await;
    }
    window
        .update(cx, |_, window, cx| {
            draft.update(cx, |d, cx| d.set_worktree(true, cx));
            workspace.update(cx, |w, cx| w.send_draft(draft.clone(), window, cx))
        })
        .ok();
    // The setup card waits for an answer: the script is not approved.
    // The chat of a start in progress lives in its draft until the session is ready.
    let asking = |w: &Workspace, cx: &App| {
        (w.drafts.iter())
            .filter_map(|d| d.read(cx).starting.clone())
            .find(|s| {
                (s.read(cx).model.waiting.iter()).any(|i| matches!(i, ChatItem::ScriptAsk(_)))
            })
    };
    let mut new = None;
    for _ in 0..200 {
        new = workspace.read_with(cx, asking);
        if new.is_some() {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
    let Some(new) = new else {
        return eprintln!("wai: no setup card");
    };
    // Only the words differ from what was typed: the worktree is named after the first four.
    new.update(cx, |s, cx| {
        s.rename(Some("Dark mode for the dock".into()), cx);
        for item in &mut s.model.items {
            if let ChatItem::User { text } = item {
                *text = "Make the dock follow dark mode, including the composer chips.".into();
            }
        }
        cx.notify();
    });
    executor.timer(Duration::from_millis(1500)).await;
}

/// Half a second of frames. Nothing asks an offscreen window for them, and what moves (a toast, a
/// menu) moves only from one to the next. A resizable group settles its sizes in a notify deferred
/// past the draw, so each draw gets its own update.
#[cfg(feature = "screenshot")]
async fn draw_frames(window: AnyWindowHandle, cx: &mut AsyncApp) {
    for _ in 0..30 {
        window
            .update(cx, |_, window, cx| window.draw(cx).clear(cx))
            .ok();
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
    }
}

/// Opens the first two history rows, one after the other in the same pane, then holds the first
/// one's Open row over a quarter of that pane (or its middle).
#[cfg(feature = "screenshot")]
async fn drag_open_row(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    zone: &str,
    cx: &mut AsyncApp,
) {
    use gpui_kit::test::TestWindowExt as _;
    for ix in 0..2 {
        for _ in 0..80 {
            if workspace.read_with(cx, |w, _| w.history_rows().len() > ix) {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
        }
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| {
                    if let Some(row) = w.history_rows().get(ix).map(|&row| row.clone()) {
                        w.resume(&row, false, window, cx);
                    }
                })
            })
            .ok();
        cx.background_executor().timer(Duration::from_secs(1)).await;
    }
    let x = match zone {
        "left" => 0.1,
        "right" => 0.9,
        _ => 0.5,
    };
    let points = window.update(cx, |_, window, cx| {
        window.draw(cx).clear(cx);
        let w = workspace.read(cx);
        let shown = |s| w.panes.iter().any(|p| p.session() == Some(s));
        let row = w.sessions.iter().position(|s| !shown(s))?;
        let from = window.try_find(("open", row))?.bounds().center();
        // The panes start after the list.
        let left = w.left_width(window);
        let first = w.panes_width.get() / w.panes.len() as f32;
        let to = point(left + first * x, window.viewport_size().height / 2.);
        Some((from, to))
    });
    let Ok(Some((from, to))) = points else {
        return eprintln!("wai: no Open row or session pane to drag");
    };
    let (none, left) = (Modifiers::none(), Some(MouseButton::Left));
    let mouse_move = |position, pressed_button| {
        let modifiers = none;
        MouseMoveEvent {
            position,
            pressed_button,
            modifiers,
        }
        .to_platform_input()
    };
    let mut events = vec![
        mouse_move(from, None),
        MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            modifiers: none,
            click_count: 1,
            first_mouse: false,
        }
        .to_platform_input(),
        mouse_move(from + point(px(8.), px(0.)), left),
        mouse_move(to, left),
    ];
    if std::env::var("WAI_SHOT_DROP").is_ok() {
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: to,
            modifiers: none,
            click_count: 1,
        };
        events.push(up.to_platform_input());
    }
    for event in events {
        window
            .update(cx, |_, window, cx| {
                window.dispatch_event(event, cx);
                window.draw(cx).clear(cx);
            })
            .ok();
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
    }
}

/// `WAI_SHOT_UI`: runs `steps`, in order, on the window as the scene left it. One that cannot run
/// says why, and the next one runs.
#[cfg(any(test, feature = "screenshot"))]
async fn ui_steps(steps: &str, window: AnyWindowHandle, cx: &mut AsyncApp) {
    // Where the scene left the pointer: on a menu's item, for one.
    let Ok(mut pointer) = window.update(cx, |_, window, _| window.mouse_position()) else {
        return;
    };
    for step in split_steps(steps) {
        let wait = ui_step(&step, &mut pointer, window, cx).unwrap_or_else(|why| {
            eprintln!("WAI_SHOT_UI: {why}");
            // On macOS stderr is wai's log file by now: whoever runs the capture reads stdout.
            if crate::log::path().is_some() {
                println!("WAI_SHOT_UI: {why}");
            }
            Duration::ZERO
        });
        hold(pointer, wait + Duration::from_millis(150), window, cx).await;
    }
}

/// The steps of a list. A comma right after `key:` or a modifier is that key, as in `key:cmd-,`.
#[cfg(any(test, feature = "screenshot"))]
fn split_steps(steps: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for step in steps.split(',').map(str::trim) {
        match list.last_mut() {
            Some(key)
                if step.is_empty() && key.starts_with("key:") && key.ends_with([':', '-']) =>
            {
                key.push(',')
            }
            _ => list.push(step.into()),
        }
    }
    list.retain(|step| !step.is_empty());
    list
}

/// Runs one step of `WAI_SHOT_UI` and says how long to wait after it, or why it cannot run.
/// `pointer` is where it leaves the pointer.
#[cfg(any(test, feature = "screenshot"))]
fn ui_step(
    step: &str,
    pointer: &mut Point<Pixels>,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Result<Duration, String> {
    use gpui_kit::test::TestWindowExt as _;
    let unread = || format!("cannot read the step {step}");
    let number = |text: &str| text.parse::<f32>().map_err(|_| unread());
    let modifiers = Modifiers::none();
    let (what, value) = step.split_once(':').ok_or_else(unread)?;
    // What the pointer does once it is there.
    let mut events = Vec::new();
    match what {
        "hover" | "click" | "press" | "rclick" | "dblclick" => {
            *pointer = ui_place(value, window, cx)?;
            let (button, clicks) = match what {
                "hover" => (MouseButton::Left, 0),
                "click" | "press" => (MouseButton::Left, 1),
                "dblclick" => (MouseButton::Left, 2),
                _ => (MouseButton::Right, 1),
            };
            for click_count in 1..=clicks {
                let down = MouseDownEvent {
                    button,
                    position: *pointer,
                    modifiers,
                    click_count,
                    first_mouse: false,
                };
                let up = MouseUpEvent {
                    button,
                    position: *pointer,
                    modifiers,
                    click_count,
                };
                events.extend([down.to_platform_input(), up.to_platform_input()]);
            }
            if what == "press" {
                events.pop();
            }
        }
        "move" | "drag" => {
            let (x, y) = value.split_once('x').ok_or_else(unread)?;
            *pointer = point(px(number(x)?), px(number(y)?));
        }
        "scroll" => {
            let (id, dy) = value.rsplit_once(':').ok_or_else(unread)?;
            // GPUI's delta is how far the content goes: the other way.
            let delta = ScrollDelta::Pixels(point(px(0.), px(-number(dy)?)));
            *pointer = ui_place(id, window, cx)?;
            let wheel = ScrollEvent {
                position: *pointer,
                delta,
                modifiers,
                ..ScrollEvent::default()
            };
            events.push(wheel.to_platform_input());
        }
        "key" => {
            let os = cx.update(|cx| cx.platform_info().os);
            Keystroke::parse_with_os(value, os).map_err(|why| why.to_string())?;
            (window.update(cx, |_, window, cx| window.press(value, cx))).ok();
            return Ok(Duration::ZERO);
        }
        "type" => {
            for ch in value.replace('+', " ").chars() {
                let ch = ch.to_string();
                (window.update(cx, |_, window, cx| window.input(&ch, cx))).ok();
            }
            return Ok(Duration::ZERO);
        }
        "wait" => {
            return value
                .parse()
                .map(Duration::from_millis)
                .map_err(|_| unread());
        }
        _ => return Err(unread()),
    }
    let held = (what == "drag").then_some(MouseButton::Left);
    events.insert(0, pointer_at(*pointer, held));
    for event in events {
        // An update of its own and a frame, as a real pointer's event has.
        window
            .update(cx, |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .ok();
        window
            .update(cx, |_, window, cx| window.draw(cx).clear(cx))
            .ok();
    }
    Ok(Duration::ZERO)
}

/// The middle of what shows of element `id`, the first from the top left; else that there is none,
/// and the ids there are.
#[cfg(any(test, feature = "screenshot"))]
fn ui_place(id: &str, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Point<Pixels>, String> {
    use gpui_kit::test::TestQueryExt as _;
    let shown = window.update(cx, |_, window, _| {
        let view = Bounds::new(Point::default(), window.viewport_size());
        let shown = window.elements().into_iter().filter(|e| e.visible());
        let named = shown.filter_map(|e| {
            let name = match e.path().last()? {
                ElementId::NamedInteger(name, number) => format!("{name}#{number}"),
                id => id.to_string(),
            };
            Some((name, e.bounds().intersect(&view).center()))
        });
        named.collect::<Vec<_>>()
    });
    let shown = shown.map_err(|why| why.to_string())?;
    if let Some((_, place)) = shown.iter().find(|(name, _)| name == id) {
        return Ok(*place);
    }
    let mut names: Vec<_> = shown.into_iter().map(|(name, _)| name).collect();
    names.sort();
    names.dedup();
    let more = match names.len().saturating_sub(200) {
        0 => String::new(),
        more => format!(", and {more} more"),
    };
    names.truncate(200);
    let names = names.join(", ");
    Err(format!("no element {id}, on screen: {names}{more}"))
}

/// The pointer moving to `position`, with the button `held` down.
#[cfg(any(test, feature = "screenshot"))]
fn pointer_at(position: Point<Pixels>, held: Option<MouseButton>) -> PlatformInput {
    MouseMoveEvent {
        position,
        pressed_button: held,
        modifiers: Modifiers::none(),
    }
    .to_platform_input()
}

/// Frames for `time` with the pointer at `pointer`, the last one drawn as it returns. The system
/// moves the pointer to the real mouse when a window becomes active or stops being, as those of
/// captures side by side do: it goes back, and stays up to 800 ms more, as what waits for it (a
/// hover card, 600 ms) starts over.
#[cfg(any(test, feature = "screenshot"))]
async fn hold(pointer: Point<Pixels>, time: Duration, window: AnyWindowHandle, cx: &mut AsyncApp) {
    let executor = cx.background_executor().clone();
    let mut end = executor.now() + time;
    // The real mouse, kept moving over the window, would hold it for ever.
    let last = end + Duration::from_secs(5);
    loop {
        let taken = window.update(cx, |_, window, cx| {
            // After a key nothing is hovered, wherever the pointer is.
            let taken = window.mouse_position() != pointer && !window.last_input_was_keyboard();
            if taken {
                window.dispatch_event(pointer_at(pointer, None), cx);
            }
            taken
        });
        window
            .update(cx, |_, window, cx| window.draw(cx).clear(cx))
            .ok();
        let now = executor.now();
        if taken.is_ok_and(|taken| taken) {
            end = end
                .max(now + time.min(Duration::from_millis(800)))
                .min(last);
        }
        if now >= end {
            return;
        }
        executor.timer(Duration::from_millis(16)).await;
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test; // not gpui_kit's, which `super::*` brings in

    use gpui_kit::component::input::{Input, InputState};

    use super::*;

    /// Writes down what the steps do to it.
    struct Pad {
        presses: Vec<String>,
        clicks: usize,
        list: ScrollHandle,
        field: Entity<InputState>,
        dots: usize,
    }

    impl Render for Pad {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let press =
                |pad: &mut Self, e: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>| {
                    pad.presses
                        .push(format!("{:?} {}", e.button, e.click_count))
                };
            // Away from the corner, where a test window has the real mouse.
            let row = (div().id(("row", 2usize)).size(px(40.)))
                .on_mouse_down(MouseButton::Left, cx.listener(press))
                .on_mouse_down(MouseButton::Right, cx.listener(press))
                .on_click(cx.listener(|pad, _, _, _| pad.clicks += 1))
                .tooltip(crate::campo::tip("a row"));
            let list = (div().id("list").h(px(40.)).overflow_y_scroll())
                .track_scroll(&self.list)
                .child(div().h(px(400.)));
            let field = div().id("field").child(Input::new(&self.field));
            let dots = (0..self.dots).map(|n| div().id(("dot", n)).size(px(1.)).test_support());
            (div().size_full().p(px(50.)))
                .child(row.test_support())
                .child(list.test_support())
                .child(field.test_support())
                .children(dots)
                .child(div().id("below").mt(px(5000.)).size(px(40.)).test_support())
        }
    }

    fn pad(cx: &mut TestAppContext) -> (Entity<Pad>, &mut VisualTestContext) {
        cx.update(|cx| crate::app::init(&Default::default(), cx));
        cx.add_window_view(|window, cx| Pad {
            presses: Vec::new(),
            clicks: 0,
            list: ScrollHandle::new(),
            field: cx.new(|cx| InputState::new(window, cx)),
            dots: 0,
        })
    }

    /// Runs `steps`, then says whether they ended within `ms`.
    fn run(steps: &'static str, ms: u64, cx: &mut VisualTestContext) -> bool {
        let done = cx.update(|window, cx| {
            let window = window.window_handle();
            cx.spawn(async move |cx| ui_steps(steps, window, cx).await)
        });
        cx.executor().advance_clock(Duration::from_millis(ms));
        let ended = done.is_ready();
        done.detach();
        ended
    }

    #[test]
    fn a_comma_can_be_the_key() {
        let steps = split_steps("hover:a, key:cmd-,,key:cmd--,type:x+y,,key:,");
        let expected = ["hover:a", "key:cmd-,", "key:cmd--", "type:x+y", "key:,"];
        assert_eq!(steps, expected);
    }

    #[gpui_kit::test]
    fn steps_reach_what_they_name(cx: &mut TestAppContext) {
        let (pad, cx) = pad(cx);
        let steps = "click:row#2,click:nowhere,rclick:row#2,dblclick:row#2,scroll:list:30,\
                     click:field,type:a+Bc,key:backspace,move:3x4";
        assert!(run(steps, 2000, cx));
        pad.read_with(cx, |pad, cx| {
            assert_eq!(pad.presses, ["Left 1", "Right 1", "Left 1", "Left 2"]);
            assert_eq!(pad.list.offset().y, px(-30.));
            assert_eq!(pad.field.read(cx).value(), "a B");
        });
        let pointer = cx.update(|window, _| window.mouse_position());
        assert_eq!(pointer, point(px(3.), px(4.)));
    }

    /// `press` leaves the button down, so nothing is clicked.
    #[gpui_kit::test]
    fn a_press_is_not_a_click(cx: &mut TestAppContext) {
        let (pad, cx) = pad(cx);
        assert!(run("click:row#2,press:row#2", 600, cx));
        pad.read_with(cx, |pad, _| {
            assert_eq!((pad.presses.len(), pad.clicks), (2, 1));
        });
    }

    /// A tooltip needs its wait, and shows even when the system moved the pointer in the middle.
    #[gpui_kit::test]
    fn a_hover_holds_until_the_picture(cx: &mut TestAppContext) {
        let (_, cx) = pad(cx);
        assert!(run("hover:row#2", 200, cx));
        assert!(cx.debug_bounds("tip").is_none());

        assert!(!run("move:0x0,hover:row#2,wait:600", 850, cx));
        assert!(cx.debug_bounds("tip").is_some());
        // Another window becomes active, and this one draws.
        cx.update(|window, cx| {
            window.bounds_changed(cx);
            window.draw(cx).clear(cx);
        });
        assert!(cx.debug_bounds("tip").is_none());
        cx.executor().advance_clock(Duration::from_millis(800));
        assert!(cx.debug_bounds("tip").is_some());
    }

    #[gpui_kit::test]
    fn a_step_that_cannot_run_says_why(cx: &mut TestAppContext) {
        let (pad, cx) = pad(cx);
        let window = cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.window_handle()
        });
        let mut app = cx.to_async();
        let mut why = |step| ui_step(step, &mut Point::default(), window, &mut app).unwrap_err();
        for step in [
            "hover",
            "fly:row#2",
            "wait:soon",
            "move:3",
            "scroll:list",
            "scroll:list:x",
        ] {
            assert_eq!(why(step), format!("cannot read the step {step}"));
        }
        assert!(why("key:cmd-a-b").starts_with("Invalid keystroke"));
        // Out of the window, it is not on screen.
        let missing = why("hover:below");
        let (says, ids) = missing.split_once(": ").unwrap();
        assert_eq!(says, "no element below, on screen");
        assert!(
            ids.starts_with("field, ") && ids.ends_with(", list, row#2"),
            "{ids}"
        );

        pad.update(cx, |pad, cx| {
            pad.dots = 300;
            cx.notify();
        });
        cx.run_until_parked();
        let ids = ui_step(
            "hover:below",
            &mut Point::default(),
            window,
            &mut cx.to_async(),
        );
        let ids = ids.unwrap_err();
        assert_eq!(ids.split(", ").count(), 202, "{ids}");
        assert!(ids.ends_with(" more"), "{ids}");
    }
}
