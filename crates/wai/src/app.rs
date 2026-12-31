use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::CursorBlink;
use gpui_kit::component::{Theme, TitleBar, WindowExt as _};
use gpui_kit::*;
use wai_settings::{Settings, Template, unapproved};

use crate::campo;
use crate::settings_view::Section;
use crate::workspace::{CHOOSE_AI, FOOTER, TOP_BAR, Workspace};

#[cfg(any(test, feature = "demo"))]
mod shots;
#[cfg(feature = "demo")]
use shots::{open_files, run_in_terminal, send_prompt};
#[cfg(feature = "screenshot")]
use shots::{screenshot, shot_tree};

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
        ToggleFiles,
        SearchProject,
        ToggleDevTools,
        ToggleDone,
        NextProject,
        PrevProject,
        CloseProject,
        ReopenProject
    ]
);

/// ⌘⌥1…⌘⌥4: focuses pane `.0` (from 0), as ⌘⌥→ does the next one.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = wai, no_json)]
pub struct FocusPane(pub usize);

/// ⌘1…⌘9: shows the project tab `.0` (from 0).
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = wai, no_json)]
pub struct ShowProject(pub usize);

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
    // Toasts stay above the footer; `Workspace::place_toasts` sets the rest, for each window.
    Theme::update(cx, |theme| {
        theme.notification.margins.bottom = px(FOOTER + 12.)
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
        ("secondary-alt-1", Box::new(FocusPane(0)), workspace),
        ("secondary-alt-2", Box::new(FocusPane(1)), workspace),
        ("secondary-alt-3", Box::new(FocusPane(2)), workspace),
        ("secondary-alt-4", Box::new(FocusPane(3)), workspace),
        ("secondary-1", Box::new(ShowProject(0)), workspace),
        ("secondary-2", Box::new(ShowProject(1)), workspace),
        ("secondary-3", Box::new(ShowProject(2)), workspace),
        ("secondary-4", Box::new(ShowProject(3)), workspace),
        ("secondary-5", Box::new(ShowProject(4)), workspace),
        ("secondary-6", Box::new(ShowProject(5)), workspace),
        ("secondary-7", Box::new(ShowProject(6)), workspace),
        ("secondary-8", Box::new(ShowProject(7)), workspace),
        ("secondary-9", Box::new(ShowProject(8)), workspace),
        ("ctrl-tab", Box::new(NextProject), workspace),
        ("ctrl-shift-tab", Box::new(PrevProject), workspace),
        ("secondary-shift-w", Box::new(CloseProject), workspace),
        ("secondary-shift-t", Box::new(ReopenProject), workspace),
        ("secondary-o", Box::new(OpenFolder), workspace),
        ("secondary-shift-p", Box::new(OpenPalette), workspace),
        ("secondary-k", Box::new(OpenPalette), workspace),
        ("secondary-,", Box::new(OpenSettings), workspace),
        ("secondary-shift-k", Box::new(FilterSessions), workspace),
        ("secondary-alt-r", Box::new(ToggleReview), workspace),
        ("secondary-shift-e", Box::new(ToggleFiles), workspace),
        ("secondary-shift-f", Box::new(SearchProject), workspace),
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
        // The lights sit at the start of the top bar: 14 px buttons on its centre line. Its
        // content starts after them (`render_top_bar`).
        if let Some(titlebar) = base.titlebar.as_mut() {
            titlebar.traffic_light_position = Some(point(px(16.), px((TOP_BAR - 14.) / 2.)));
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
            window_min_size: Some(size(px(620.), px(440.))),
            ..base
        };
        #[cfg(feature = "screenshot")]
        if let (Ok(json), Ok(png)) = (std::env::var("WAI_SHOT_TREE"), std::env::var("WAI_SHOT")) {
            // The user's own themes too, as the window would load them.
            let dir = wai_settings::config_dir();
            crate::appearance::apply(&settings, Some(&dir), &[], None, cx);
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
            let (window, workspace) = opened.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                shots::open_first_panel(window, &workspace, cx);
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
