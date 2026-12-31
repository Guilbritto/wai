//! The browser, Review and extension panes.

use super::*;

/// R57: an extension's sessions reuse the pane of its last one (R61: unless the user is in
/// it), never a pane showing the user's session; with no pane free they open in the open
/// list only. None takes the focus.
#[gpui_kit::test]
fn extension_opens_never_replace_user_sessions(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let (workspace, cx) = open(cx, fake_settings(""));
    let mine = start_now(&workspace, cx);
    let ext = wai_ext::ExtId::new("opener").unwrap();
    let theirs = |prompt: &str, cx: &mut VisualTestContext| {
        let n = workspace.read_with(cx, |w, _| w.sessions.len());
        let (prompt, by) = (Some(prompt.to_string()), Some((ext.clone(), None, false)));
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.start_session("fake".into(), prompt, false, by, window, cx)
            })
        });
        wait_until(cx, "their session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == n + 1)
        });
        workspace.read_with(cx, |w, _| w.sessions[n].clone())
    };

    let first = theirs("one", cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 2, "a pane beside the user's");
        assert_eq!(w.panes[0].session(), Some(&mine));
        assert_eq!(w.panes[1].session(), Some(&first));
        assert_eq!(w.focused_pane, 0);
    });

    let second = theirs("two", cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 2, "its last session's pane, no new one");
        assert_eq!(w.panes[0].session(), Some(&mine));
        assert_eq!(w.panes[1].session(), Some(&second));
    });

    // R61: not while the user is in that pane.
    workspace.update(cx, |w, _| w.focused_pane = 1);
    let third = theirs("three", cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), 3);
        assert_eq!(w.panes[1].session(), Some(&second));
        assert_eq!(w.panes[2].session(), Some(&third));
        assert_eq!(w.focused_pane, 1);
    });

    // Every pane the user's (a session, two starts) but the focused one, empty and saying
    // why their own start failed: none is free (R61: not even the focused empty pane).
    let users = |ticket| Pane::Preparing {
        agent: "fake".into(),
        ticket,
        by_extension: None,
    };
    workspace.update(cx, |w, _| {
        let failed = Pane::Empty(Some("Could not start".into()));
        w.panes = vec![Pane::Session(mine.clone()), users(90), users(91), failed];
        w.focused_pane = 3;
    });
    let fourth = theirs("four", cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.panes.len(), crate::workspace::MAX_PANES);
        assert_eq!(w.panes[0].session(), Some(&mine));
        assert!(
            w.panes[1..3]
                .iter()
                .all(|p| matches!(p, Pane::Preparing { .. }))
        );
        assert!(matches!(&w.panes[3], Pane::Empty(Some(why)) if why == "Could not start"));
        assert!(w.sessions.contains(&fourth), "in the open list only");
    });
}

// macOS only: on the Windows runner these fake-agent-heavy tests starved the agent tests that
// ran after them.
#[cfg(all(browser, target_os = "macos"))]
mod browser {
    use super::*;
    use crate::browser::AgentState;

    /// `open` with the first `n` history rows resumed: the first in pane 0, each other in a new
    /// pane to the right.
    fn with_sessions(
        n: usize,
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.executor().allow_parking(); // the fake agent is a real process
        let (workspace, cx) = open(cx, history_settings(n));
        let rows = load_history(&workspace, n, cx);
        for (i, row) in rows.iter().enumerate() {
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.resume(row, i > 0, window, cx)));
        }
        // Wide enough for a page beside each of `MAX_PANES` panes.
        cx.simulate_resize(size(px(4000.), px(900.)));
        cx.run_until_parked();
        (workspace, cx)
    }

    fn toggle_browser(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.toggle_browser(&app::ToggleBrowser, window, cx)
            })
        });
        cx.run_until_parked();
    }

    fn focus(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(ix, window, cx)));
    }

    fn browser_in(
        workspace: &Entity<Workspace>,
        ix: usize,
        cx: &mut VisualTestContext,
    ) -> Entity<crate::browser::BrowserPane> {
        workspace.read_with(cx, |w, _| match &w.panes[ix] {
            Pane::Browser(browser) => browser.clone(),
            _ => panic!("pane {ix} is no browser"),
        })
    }

    fn browser_panes(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
        workspace.read_with(cx, |w, _| {
            (w.panes.iter())
                .filter(|p| matches!(p, Pane::Browser(_)))
                .count()
        })
    }

    /// ⌘⇧B from behind Settings or Extensions shows the page that is open; there, it hides it.
    #[gpui_kit::test]
    fn browser_key_shows_a_covered_page(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        toggle_browser(&workspace, cx);
        for extensions in [false, true] {
            focus(&workspace, 0, cx);
            cx.update(|window, cx| {
                workspace.update(cx, |w, cx| match extensions {
                    true => drop(w.show_extensions(window, cx)),
                    false => w.open_settings(crate::settings_view::Section::Ai, None, window, cx),
                })
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("secondary-shift-b");
            cx.run_until_parked();
            let covered =
                workspace.read_with(cx, |w, _| w.settings_view().is_some() || w.extensions_open);
            assert!(!covered, "extensions: {extensions}");
            assert_eq!(browser_panes(&workspace, cx), 1, "extensions: {extensions}");
        }
        cx.simulate_keystrokes("secondary-shift-b");
        cx.run_until_parked();
        assert_eq!(browser_panes(&workspace, cx), 0);
    }

    #[gpui_kit::test]
    fn session_tokens_differ(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        let tokens: Vec<String> = workspace.read_with(cx, |w, cx| {
            (w.sessions.iter())
                .map(|s| s.read(cx).browser_token.clone())
                .collect()
        });
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].len(), 32);
        assert_ne!(tokens[0], tokens[1]);
    }

    /// A click on a session brings its page back beside it, unless the user hid the page.
    #[gpui_kit::test]
    fn a_shown_session_brings_its_page(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        let (s0, s1) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        let show = |s: &Entity<ChatSession>, cx: &mut VisualTestContext| {
            let s = s.clone();
            cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(s, false, window, cx)));
            cx.run_until_parked();
        };
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        let page = browser_in(&workspace, 2, cx);
        show(&s1, cx);
        assert_eq!(browser_panes(&workspace, cx), 0);
        show(&s0, cx);
        assert_eq!(browser_in(&workspace, 1, cx), page);
        assert_eq!(workspace.read_with(cx, |w, _| w.focused_pane), 0);

        cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(1, window, cx)));
        show(&s1, cx);
        show(&s0, cx);
        assert_eq!(browser_panes(&workspace, cx), 0, "the user hid it");
        toggle_browser(&workspace, cx);
        show(&s1, cx);
        show(&s0, cx);
        assert_eq!(browser_in(&workspace, 1, cx), page);
    }

    /// Agents and terminals get `BROWSER` while links open in wai, and lose it with the
    /// setting; a link no page can take goes to the system browser.
    #[gpui_kit::test]
    fn links_follow_the_setting(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.serve_links(window, cx)));
        let names = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| crate::links::env(cx).into_iter().map(|(n, _)| n))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(cx), ["BROWSER", "WAI_LINKS"]);
        let opened = cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.open_link("https://example.com", window, cx))
        });
        assert!(!opened, "no CEF in tests: no page takes it");
        let mut off = workspace.read_with(cx, |w, _| w.settings.clone());
        off.browser.open_links = false;
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.apply_settings(off, Vec::new(), window, cx))
        });
        assert!(names(cx).is_empty());
    }

    #[gpui_kit::test]
    fn resolve_unknown_token_is_an_error(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let found = cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.resolve_browser("nope", window, cx))
        });
        assert!(found.is_err());
        assert_eq!(browser_panes(&workspace, cx), 0);
    }

    /// An agent may connect before the pane was ever opened: its page opens beside the session,
    /// and focus stays where it was.
    #[gpui_kit::test]
    fn agent_before_the_pane_opens_it(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let token = pane_session(&workspace, 0, cx).read_with(cx, |s, _| s.browser_token.clone());
        let found = cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.resolve_browser(&token, window, cx))
        });
        // No CEF in tests: the page is unavailable, and the pane says why.
        assert!(found.is_err());
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_), Pane::Browser(_)]));
            assert_eq!(w.focused_pane, 0);
        });
    }

    #[gpui_kit::test]
    fn background_agent_keeps_its_page_hidden(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(crate::workspace::MAX_PANES + 1, cx);
        let (hidden, before) = workspace.read_with(cx, |w, _| {
            let hidden = (w.sessions.iter())
                .find(|s| w.panes.iter().all(|p| p.session() != Some(s)))
                .cloned()
                .expect("one session in no pane");
            (
                hidden,
                w.panes
                    .iter()
                    .map(|p| p.session().map(|s| s.entity_id()))
                    .collect::<Vec<_>>(),
            )
        });
        let token = hidden.read_with(cx, |s, _| s.browser_token.clone());
        let found = cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.resolve_browser(&token, window, cx))
        });
        assert!(found.is_err());
        workspace.read_with(cx, |w, _| {
            let after = w
                .panes
                .iter()
                .map(|p| p.session().map(|s| s.entity_id()))
                .collect::<Vec<_>>();
            assert_eq!(after, before, "no pane is taken over");
            assert!(
                w.browsers.contains_key(&hidden.entity_id()),
                "the page is made"
            );
        });
    }

    #[gpui_kit::test]
    fn agent_leaving_hides_the_strip(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let token = pane_session(&workspace, 0, cx).read_with(cx, |s, _| s.browser_token.clone());
        toggle_browser(&workspace, cx);
        let browser = browser_in(&workspace, 1, cx);
        browser.update(cx, |b, _| b.agent = AgentState::Waiting);
        workspace.update(cx, |w, cx| w.agent_left("someone else", cx));
        assert_eq!(browser.read_with(cx, |b, _| b.agent), AgentState::Waiting);
        workspace.update(cx, |w, cx| w.agent_left(&token, cx));
        assert_eq!(browser.read_with(cx, |b, _| b.agent), AgentState::Away);
    }

    #[gpui_kit::test]
    fn agent_mouse_reaches_its_own_page(cx: &mut TestAppContext) {
        use crate::browser::AgentMouse;
        let (workspace, cx) = with_sessions(1, cx);
        let token = pane_session(&workspace, 0, cx).read_with(cx, |s, _| s.browser_token.clone());
        toggle_browser(&workspace, cx);
        let browser = browser_in(&workspace, 1, cx);
        browser.update(cx, |b, _| b.agent = AgentState::Driving);
        let at = gpui_kit::point(gpui_kit::px(3.), gpui_kit::px(4.));
        workspace.update(cx, |w, cx| {
            w.agent_mouse("someone else", AgentMouse::Move(at), cx)
        });
        assert_eq!(browser.read_with(cx, |b, _| b.agent_marks()), None);
        workspace.update(cx, |w, cx| w.agent_mouse(&token, AgentMouse::Move(at), cx));
        assert_eq!(
            browser.read_with(cx, |b, _| b.agent_marks()),
            Some((at, None))
        );
    }

    /// A window too narrow for the page beside its session: the browser takes the session's
    /// pane as a second tab, ⌘⇧B switches between the two and ⌘W on the page drops the tab.
    #[gpui_kit::test]
    fn narrow_browser_shares_its_sessions_pane(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.run_until_parked();
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, cx| {
            assert!(matches!(w.panes[..], [Pane::Session(_)]));
            assert!(w.stacked_browser(0).is_some());
            assert!(w.browser_shown(cx));
        });
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, cx| {
            assert!(w.stacked_browser(0).is_none());
            assert_eq!(w.stacked.len(), 1, "the page keeps its tab");
            assert!(!w.browser_shown(cx));
        });
        toggle_browser(&workspace, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_pane(0, window, cx)));
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_)]));
            assert!(w.stacked.is_empty());
        });
    }

    #[gpui_kit::test]
    fn wide_browser_opens_beside(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        cx.simulate_resize(size(px(3200.), px(900.)));
        cx.run_until_parked();
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_), Pane::Browser(_)]));
            assert!(w.stacked.is_empty());
        });
    }

    /// The agent's page in a narrow window waits in a tab: the chat it is working in stays.
    #[gpui_kit::test]
    fn narrow_agent_page_waits_in_a_tab(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.run_until_parked();
        let session = pane_session(&workspace, 0, cx);
        let token = session.read_with(cx, |s, _| s.browser_token.clone());
        let _ = cx.update(|window, cx| {
            workspace.update(cx, |w, cx| w.resolve_browser(&token, window, cx))
        });
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_)]));
            assert_eq!(w.stacked.get(&session.entity_id()), Some(&false));
            assert!(w.stacked_browser(0).is_none());
        });
    }

    #[gpui_kit::test]
    fn browser_opens_beside_its_session(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let session = pane_session(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_), Pane::Browser(_)]));
            assert_eq!(w.focused_pane, 1);
            assert_eq!(w.browsers.len(), 1);
        });
        let browser = browser_in(&workspace, 1, cx);
        let owner = browser.read_with(cx, |b, _| b.session.upgrade());
        assert_eq!(owner, Some(session));
    }

    #[gpui_kit::test]
    fn browser_toggle_hides_and_keeps_the_page(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let shown =
            |cx: &mut VisualTestContext| workspace.read_with(cx, |w, cx| w.browser_shown(cx));
        assert!(!shown(cx));
        toggle_browser(&workspace, cx);
        let browser = browser_in(&workspace, 1, cx);
        assert!(shown(cx), "the focused pane is the browser");
        focus(&workspace, 0, cx);
        assert!(shown(cx), "the focused session's browser is in a pane");
        focus(&workspace, 1, cx);
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Session(_)]));
            assert_eq!(w.browsers.len(), 1, "the page stays open");
        });
        assert!(!shown(cx));
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        assert_eq!(
            browser_in(&workspace, 1, cx),
            browser,
            "the same page again"
        );
        // From the session's pane the shown browser hides too.
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        assert_eq!(browser_panes(&workspace, cx), 0);
    }

    #[gpui_kit::test]
    fn each_session_gets_its_own_browser(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        focus(&workspace, 1, cx);
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), 4);
            assert_eq!(w.browsers.len(), 2);
        });
        assert_ne!(browser_in(&workspace, 2, cx), browser_in(&workspace, 3, cx));
    }

    #[gpui_kit::test]
    fn browser_needs_a_session(cx: &mut TestAppContext) {
        let (workspace, cx) = open(cx, fake_settings(""));
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(matches!(w.panes[..], [Pane::Empty(_)]));
            assert!(w.browsers.is_empty());
        });
    }

    #[gpui_kit::test]
    fn end_session_drops_its_hidden_browser(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(2, cx);
        let (first, second) = (
            pane_session(&workspace, 0, cx),
            pane_session(&workspace, 1, cx),
        );
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        toggle_browser(&workspace, cx);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&first, window, cx)));
        workspace.read_with(cx, |w, _| assert!(w.browsers.is_empty()));
        assert_eq!(browser_panes(&workspace, cx), 0);

        // Shown, its pane goes too.
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        assert_eq!(browser_panes(&workspace, cx), 1);
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&second, window, cx)));
        workspace.read_with(cx, |w, _| {
            assert!(w.browsers.is_empty());
            assert!(matches!(w.panes[..], [Pane::Empty(_)]));
        });
    }

    #[gpui_kit::test]
    fn browser_at_max_panes_spares_the_focused_session(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(4, cx);
        let replaced = pane_session(&workspace, 1, cx);
        focus(&workspace, 0, cx);
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert_eq!(w.panes.len(), crate::workspace::MAX_PANES);
            assert!(matches!(w.panes[0], Pane::Session(_)));
            assert!(matches!(w.panes[1], Pane::Browser(_)));
            assert!(
                w.sessions.contains(&replaced),
                "the replaced session stays open"
            );
        });
    }

    #[gpui_kit::test]
    fn browser_at_max_panes_spares_the_editor(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(3, cx);
        let file = tmp_project("browser-editor").join("a.txt");
        std::fs::write(&file, "a").unwrap();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.open_file(file, None, window, cx)));
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| matches!(w.panes[3], Pane::Editor(_))));
        // The pane after the focused session is the editor's: the next one takes the browser.
        focus(&workspace, 2, cx);
        toggle_browser(&workspace, cx);
        workspace.read_with(cx, |w, _| {
            assert!(
                matches!(w.panes[3], Pane::Editor(_)),
                "the editor keeps its tabs"
            );
            assert!(matches!(w.panes[0], Pane::Browser(_)));
            assert!(matches!(w.panes[2], Pane::Session(_)));
        });
    }
}

/// ⌘⌥R from behind Settings or Extensions shows the Review that is open; there, it closes it.
#[gpui_kit::test]
fn review_key_shows_a_covered_review(cx: &mut TestAppContext) {
    let (workspace, cx) = two_idle_panes(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    toggle_review_pane(&workspace, cx);
    for extensions in [false, true] {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| match extensions {
                true => drop(w.show_extensions(window, cx)),
                false => w.open_settings(crate::settings_view::Section::Ai, None, window, cx),
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-alt-r");
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| {
            let covered = w.settings_view().is_some() || w.extensions_open;
            assert!(!covered, "extensions: {extensions}");
            assert!(w.review_pane().is_some(), "still open: {extensions}");
        });
    }
    cx.simulate_keystrokes("secondary-alt-r");
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |w, _| w.review_pane().is_none()));
}

fn focus_at(workspace: &Entity<Workspace>, ix: usize, cx: &mut VisualTestContext) {
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(ix, window, cx)));
}

/// The panes as one letter each: Session, Empty, Review, Editor, other.
fn pane_shape(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |w, _| {
        (w.panes.iter())
            .map(|p| match p {
                Pane::Session(_) => 'S',
                Pane::Empty(_) => 'E',
                Pane::Review(_) => 'R',
                Pane::Editor(_) => 'D',
                _ => '?',
            })
            .collect()
    })
}

#[gpui_kit::test]
fn rev_cmd_alt_r_toggles_review(cx: &mut TestAppContext) {
    let (workspace, cx) = review_sessions(1, cx);
    assert_eq!(pane_shape(&workspace, cx), "S");
    cx.simulate_keystrokes("secondary-alt-r");
    assert_eq!(pane_shape(&workspace, cx), "S");
    assert!(cx.debug_bounds("tool-panel").is_some());
    cx.simulate_keystrokes("secondary-alt-r");
    assert!(cx.debug_bounds("tool-panel").is_none());
    cx.simulate_keystrokes("secondary-alt-r");
    click("tool-place", cx);
    assert_eq!(pane_shape(&workspace, cx), "SR");
    cx.simulate_keystrokes("secondary-alt-r");
    assert_eq!(pane_shape(&workspace, cx), "S");
}

#[gpui_kit::test]
fn rev_review_takes_an_empty_pane_then_a_new_one_then_the_last_unfocused(
    cx: &mut TestAppContext,
    new_pane: &mut TestAppContext,
    last: &mut TestAppContext,
    last_focused: &mut TestAppContext,
    editor: &mut TestAppContext,
) {
    // The first empty pane, not a new one.
    let (workspace, cx) = review_sessions(1, cx);
    workspace.update(cx, |w, _| w.panes.insert(0, Pane::Empty(None)));
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "RS");
    // Room left: a new pane at the right end.
    let (workspace, cx) = review_sessions(3, new_pane);
    focus_at(&workspace, 0, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "SSSR");
    // No room: the last pane that is not focused.
    let max = crate::workspace::MAX_PANES;
    let (workspace, cx) = review_sessions(max, last);
    assert_eq!(pane_shape(&workspace, cx), "SSSS");
    focus_at(&workspace, 0, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "SSSR");
    let (workspace, cx) = review_sessions(max, last_focused);
    focus_at(&workspace, max - 1, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "SSRS");
    // Nor the editor's, whose tabs and unsaved edits would go with it.
    let (workspace, cx) = review_sessions(max, editor);
    workspace.update(cx, |w, cx| {
        w.panes[max - 1] = Pane::Editor(cx.new(|_| crate::editor::EditorPane::new()));
    });
    focus_at(&workspace, 0, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "SSRD");
}

#[gpui_kit::test]
fn rev_only_one_review_pane(cx: &mut TestAppContext) {
    let (workspace, cx) = review_sessions(1, cx);
    for _ in 0..2 {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.open_review(window, cx);
            })
        });
    }
    assert_eq!(pane_shape(&workspace, cx), "SR");
}

#[gpui_kit::test]
fn rev_close_button_closes_review(cx: &mut TestAppContext) {
    let (workspace, cx) = review_sessions(1, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "SR");
    click("review-close", cx);
    assert_eq!(pane_shape(&workspace, cx), "S");
}

#[gpui_kit::test]
fn rev_review_is_closed_after_relaunch(cx: &mut TestAppContext, relaunch: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "abc", 0)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "SR");
    workspace.read_with(cx, |w, cx| w.save_state(cx));

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
    launch(&workspace, cx);
    assert_eq!(pane_shape(&workspace, cx), "S");
}

fn reviewed(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Option<gpui_kit::EntityId> {
    let review = workspace.read_with(cx, |w, _| w.review().cloned()).unwrap();
    review.read_with(cx, |r, _| r.session().map(|s| s.entity_id()))
}

#[gpui_kit::test]
fn rev_review_follows_the_focused_session(cx: &mut TestAppContext) {
    let (workspace, cx) = review_sessions(2, cx);
    let (s0, s1) = (
        pane_session(&workspace, 0, cx),
        pane_session(&workspace, 1, cx),
    );
    focus_at(&workspace, 0, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
    focus_at(&workspace, 1, cx);
    assert_eq!(reviewed(&workspace, cx), Some(s1.entity_id()));
    focus_at(&workspace, 0, cx);
    assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
    // Focusing Review itself keeps the session it shows.
    focus_at(&workspace, 2, cx);
    assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
}

#[gpui_kit::test]
fn rev_sidebar_keeps_the_reviewed_session_marked_while_review_has_focus(cx: &mut TestAppContext) {
    let (workspace, cx) = review_sessions(2, cx);
    for (ix, title) in ["Reviewed", "Other"].into_iter().enumerate() {
        pane_session(&workspace, ix, cx).update(cx, |s, cx| s.rename(Some(title.into()), cx));
    }
    // The labels of the sidebar's marked session rows.
    let marked = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            (0..2usize)
                .map(|ix| window.find(("open", ix)))
                .filter(|row| row.selected() == Some(true))
                .filter_map(|row| row.label().map(str::to_string))
                .collect::<Vec<_>>()
        })
    };
    focus_at(&workspace, 0, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(marked(cx), ["Reviewed"]);
    focus_at(&workspace, 2, cx);
    assert_eq!(pane_shape(&workspace, cx), "SSR");
    assert_eq!(marked(cx), ["Reviewed"]);
}

#[gpui_kit::test]
fn rev_review_falls_back_when_its_session_ends(cx: &mut TestAppContext) {
    let (workspace, cx) = review_sessions(2, cx);
    let (s0, s1) = (
        pane_session(&workspace, 0, cx),
        pane_session(&workspace, 1, cx),
    );
    focus_at(&workspace, 0, cx);
    focus_at(&workspace, 1, cx);
    toggle_review_pane(&workspace, cx);
    assert_eq!(reviewed(&workspace, cx), Some(s1.entity_id()));
    let end = |s: &Entity<ChatSession>, cx: &mut VisualTestContext| {
        let s = s.clone();
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&s, window, cx)));
        cx.run_until_parked();
    };
    end(&s1, cx);
    assert_eq!(reviewed(&workspace, cx), Some(s0.entity_id()));
    end(&s0, cx);
    assert_eq!(reviewed(&workspace, cx), None);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label(crate::review::NO_SESSION);
    });
}

/// Review open on one session whose folder is `dir`, idle.
fn review_in<'a>(
    dir: &Path,
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<crate::review::ReviewPane>,
    Entity<ChatSession>,
    &'a mut VisualTestContext,
) {
    let (workspace, cx) = review_sessions(1, cx);
    let session = pane_session(&workspace, 0, cx);
    session.update(cx, |s, _| s.cwd = dir.to_path_buf());
    toggle_review_pane(&workspace, cx);
    let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
    wait_until(cx, "the first run", |cx| {
        !pane.read_with(cx, |p, _| p.busy()) && pane.read_with(cx, |p, _| p.runs()) > 0
    });
    (workspace, pane, session, cx)
}

/// Lets the fake clock run `ms` and the background Git runs finish.
fn settle(ms: u64, pane: &Entity<crate::review::ReviewPane>, cx: &mut VisualTestContext) {
    for _ in 0..ms / 20 {
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
    wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
}

#[gpui_kit::test]
fn rev_turn_end_refreshes_review(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let (_workspace, pane, session, cx) = review_in(&repo, cx);
    let before = pane.read_with(cx, |p, _| p.runs());
    session.update(cx, |_, cx| {
        cx.emit(ChatEvent::TurnEnded(wai_agent::StopReason::EndTurn))
    });
    settle(400, &pane, cx);
    assert_eq!(pane.read_with(cx, |p, _| p.runs()), before + 1);
}

#[gpui_kit::test]
fn rev_file_change_shows_within_two_seconds(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let (workspace, pane, _session, cx) = review_in(&repo, cx);
    std::fs::write(repo.join("late.txt"), "x").unwrap();
    disk_event(&workspace, vec![repo.join("late.txt")], cx);
    let mut elapsed = 0;
    loop {
        let seen = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label("late.txt").is_some()
        });
        if seen {
            break;
        }
        assert!(elapsed < 2000, "late.txt is not shown after 2 s");
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        elapsed += 20;
    }
    let _ = pane;
}

#[gpui_kit::test]
fn rev_git_internal_changes_do_not_refresh(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let (workspace, pane, _session, cx) = review_in(&repo, cx);
    let runs = |cx: &mut VisualTestContext| pane.read_with(cx, |p, _| p.runs());
    let before = runs(cx);
    let internal = ["index", "index.lock", "objects/ab/cdef", "FETCH_HEAD"];
    disk_event(
        &workspace,
        internal.iter().map(|f| repo.join(".git").join(f)).collect(),
        cx,
    );
    settle(1000, &pane, cx);
    assert_eq!(runs(cx), before, "Git's own files");
    disk_event(&workspace, vec![repo.join(".git/refs/heads/main")], cx);
    settle(1000, &pane, cx);
    assert_eq!(runs(cx), before + 1, "a branch moved");
}

#[gpui_kit::test]
fn rev_closed_review_runs_no_git(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let (workspace, pane, session, cx) = review_in(&repo, cx);
    let weak = pane.downgrade();
    drop(pane);
    toggle_review_pane(&workspace, cx);
    assert!(weak.upgrade().is_none(), "the pane is released");
    // Nothing is left to receive a file change or a turn end.
    disk_event(&workspace, vec![repo.join("x.txt")], cx);
    session.update(cx, |_, cx| {
        cx.emit(ChatEvent::TurnEnded(wai_agent::StopReason::EndTurn))
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
}

#[gpui_kit::test]
fn rev_open_file_to_see_all_opens_the_editor(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
    let text: String = (1..=2500).map(|n| format!("line {n}\n")).collect();
    std::fs::write(repo.join("big.txt"), text).unwrap();
    let (workspace, pane, _session, cx) = review_in(&repo, cx);
    wait_until(cx, "the rows", |cx| {
        pane.read_with(cx, |p, _| p.rows()) > 2000
    });
    let last = pane.read_with(cx, |p, _| p.scroll_to_last());
    wait_until(cx, "the link", |cx| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label("Open file to see all").is_some()
        })
    });
    click(("review-open-all", last), cx);
    let path = repo.join("big.txt");
    wait_until(cx, "the editor", |cx| {
        workspace.read_with(cx, |w, cx| w.has_tab(&path, cx))
    });
}

fn note(text: &str) -> wai_settings::ReviewComment {
    wai_settings::ReviewComment {
        path: "a.txt".into(),
        start: 1,
        end: 1,
        text: text.into(),
    }
}

fn comment_count(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> usize {
    session.read_with(cx, |s, _| s.review_comments.len())
}

/// Review open on a session holding `texts` as comments.
fn commented<'a>(
    texts: &[&str],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<ChatSession>,
    &'a mut VisualTestContext,
) {
    let (workspace, cx) = review_sessions(1, cx);
    let session = pane_session(&workspace, 0, cx);
    toggle_review_pane(&workspace, cx);
    let comments = texts.iter().map(|t| note(t)).collect();
    session.update(cx, |s, cx| s.set_comments(comments, cx));
    (workspace, session, cx)
}

#[gpui_kit::test]
fn rev_discard_asks_with_the_count(cx: &mut TestAppContext) {
    let (_workspace, session, cx) = commented(&["one", "two"], cx);
    click("review-discard", cx);
    assert!(asked(cx));
    cx.update(|window, _| {
        window.find_by_label(&crate::review::diff::discard_question(2));
        assert_eq!(
            window.find("confirm-body").label(),
            Some("They are deleted and not sent.")
        );
        assert_eq!(window.find("confirm").label(), Some("Discard"));
        assert_eq!(window.find("cancel").label(), Some("Cancel"));
    });
    click("cancel", cx);
    assert_eq!(comment_count(&session, cx), 2, "Cancel keeps them");
    assert!(!asked(cx));

    session.update(cx, |s, cx| s.set_comments(vec![note("only")], cx));
    click("review-discard", cx);
    cx.update(|window, _| {
        window.find_by_label(&crate::review::diff::discard_question(1));
    });
    click("cancel", cx);
}

#[gpui_kit::test]
fn rev_confirmed_discard_deletes_the_comments(cx: &mut TestAppContext) {
    let (_workspace, session, cx) = commented(&["one", "two"], cx);
    click("review-discard", cx);
    click("confirm", cx);
    assert_eq!(comment_count(&session, cx), 0);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("review-footer").is_none(),
            "the footer left"
        );
    });
}

#[gpui_kit::test]
fn rev_comments_survive_close_tab_switch_and_relaunch(
    cx: &mut TestAppContext,
    relaunch: &mut TestAppContext,
) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "abc", 0), saved("fake", "def", 1)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    let (first, second) = (
        pane_session(&workspace, 0, cx),
        pane_session(&workspace, 1, cx),
    );
    first.update(cx, |s, cx| {
        s.set_comments(vec![note("one"), note("two")], cx)
    });
    assert_eq!(
        AppState::load(&path).open_sessions[0].review_comments,
        vec![note("one"), note("two")],
        "saved as they change"
    );

    // Closing Review and switching to another session keep them.
    toggle_review_pane(&workspace, cx);
    toggle_review_pane(&workspace, cx);
    focus_at(&workspace, 1, cx);
    focus_at(&workspace, 0, cx);
    assert_eq!(comment_count(&first, cx), 2);
    assert_eq!(comment_count(&second, cx), 0);
    workspace.read_with(cx, |w, cx| w.save_state(cx));

    relaunch.executor().allow_parking();
    let (workspace, cx) = open_at(relaunch, fake_settings(""), Some(path));
    launch(&workspace, cx);
    let (first, second) = (
        pane_session(&workspace, 0, cx),
        pane_session(&workspace, 1, cx),
    );
    assert_eq!(
        first.read_with(cx, |s, _| s.review_comments.clone()),
        vec![note("one"), note("two")]
    );
    assert_eq!(comment_count(&second, cx), 0);
}

#[gpui_kit::test]
fn rev_ending_the_session_drops_its_comments(cx: &mut TestAppContext) {
    cx.executor().allow_parking(); // the fake agent is a real process
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let state = AppState {
        open_sessions: vec![saved("fake", "abc", 0)],
        ..AppState::default()
    };
    state.save(&path).unwrap();
    let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
    launch(&workspace, cx);
    let session = pane_session(&workspace, 0, cx);
    session.update(cx, |s, cx| s.set_comments(vec![note("one")], cx));
    assert_eq!(AppState::load(&path).open_sessions.len(), 1);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.end_session(&session, window, cx)));
    cx.run_until_parked();
    workspace.read_with(cx, |w, cx| w.save_state(cx));
    let left = AppState::load(&path);
    assert!(
        left.open_sessions
            .iter()
            .all(|s| s.review_comments.is_empty()),
        "its comments left with it"
    );
    assert!(left.open_sessions.is_empty());
}
