use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::CursorBlink;
use gpui_kit::component::{Theme, TitleBar, WindowExt as _};
use gpui_kit::*;
use wai_settings::{Settings, Template, unapproved};

use crate::campo;
use crate::settings_view::Section;
use crate::workspace::{CHOOSE_AI, Workspace};

actions!(
    wai,
    [
        Quit,
        NewSession,
        ToggleTerminal,
        NewTerminal,
        CloseTerminal,
        NextTerminal,
        PrevTerminal,
        ClosePane,
        FocusNextPane,
        FocusPrevPane,
        OpenFolder,
        CancelTurn,
        Paste,
        CopySelection,
        Save,
        OpenPalette,
        OpenSettings,
        ToggleAgents,
        ToggleSidebar,
        FilterSessions,
        ToggleBrowser,
        ToggleReview,
        ToggleDevTools,
        ToggleDone
    ]
);

/// ⌘1…⌘4: focuses pane `.0` (from 0), as ⌘⌥→ does the next one.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = wai, no_json)]
pub struct FocusPane(pub usize);

/// Everything a window needs before it opens: components, theme, caret blink, keymap.
pub fn init(settings: &Settings, cx: &mut App) {
    gpui_kit::init(cx);
    // Tests never touch the real Keychain.
    let secrets = if cfg!(test) {
        wai_settings::Secrets::memory()
    } else {
        wai_settings::Secrets::os()
    };
    cx.set_global(crate::ext_host::ExtSecrets(secrets));
    crate::appearance::apply(settings, None, &[], None, cx);
    // Toasts sit above the status bar at the right, clear of the toolbar and the inspector's top.
    Theme::update(cx, |theme| {
        theme.notification.placement = Anchor::BottomRight;
        theme.notification.margins = gpui_kit::component::Edges {
            top: px(64.),
            right: px(16.),
            bottom: px(40.),
            left: px(16.),
        };
        theme.notification.width = px(340.);
    });
    // A focused editor otherwise blinks its caret forever (~0.9% CPU while idle).
    Theme::update(cx, |theme| {
        theme.cursor_blink = CursorBlink::default().with_idle_timeout(Duration::from_secs(5))
    });
    bind_keys(cx);
}

fn bind_keys(cx: &mut App) {
    let workspace = Some("Workspace");
    // ctrl-v (ctrl-c) reaches the shell as a literal ^V (^C), so other platforms paste (copy)
    // with ctrl-shift-v (ctrl-shift-c).
    let (paste, copy) = if cfg!(target_os = "macos") {
        ("cmd-v", "cmd-c")
    } else {
        ("ctrl-shift-v", "ctrl-shift-c")
    };
    let mut keymap: Vec<(&str, Box<dyn Action>, Option<&str>)> = vec![
        ("secondary-q", Box::new(Quit), None),
        ("secondary-n", Box::new(NewSession), workspace),
        ("ctrl-`", Box::new(ToggleTerminal), workspace),
        ("secondary-t", Box::new(NewTerminal), workspace),
        ("secondary-w", Box::new(CloseTerminal), Some("Terminal")),
        // GPUI reports a shifted symbol key as the symbol with `shift` cleared: cmd-shift-] is cmd-}.
        ("secondary-}", Box::new(NextTerminal), Some("Terminal")),
        ("secondary-{", Box::new(PrevTerminal), Some("Terminal")),
        ("secondary-alt-b", Box::new(ToggleAgents), workspace),
        ("secondary-b", Box::new(ToggleSidebar), workspace),
        // A session leaves the screen and stays open; R20: an editor closes its active tab.
        ("secondary-w", Box::new(ClosePane), workspace),
        ("secondary-s", Box::new(Save), workspace),
        ("secondary-e", Box::new(ToggleDone), workspace),
        ("secondary-alt-right", Box::new(FocusNextPane), workspace),
        ("secondary-alt-left", Box::new(FocusPrevPane), workspace),
        ("secondary-1", Box::new(FocusPane(0)), workspace),
        ("secondary-2", Box::new(FocusPane(1)), workspace),
        ("secondary-3", Box::new(FocusPane(2)), workspace),
        ("secondary-4", Box::new(FocusPane(3)), workspace),
        ("secondary-o", Box::new(OpenFolder), workspace),
        ("secondary-shift-p", Box::new(OpenPalette), workspace),
        ("secondary-,", Box::new(OpenSettings), workspace),
        ("secondary-k", Box::new(FilterSessions), workspace),
        ("secondary-alt-r", Box::new(ToggleReview), workspace),
        // The prompt box lets Escape through (it has nothing to clear).
        ("escape", Box::new(CancelTurn), Some("ChatSession")),
        (paste, Box::new(Paste), Some("Terminal")),
        (copy, Box::new(CopySelection), Some("Terminal")),
    ];
    if crate::browser::BUILT {
        keymap.push(("secondary-shift-b", Box::new(ToggleBrowser), workspace));
        keymap.push(("alt-secondary-i", Box::new(ToggleDevTools), workspace));
    }
    if cfg!(not(target_os = "macos")) {
        let terminal = terminal_ctrl_keymap().into_iter();
        keymap.extend(terminal.map(|(keys, action)| (keys, action, Some("Terminal"))));
    }
    // `KeyBinding::new` rejects `secondary-`; `load` resolves it for the host OS.
    let bindings: Vec<_> = keymap
        .into_iter()
        .map(|(keys, action, context)| {
            let context = context.map(|c| Rc::new(KeyBindingContextPredicate::parse(c).unwrap()));
            KeyBinding::load(keys, action, context, false, None, cx).unwrap()
        })
        .collect();
    cx.bind_keys(bindings);
}

/// Off macOS (Windows, and Linux alike), in the Terminal context: `NoAction` hides the app's
/// ctrl-c/v/n/w/t/o/q/k (`secondary-` is ctrl there), so they reach the shell, and the app's
/// actions move to ctrl-shift.
fn terminal_ctrl_keymap() -> [(&'static str, Box<dyn Action>); 14] {
    [
        ("ctrl-c", Box::new(NoAction)),
        ("ctrl-v", Box::new(NoAction)),
        ("ctrl-n", Box::new(NoAction)),
        ("ctrl-w", Box::new(NoAction)),
        ("ctrl-t", Box::new(NoAction)),
        ("ctrl-o", Box::new(NoAction)),
        ("ctrl-q", Box::new(NoAction)),
        ("ctrl-k", Box::new(NoAction)),
        ("ctrl-shift-n", Box::new(NewSession)),
        ("ctrl-shift-t", Box::new(NewTerminal)),
        ("ctrl-shift-w", Box::new(CloseTerminal)),
        ("ctrl-shift-o", Box::new(OpenFolder)),
        ("ctrl-shift-q", Box::new(Quit)),
        ("ctrl-shift-k", Box::new(FilterSessions)),
    ]
}

/// `notices`: what the settings left out, shown once in the window (a reload shows only new
/// ones); `template_notices`, what the templates did.
/// `state_path`: where the open sessions, the project and the terminal's visibility are kept.
// ponytail: one more launch input than clippy likes; a struct when the next one arrives.
#[allow(clippy::too_many_arguments)]
pub fn run(
    project: PathBuf,
    settings: Settings,
    templates: Vec<Template>,
    notices: Vec<String>,
    template_notices: Vec<String>,
    settings_error: Option<String>,
    state_path: PathBuf,
    update_notice: Option<(String, bool)>,
    sync_owner: bool,
) {
    // Without the asset source every component icon (status, chevrons) renders blank.
    // The whole Lucide catalog: an extension may name any of its icons.
    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);
    app.run(move |cx| {
        init(&settings, cx);
        // Quit is the workspace's: it asks about unsaved edits first.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        // macOS: the top bar is the title bar (transparent, traffic lights inline). It moves and
        // zooms the window itself, so AppKit must not as well (`app_owns_titlebar_drag`).
        let mut base = if cfg!(target_os = "macos") {
            TitleBar::window_options()
        } else {
            WindowOptions::default()
        };
        // The lights sit over the rail column's 44 px top row (`sidebar::TOP_ROW`), inside the
        // glass panel's 8 px inset: 14 px buttons 20 px apart, centred in the 72 px column.
        if let Some(titlebar) = base.titlebar.as_mut() {
            titlebar.traffic_light_position = Some(point(px(8. + 1. + 9.), px(8. + 1. + 15.)));
        }
        // `WAI_SHOT_SIZE=<w>x<h>` sizes the window of a screenshot build.
        #[cfg(feature = "screenshot")]
        let window_size = (std::env::var("WAI_SHOT_SIZE").ok())
            .and_then(|s| {
                let (w, h) = s.split_once('x')?;
                Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
            })
            .unwrap_or(size(px(1400.), px(900.)));
        #[cfg(not(feature = "screenshot"))]
        let window_size = size(px(1400.), px(900.));
        // A screenshot opens on a display tall enough for the whole window (the OS clamps it to
        // the screen, menu bar included), so the picture comes out at the size asked for.
        #[cfg(feature = "screenshot")]
        let display_id = (cx.displays().into_iter())
            .find(|d| d.bounds().size.height >= window_size.height + px(64.))
            .map(|d| d.id());
        #[cfg(not(feature = "screenshot"))]
        let display_id = None;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                display_id,
                window_size,
                cx,
            ))),
            display_id,
            ..base
        };
        #[cfg(feature = "screenshot")]
        if let (Ok(json), Ok(png)) = (std::env::var("WAI_SHOT_TREE"), std::env::var("WAI_SHOT")) {
            shot_tree(PathBuf::from(json), png, options, cx);
            return;
        }
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Workspace::new(project, settings, Some(state_path), true, window, cx))
        })
        .expect("open window");
        let (window, workspace) = opened.clone();
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| {
                    w.templates = templates;
                    w.settings_error = settings_error;
                    w.show_load_notices(notices, window, cx);
                    // Before any agent or terminal: they take the links' `BROWSER` at spawn.
                    w.serve_links(window, cx);
                    w.serve_agent_tools(window, cx);
                    if w.settings_error.is_none() {
                        w.start_agent(cx);
                    }
                    w.watch_project(window, cx);
                    w.watch_settings(window, cx);
                    // Before the extensions: those with synced data wait for its download.
                    w.sync_owner = sync_owner;
                    w.start_sync(cx);
                    // Before `restore`: a saved session may be an extension agent's.
                    w.start_extensions(cx);
                    // Before `restore`: restored sessions get their browser server.
                    w.serve_browser(window, cx);
                    // The user folder's and the extensions' themes need the real folders.
                    w.reapply_appearance(window, cx);
                    w.restore(window, cx);
                    // `restore` may have checked already, through `set_project`.
                    if matches!(w.mcp, crate::settings_view::claude::McpCheck::NotRun) {
                        w.auto_check_mcp(cx);
                    }
                    w.suggest_extensions(window, cx);
                    if w.settings_error.is_some() {
                        w.open_settings(Section::Ai, None, window, cx);
                    } else if w.default_agent().is_none() {
                        w.open_settings(Section::Ai, Some(CHOOSE_AI), window, cx);
                    }
                    // After Settings opens, so the approval lands on top.
                    let pending = unapproved(&Settings::default(), &w.settings, &w.approved);
                    w.ask_approval(pending, window, cx);
                });
                if let Some((text, failed)) = update_notice {
                    let note = match failed {
                        true => campo::toast::warn(text, cx).autohide(false),
                        false => campo::toast::done(text, cx),
                    };
                    window.push_notification(note, cx);
                }
                for notice in template_notices {
                    window.push_notification(campo::toast::warn(notice, cx).autohide(false), cx);
                }
            })
            .expect("window just opened");
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.check_updates(true, window, cx))
            })
            .ok();
        cx.activate(true);

        #[cfg(feature = "demo")]
        if let Ok(prompt) = std::env::var("WAI_SHOT_PROMPT") {
            send_prompt(opened.clone(), prompt, cx);
        }
        #[cfg(feature = "demo")]
        if let Ok(command) = std::env::var("WAI_SHOT_TERMINAL") {
            let window = opened.0;
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                run_in_terminal(window, &command, cx).await;
            })
            .detach();
        }
        #[cfg(feature = "demo")]
        if std::env::var("WAI_SHOT_PANEL").is_ok() && cfg!(not(feature = "screenshot")) {
            let workspace = opened.1.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                workspace.update(cx, |w, cx| {
                    let first = w.ext_host.read(cx).panels().first();
                    if let Some(panel) = first.map(|p| p.view.entity_id()) {
                        w.sidebar_tab = crate::sidebar::SidebarTab::Panel(panel);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        #[cfg(feature = "demo")]
        if let Ok(files) = std::env::var("WAI_SHOT_OPEN") {
            open_files(opened.clone(), files, cx);
        }
        #[cfg(feature = "screenshot")]
        if let Ok(path) = std::env::var("WAI_SHOT") {
            screenshot(opened, path, cx);
        }
    });
}

/// Scripted run (screen locked, no keyboard): after 2 s, opens a session and types `prompt`.
#[cfg(feature = "demo")]
fn send_prompt(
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
fn open_files(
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
async fn run_in_terminal(window: AnyWindowHandle, command: &str, cx: &mut AsyncApp) {
    let executor = cx.background_executor().clone();
    window
        .update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(ToggleTerminal), cx)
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
/// the fake agent (`--sessions 10`) and the mode.
/// `WAI_SHOT_AGENT_TOOLS=children`: see `agent_tools_shot`, run like `WAI_SHOT_LIFECYCLE` with the
/// fake agent at `--sessions 12` and `WAI_SHOT_SIZE=1512x982`.
/// `WAI_SHOT_SUBAGENTS=running|folded|needs`: see `subagents_shot`, run like `WAI_SHOT_AGENT_TOOLS`
/// with the fake agent at `--sessions 9` and `WAI_SHOT_SIZE=1512x982`.
/// `WAI_SHOT_REVIEW=1`: see `review_shot`, run like `WAI_SHOT_LIFECYCLE` with the fake agent at
/// `--sessions 6`.
/// `WAI_SHOT_SOURCE_CONTROL=staged|menu|pr|failed`: see `source_control_shot`, run like
/// `WAI_SHOT_REVIEW` with the fake agent at `--sessions 16`.
/// `WAI_SHOT_WORKTREES=page|setup`: see `worktrees_shot`, run like `WAI_SHOT_SOURCE_CONTROL` with
/// the fake agent at `--sessions 12`, a throwaway repository and a `gh` on the `PATH`.
/// `WAI_SHOT_HISTORY=1`, with any of the above: the sidebar's History tab.
/// `WAI_SHOT_DRAG=left|center|right`: see `drag_open_row`.
#[cfg(feature = "screenshot")]
fn screenshot(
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
            // `WAI_SHOT_AGENTS`: the Agents tab (fase-2-agents.png).
            if std::env::var("WAI_SHOT_AGENTS").is_ok() {
                workspace.update(cx, |w, cx| {
                    w.sidebar_tab = crate::sidebar::SidebarTab::Agents;
                    cx.notify();
                });
                executor.timer(Duration::from_millis(500)).await;
            }
        } else if std::env::var("WAI_SHOT_EDITOR").is_ok() {
            executor.timer(Duration::from_secs(1)).await;
            workspace.update(cx, |w, cx| {
                w.sidebar_tab = crate::sidebar::SidebarTab::Files;
                for dir in ["crates", "crates/wai", "crates/wai/src"] {
                    let dir = w.project.join(dir);
                    w.files.update(cx, |files, cx| files.toggle(dir, cx));
                }
            });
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
                        w.sidebar_tab = crate::sidebar::SidebarTab::Search;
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
        } else if std::env::var("WAI_SHOT_TOAST").is_ok() {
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
            executor.timer(Duration::from_secs(1)).await;
        } else if std::env::var("WAI_SHOT_PALETTE").is_ok() {
            window
                .update(cx, |_, window, cx| {
                    window.dispatch_action(Box::new(OpenPalette), cx)
                })
                .ok();
            executor.timer(Duration::from_millis(500)).await;
        } else if std::env::var("WAI_SHOT_PANEL").is_ok() {
            workspace.update(cx, |w, cx| {
                let first = w.ext_host.read(cx).panels().first();
                if let Some(panel) = first.map(|p| p.view.entity_id()) {
                    w.sidebar_tab = crate::sidebar::SidebarTab::Panel(panel);
                    cx.notify();
                }
            });
            executor.timer(Duration::from_millis(500)).await;
        } else if let Ok(dir) = std::env::var("WAI_SHOT_FILES") {
            workspace.update(cx, |w, cx| {
                w.sidebar_tab = crate::sidebar::SidebarTab::Files;
                let dir = w.project.join(dir);
                w.files.update(cx, |files, cx| files.toggle(dir, cx));
            });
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
            run_in_terminal(window, "echo wai", cx).await;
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
                w.sidebar_tab = crate::sidebar::SidebarTab::History;
                cx.notify();
            });
        }
        // A resizable group settles its sizes in a notify deferred past the draw, so each
        // draw gets its own update.
        for _ in 0..3 {
            window
                .update(cx, |_, window, cx| window.draw(cx).clear(cx))
                .ok();
            executor.timer(Duration::from_millis(100)).await;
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

/// `WAI_SHOT_TREE`: the panel tree in `json` (the `panel` value an extension sends), under the
/// sidebar's card, saved to `png` after 1 s; wai quits.
#[cfg(feature = "screenshot")]
struct ShotTree(Entity<crate::ext_panel::ExtPanel>);

#[cfg(feature = "screenshot")]
impl Render for ShotTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_1()
            .bg(gpui_kit::component::ActiveTheme::theme(&**cx).sidebar)
            .child(
                crate::aurora::card(false, cx)
                    .size_full()
                    .py_2()
                    .child(self.0.clone()),
            )
    }
}

#[cfg(feature = "screenshot")]
fn shot_tree(json: PathBuf, png: String, options: WindowOptions, cx: &mut App) {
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
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.sessions.len() >= rows.len()) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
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
    window
        .update(cx, |_, window, cx| {
            let shown = sessions[1].clone();
            workspace.update(cx, |w, cx| w.show(shown, false, window, cx))
        })
        .ok();
    executor.timer(Duration::from_millis(1000)).await;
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
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.sessions.len() >= rows.len()) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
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
                    s.subagents_open = true;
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
                        s.subagents_open = true;
                        s.idle_open = true;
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
                    } else {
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
/// `WAI_SHOT_LIFECYCLE`: ten resumed fake sessions spread over the sidebar's sections. `inbox`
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
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.sessions.len() >= rows.len()) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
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
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.sessions.len() >= rows.len()) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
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
                w.agents_collapsed = true;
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
    dir
}

/// `WAI_SHOT_SOURCE_CONTROL=staged|menu|pr|failed`: the commit-pr screens, run like
/// `WAI_SHOT_REVIEW` (fake agent at `--sessions 16`, `[theme] mode` for light or dark). Sixteen
/// resumed sessions fill the sidebar as in the captures; "Updater retries on 502" is focused with
/// the inspector open on a throwaway repository (`source_control_repo`) and a set `PullRequest`
/// (`gh` is off, nothing is read). `staged`: Staged and Changes, empty message; `menu`: a drafted
/// message and the split button's menu; `pr`: Stage All, PR #42 with checks running; `failed`:
/// failed checks, Watching and the wake's event row.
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
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.sessions.len() >= rows.len()) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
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
                    if failed {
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
                w.agents_collapsed = false;
                w.show(focus.clone(), false, window, cx);
                w.refresh_source_control(cx);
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
        // One open session in the `theme-import` worktree: its menu shows "Go to Its Session"
        // and a disabled "Delete Worktree…".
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
    for _ in 0..200 {
        if workspace.read_with(cx, |w, _| w.sessions.len() >= rows.len()) {
            break;
        }
        executor.timer(Duration::from_millis(50)).await;
    }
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
                w.agents_collapsed = false;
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

#[cfg(feature = "screenshot")]
async fn drag_open_row(
    (window, workspace): (AnyWindowHandle, Entity<Workspace>),
    zone: &str,
    cx: &mut AsyncApp,
) {
    use gpui_kit::test::TestWindowExt as _;
    let x = match zone {
        "left" => 0.1,
        "right" => 0.9,
        _ => 0.5,
    };
    let points = window.update(cx, |_, window, cx| {
        window.draw(cx).clear(cx);
        let w = workspace.read(cx);
        let row = w.sessions.len().checked_sub(1)?;
        let first = w.panes[0].session()?.entity_id();
        let from = window.try_find(("open", row))?.bounds().center();
        let (title, close) = {
            let pane = window.within(ElementId::View(first));
            (
                pane.find("session-title").bounds(),
                pane.find("session-close").bounds(),
            )
        };
        // The header's 12 px padding on each side.
        let (left, right) = (title.left() - px(12.), close.right() + px(12.));
        let to = point(
            left + (right - left) * x,
            window.viewport_size().height / 2.,
        );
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

#[cfg(test)]
mod tests {
    /// Off macOS, terminal focused: the shell gets ctrl-c/v/n/w/t/o/q, the app's actions move to
    /// ctrl-shift (copy and paste are ctrl-shift-c/v off macOS already).
    #[test]
    fn windows_terminal_keymap_table() {
        let table: Vec<(&str, &str)> = super::terminal_ctrl_keymap()
            .iter()
            .map(|(keys, action)| (*keys, action.name()))
            .collect();
        let shell = "zed::NoAction";
        let expected = [
            ("ctrl-c", shell),
            ("ctrl-v", shell),
            ("ctrl-n", shell),
            ("ctrl-w", shell),
            ("ctrl-t", shell),
            ("ctrl-o", shell),
            ("ctrl-q", shell),
            ("ctrl-k", shell),
            ("ctrl-shift-n", "wai::NewSession"),
            ("ctrl-shift-t", "wai::NewTerminal"),
            ("ctrl-shift-w", "wai::CloseTerminal"),
            ("ctrl-shift-o", "wai::OpenFolder"),
            ("ctrl-shift-q", "wai::Quit"),
            ("ctrl-shift-k", "wai::FilterSessions"),
        ];
        assert_eq!(table, expected);
    }
}
