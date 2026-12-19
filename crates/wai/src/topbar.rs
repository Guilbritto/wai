//! The top bar: the focused session's title, a capsule with the project, branch and status, and
//! the global actions. On macOS it is the title bar of the main panel; the rail holds the traffic
//! lights.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_ext::Bar;

use crate::app::{
    OpenPalette, ToggleAgents, ToggleBrowser, ToggleReview, ToggleSidebar, ToggleTerminal,
};
use crate::appearance::fonts;
use crate::aurora;
use crate::bars::{TOP_ITEMS, drawn, ext_item, hide_entries, hide_menu};
use crate::campo;
use crate::chat::{ChatSession, TurnState};
use crate::lifecycle::{self, Lifecycle};
use crate::sidebar::{SidebarTab, detail, draft_title, session_title, words};
use crate::workspace::{Pane, Workspace, folder_name};

/// The title of the focused pane: its session's (a browser's session's), a draft's, else the
/// project's.
fn pane_title(pane: Option<&Pane>, project: &std::path::Path, cx: &App) -> String {
    let owner = |pane: &Pane| match pane {
        Pane::Browser(browser) => browser.read(cx).session.upgrade(),
        _ => None,
    };
    match pane {
        Some(Pane::Session(session)) => session_title(session.read(cx)).to_string(),
        Some(p) if let Some(session) = owner(p) => session_title(session.read(cx)).to_string(),
        Some(Pane::Draft(draft)) => draft_title(draft, cx),
        Some(Pane::Review(review)) if let Some(session) = review.read(cx).session() => {
            session_title(session.read(cx)).to_string()
        }
        Some(Pane::Editor(editor))
            if let Some(tab) = editor.read(cx).tabs.get(editor.read(cx).active) =>
        {
            tab.read(cx).name()
        }
        _ => folder_name(project),
    }
}

/// The activity viewer's words for a session: its row's while Active, "Snoozed until ..." while
/// Snoozed, "Marked as done" once Done. A session in the terminal says nothing.
/// An idle Active session that Review lists `reviewing` files of reads as that instead.
fn status_words(s: &ChatSession, reviewing: Option<usize>) -> Option<String> {
    if s.in_terminal() {
        return None;
    }
    Some(match s.model.lifecycle {
        Lifecycle::Snoozed { until, .. } => lifecycle::topbar(until, crate::sidebar::now()),
        Lifecycle::Active
            if let Some(n) = reviewing.filter(|n| *n > 0)
                && s.model.state == TurnState::Idle
                && s.model.waiting.is_empty() =>
        {
            crate::review::diff::status(n)
        }
        _ => words(&detail(&s.model, s.changed_files().len())),
    })
}

/// The toolbar's height: the main panel's 4 px inset above it and the cards' 4 px below make it
/// the mockup's 56 px `--toolbar-h`.
pub(crate) const TOOLBAR_H: f32 = 48.;

/// A glass capsule for toolbar buttons (the mockup's `.capsule`): 38 px, fully rounded.
fn capsule(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(38.))
        .px(px(2.))
        .rounded_full()
        .bg(campo::glass(cx))
        .border_1()
        .border_color(aurora::borda(cx))
        .shadow_sm()
}

/// An icon button of a capsule (`.tb-btn`): 34 px, round, 16 px glyph; `pressed` is the accent.
fn tb_button(
    id: &'static str,
    icon: Lucide,
    label: impl Into<SharedString>,
    pressed: bool,
    cx: &App,
) -> impl StatefulInteractiveElement + IntoElement {
    let label: SharedString = label.into();
    let (ring, hover) = (cx.theme().ring, cx.theme().list_hover);
    let color = match pressed {
        true => aurora::ceu(cx),
        false => aurora::tinta_2(cx),
    };
    div()
        .id(id)
        .flex_none()
        .size(px(34.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .text_color(color)
        .hover(move |el| el.bg(hover))
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .focus_visible(move |el| el.border_color(ring))
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        .aria_selected(pressed)
        .child(Icon::new(icon).with_size(px(16.)))
        .test_support()
}

impl Workspace {
    pub(crate) fn render_top_bar(&self, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
        let needs_you = (self.visible_sessions())
            .filter(|session| *session.read(cx).status() == TurnState::NeedsYou)
            .count();
        let pane = self.panes.get(self.focused_pane);
        let title = match self.extensions_open {
            true => "Extensions".to_string(),
            // The Search view's screen is titled by it, over an editor or an empty pane.
            false
                if self.sidebar_tab == SidebarTab::Search
                    && matches!(pane, Some(Pane::Editor(_) | Pane::Empty(_)) | None) =>
            {
                "Search".to_string()
            }
            false => pane_title(pane, &self.project, cx),
        };
        // A focused Review describes the session it shows.
        let shown = (pane.and_then(Pane::session))
            .or_else(|| match pane {
                Some(Pane::Review(review)) => review.read(cx).session(),
                _ => None,
            })
            .cloned();
        let session = shown.as_ref().map(|s| s.read(cx));
        let reviewing = (self.review())
            .map(|r| r.read(cx))
            .filter(|r| r.session() == shown.as_ref())
            .and_then(|r| r.count());
        let branch = session
            .and_then(|s| s.head.as_ref())
            .and_then(|head| head.branch.clone())
            .or_else(|| self.project_branch.clone());
        // The words, and the elapsed time muted after them (the mockup's `.msg` and `.figure`).
        let state = session.and_then(|s| {
            let said = status_words(s, reviewing)?;
            let timer = s.turn_started().or(s.since).filter(|_| s.busy());
            Some((
                said,
                timer.map(|at| crate::sidebar::clock_age(at.elapsed())),
            ))
        });
        // What the pane header used to float over the transcript: the context and the cost.
        let usage = session.and_then(|s| s.model.usage.as_ref()).map(|u| {
            (
                crate::chat::usage_label(u),
                u.cost_usd.map(crate::chat::cost_label),
            )
        });
        let working = matches!(session.map(|s| s.status()), Some(TurnState::Working));
        let status = self
            .shown("wai.status")
            .then_some(state)
            .flatten()
            .map(|(said, figure)| {
                // Its own width: the project name gives way, the timer never slides under the usage.
                h_flex()
                    .flex_grow(1.)
                    .flex_shrink_1()
                    .min_w_0()
                    .h(px(34.))
                    .px(px(8.))
                    .gap(px(4.))
                    .when(working, |el| el.child(self.spinning.clone()))
                    .child(
                        div()
                            .id("topbar-status-text")
                            .aria_label(said.clone())
                            .test_support()
                            .min_w_0()
                            .truncate()
                            .child(said),
                    )
                    .children(figure.map(|f| {
                        div()
                            .id("topbar-timer")
                            .aria_label(f.clone())
                            .test_support()
                            .flex_none()
                            .text_color(aurora::nevoa(cx))
                            .debug_selector(|| "topbar-timer".into())
                            .child(f)
                    }))
            });
        let items = self.bar_items(Bar::Top, cx);
        let drawn = (items.iter())
            .filter(|i| drawn(i, &self.hidden_items))
            .take(TOP_ITEMS);
        let ext_items: Vec<_> = drawn
            .enumerate()
            .map(|(ix, item)| ext_item(item, true, ("topbar-item", ix), cx))
            .collect();

        // The activity viewer (the mockup's `.activity`): project and branch, a rule, the status.
        let project = h_flex()
            .debug_selector(|| "topbar-project".into())
            .flex_none()
            .h(px(34.))
            .px(px(8.))
            .gap(px(4.))
            .text_color(aurora::tinta(cx))
            .child(
                Icon::new(IconName::Folder)
                    .with_size(px(14.))
                    .text_color(aurora::nevoa(cx)),
            )
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(folder_name(&self.project)),
            )
            .children(branch.map(|b| {
                h_flex()
                    .flex_none()
                    .gap(px(4.))
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .with_size(px(11.))
                            .text_color(aurora::nevoa(cx)),
                    )
                    .child(div().flex_none().child(b))
            }));
        let rule = status.is_some().then(|| {
            div()
                .flex_none()
                .w(px(1.))
                .h(px(18.))
                .bg(aurora::borda_forte(cx))
        });
        let status_capsule = capsule(cx)
            .w_full()
            .px(px(4.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .debug_selector(|| "topbar-status".into())
            .min_w_0()
            .overflow_hidden()
            .child(project)
            .children(rule)
            .children(status)
            .children(usage.map(|(context, cost)| {
                h_flex()
                    .debug_selector(|| "topbar-usage".into())
                    .flex_none()
                    .gap(px(6.))
                    .pr(px(8.))
                    .text_color(aurora::nevoa(cx))
                    .child(div().id("session-usage").child(context).test_support())
                    .children(cost.map(|cost| {
                        div()
                            .id("session-cost")
                            .aria_label(cost.clone())
                            .child(cost)
                            .test_support()
                    }))
            }));
        // Clipped: in a very narrow window the title gives way, not the actions.
        let left = h_flex()
            .flex_1()
            .w_0()
            .min_w_0()
            .overflow_hidden()
            .gap_2()
            .when(self.sidebar_hidden, |el| el.child(self.sidebar_button(cx)))
            .child(
                div()
                    .id("topbar-title")
                    .aria_label(title.clone())
                    .test_support()
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx))
                    .child(title),
            );

        let palette = tb_button(
            "topbar-palette",
            Lucide::Search,
            "Search and run commands…",
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.open_palette(&OpenPalette, window, cx)));
        let terminal = tb_button(
            "topbar-terminal",
            Lucide::Terminal,
            "Toggle terminal",
            self.terminal_visible,
            cx,
        )
        .on_click(
            cx.listener(|this, _, window, cx| this.toggle_terminal(&ToggleTerminal, window, cx)),
        );
        let review = tb_button(
            "topbar-review",
            Lucide::GitCompare,
            "Show/Hide Review (⌘⌥R)",
            self.review().is_some(),
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.toggle_review(&ToggleReview, window, cx)));
        let browser = crate::browser::BUILT.then(|| {
            tb_button(
                "topbar-browser",
                Lucide::Globe,
                "Show/Hide Browser (⌘⇧B)",
                self.browser_shown(),
                cx,
            )
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_browser(&ToggleBrowser, window, cx)),
            )
        });
        // Only while Agents is on the right: shows or hides its panel; the tooltip says how many
        // need the user.
        let agents = self.agents_right.then(|| {
            let label = match needs_you {
                0 => "Toggle agents".to_string(),
                1 => "Toggle agents · 1 needs you".to_string(),
                n => format!("Toggle agents · {n} need you"),
            };
            tb_button(
                "topbar-agents",
                Lucide::PanelRight,
                label,
                !self.agents_collapsed,
                cx,
            )
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_agents(&ToggleAgents, window, cx)),
            )
        });
        // The extensions' items first, in a capsule of their own; then one capsule for the
        // terminal, the palette and the inspector.
        let own_items = [
            self.shown("wai.terminal")
                .then(|| terminal.into_any_element()),
            browser
                .filter(|_| self.shown("wai.browser-toggle"))
                .map(|browser| browser.into_any_element()),
            self.shown("wai.palette")
                .then(|| palette.into_any_element()),
            self.shown("wai.review-toggle")
                .then(|| review.into_any_element()),
            agents
                .filter(|_| self.shown("wai.agents-toggle"))
                .map(|agents| agents.into_any_element()),
        ];
        let own_items: Vec<_> = own_items.into_iter().flatten().collect();
        let right = h_flex()
            .debug_selector(|| "topbar-actions".into())
            // The title bar moves the window on a press anywhere in it, then a 1 px move, and
            // zooms on a double click; neither may start on a button.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex_1()
            .w_0()
            .min_w(px(160.))
            .justify_end()
            .gap(px(8.))
            .children((!ext_items.is_empty()).then(|| {
                capsule(cx)
                    .debug_selector(|| "topbar-items".into())
                    .children(ext_items)
            }))
            .children((!own_items.is_empty()).then(|| {
                capsule(cx)
                    .debug_selector(|| "topbar-capsule".into())
                    .children(own_items)
            }));
        let mut own = vec![
            ("wai.status", "Agent status"),
            ("wai.palette", "Command palette"),
            ("wai.terminal", "Terminal"),
            ("wai.review-toggle", "Review"),
        ];
        // Listed only while its button can show.
        if crate::browser::BUILT {
            own.push(("wai.browser-toggle", "Browser"));
        }
        if self.agents_right {
            own.push(("wai.agents-toggle", "Agents panel"));
        }
        let entries = hide_entries(&own, &items);
        let (hidden, workspace) = (self.hidden_items.clone(), cx.entity().downgrade());

        let bar = h_flex()
            .id("topbar")
            .debug_selector(|| "topbar".into())
            // Width 0, then grown: the title bar's row sizes to its content otherwise, and a long
            // project name would push the actions out of the window.
            .w_0()
            .flex_1()
            .h_full()
            .gap_3()
            .pl(px(10.))
            .pr_1()
            .items_center()
            .child(left)
            .child(
                div()
                    .w(px(460.))
                    .flex_shrink_1()
                    .min_w_0()
                    .child(status_capsule),
            )
            .child(right)
            .test_support()
            .context_menu(move |menu, _, _| hide_menu(menu, &entries, &hidden, workspace.clone()));
        if cfg!(target_os = "macos") {
            // The rail owns the traffic lights; this row starts at the main panel's edge.
            TitleBar::new()
                .bg(transparent_black())
                .pl_0()
                .h(px(TOOLBAR_H))
                .child(bar)
                .into_any_element()
        } else {
            h_flex()
                .h(px(TOOLBAR_H))
                .pl_3()
                .child(bar)
                .into_any_element()
        }
    }

    /// Brings the sidebar back; shown only while it is hidden.
    fn sidebar_button(&self, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
        Button::new("topbar-sidebar")
            .ghost()
            .small()
            .icon(IconName::PanelLeft)
            .tooltip("Toggle sidebar")
            .accessibility_label("Toggle sidebar")
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};

    use crate::chat::TurnState;
    use crate::lifecycle::{self, Lifecycle};
    use crate::sidebar::tests::{label, pin_clock, with_sessions};
    use crate::workspace::Pane;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{click, menu_item, toggle_review_pane, wait_until};

    /// One idle session, shown in the focused pane.
    fn shown_session(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = with_sessions(1, cx);
        wait_until(cx, "the resume to end", |cx| {
            workspace.read_with(cx, |w, cx| {
                w.sessions[0].read(cx).model.state == TurnState::Idle
            })
        });
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.show(session, false, window, cx)));
        cx.run_until_parked();
        (workspace, cx)
    }

    fn set(
        workspace: &Entity<Workspace>,
        lifecycle: Lifecycle,
        state: TurnState,
        cx: &mut VisualTestContext,
    ) {
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, cx| {
            s.model.state = state;
            s.set_lifecycle(lifecycle, cx);
        });
        cx.run_until_parked();
    }

    fn status(cx: &mut VisualTestContext) -> String {
        label("topbar-status-text", cx).expect("the topbar draws a status")
    }

    #[gpui_kit::test]
    fn inbox_topbar_reads_snoozed_until(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        let now = pin_clock(10, 0);
        let moment = |days: i64, h: u32| {
            let day = (now + chrono::Duration::days(days)).date_naive();
            let t = day.and_hms_opt(h, 30, 0).unwrap();
            t.and_local_timezone(chrono::Local).unwrap().timestamp()
        };
        for (until, said) in [
            (moment(0, 15), "Snoozed until 15:30"),
            (moment(1, 9), "Snoozed until tomorrow"),
            (moment(3, 9), "Snoozed until Saturday"),
        ] {
            set(
                &workspace,
                Lifecycle::Snoozed { until, at: 0 },
                TurnState::Idle,
                cx,
            );
            assert_eq!(status(cx), said);
        }
    }

    /// Every word of the ladder, read in the topbar as the row reads it.
    #[gpui_kit::test]
    fn inbox_topbar_reads_the_row_words(cx: &mut TestAppContext) {
        use crate::sidebar::tests::{asking, request, row_words};

        let (workspace, cx) = shown_session(cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        let flags = |done: bool, plan: bool, cx: &mut VisualTestContext| {
            session.update(cx, |s, _| {
                s.model.waiting.clear();
                s.model.done = done;
                s.model.plan_written = plan;
            });
        };
        let same = |said: &str, cx: &mut VisualTestContext| {
            assert_eq!(status(cx), said);
            assert_eq!(row_words(0, cx), said);
        };
        flags(false, false, cx);
        set(&workspace, Lifecycle::Active, TurnState::Idle, cx);
        same("Idle", cx);
        session.update(cx, |s, _| {
            s.model.on_permission(request("Run ls", false, None))
        });
        set(&workspace, Lifecycle::Active, TurnState::NeedsYou, cx);
        same("Wants approval: Run ls", cx);
        flags(false, false, cx);
        session.update(cx, |s, _| s.model.on_question(asking("Which one?")));
        set(&workspace, Lifecycle::Active, TurnState::NeedsYou, cx);
        same("Asks: Which one?", cx);
        flags(false, false, cx);
        set(
            &workspace,
            Lifecycle::Active,
            TurnState::Error("exit 1".into()),
            cx,
        );
        same("Agent exited, restart to continue", cx);
        set(&workspace, Lifecycle::Active, TurnState::Working, cx);
        same("Thinking…", cx);
        flags(true, true, cx);
        set(&workspace, Lifecycle::Active, TurnState::Idle, cx);
        same("Plan written", cx);
        flags(true, false, cx);
        set(&workspace, Lifecycle::Active, TurnState::Idle, cx);
        same("Finished", cx);
        set(&workspace, Lifecycle::Done, TurnState::Idle, cx);
        same("Marked as done", cx);
        let until = lifecycle::unix_now() + 3600;
        set(
            &workspace,
            Lifecycle::Snoozed { until, at: 0 },
            TurnState::Idle,
            cx,
        );
        assert!(status(cx).starts_with("Snoozed until "), "{}", status(cx));
        assert!(row_words(0, cx).starts_with("Until "));
    }

    /// The wait ends the status as the row's clock does: `1:12`, not `1m 12s`.
    #[gpui_kit::test]
    fn inbox_topbar_ends_the_status_with_the_wait_time(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, _| {
            s.since = Some(std::time::Instant::now() - std::time::Duration::from_secs(72));
        });
        set(&workspace, Lifecycle::Active, TurnState::NeedsYou, cx);
        assert_eq!(label("topbar-timer", cx).as_deref(), Some("1:12"));
    }

    #[gpui_kit::test]
    fn inbox_topbar_reads_marked_as_done(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        set(&workspace, Lifecycle::Done, TurnState::Idle, cx);
        assert_eq!(status(cx), "Marked as done");
    }

    use gpui_kit::test::TestWindowExt as _;

    fn review_button(cx: &mut VisualTestContext) -> gpui_kit::test::ElementSnapshot {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("topbar-review")
        })
    }

    #[gpui_kit::test]
    fn rev_review_button_sits_between_search_and_inspector(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        workspace.update(cx, |w, _| w.agents_right = true);
        cx.run_until_parked();
        let x = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(id).bounds().center().x
            })
        };
        let (search, review, inspector) = (
            x("topbar-palette", cx),
            x("topbar-review", cx),
            x("topbar-agents", cx),
        );
        assert!(search < review && review < inspector);
        assert_eq!(
            label("topbar-review", cx).as_deref(),
            Some("Show/Hide Review (⌘⌥R)")
        );
    }

    #[gpui_kit::test]
    fn rev_review_button_is_pressed_while_open(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        assert_eq!(review_button(cx).selected(), Some(false));
        click("topbar-review", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_some()));
        assert_eq!(review_button(cx).selected(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_close_button_and_pressed_button_close_review(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        click("topbar-review", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_some()));
        click("review-close", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
        assert_eq!(review_button(cx).selected(), Some(false));
        click("topbar-review", cx);
        assert_eq!(review_button(cx).selected(), Some(true));
        click("topbar-review", cx);
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
        assert_eq!(review_button(cx).selected(), Some(false));
    }

    #[gpui_kit::test]
    fn rev_hidden_review_button_keeps_the_shortcut(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        menu_item("topbar", "Review", cx);
        assert!(label("topbar-review", cx).is_none());
        cx.simulate_keystrokes("secondary-alt-r");
        assert!(workspace.read_with(cx, |w, _| w.review().is_some()));
        cx.simulate_keystrokes("secondary-alt-r");
        assert!(workspace.read_with(cx, |w, _| w.review().is_none()));
    }

    /// Review open on the shown session, whose folder is a repository of `n` untracked files.
    fn reviewing_files(
        n: usize,
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<crate::review::ReviewPane> {
        let tmp = tempfile::tempdir().unwrap();
        let repo = crate::git::tests::repo_with(&tmp.path().join("repo"), &[]);
        for i in 0..n {
            std::fs::write(repo.join(format!("f{i}.txt")), "x\n").unwrap();
        }
        std::mem::forget(tmp);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        session.update(cx, |s, _| s.cwd = repo);
        toggle_review_pane(workspace, cx);
        let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
        wait_until(cx, "the files", |cx| {
            pane.read_with(cx, |p, _| !p.busy() && p.count() == Some(n))
        });
        pane
    }

    #[gpui_kit::test]
    fn rev_status_reads_reviewing_n_changed_files(
        cx: &mut TestAppContext,
        one: &mut TestAppContext,
    ) {
        let (workspace, cx) = shown_session(cx);
        reviewing_files(3, &workspace, cx);
        assert_eq!(status(cx), "Reviewing 3 changed files");
        let (workspace, cx) = shown_session(one);
        reviewing_files(1, &workspace, cx);
        assert_eq!(status(cx), "Reviewing 1 changed file");
    }

    #[gpui_kit::test]
    fn rev_status_keeps_the_sessions_words_while_busy(cx: &mut TestAppContext) {
        use crate::sidebar::tests::{request, row_words};

        let (workspace, cx) = shown_session(cx);
        reviewing_files(2, &workspace, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        assert_eq!(status(cx), "Reviewing 2 changed files");
        set(&workspace, Lifecycle::Active, TurnState::Working, cx);
        assert_eq!(status(cx), row_words(0, cx));
        assert!(!status(cx).starts_with("Reviewing"));
        session.update(cx, |s, _| {
            s.model.on_permission(request("Run ls", false, None))
        });
        set(&workspace, Lifecycle::Active, TurnState::NeedsYou, cx);
        assert_eq!(status(cx), "Wants approval: Run ls");
        session.update(cx, |s, _| s.model.waiting.clear());
        set(
            &workspace,
            Lifecycle::Active,
            TurnState::Error("exit 1".into()),
            cx,
        );
        assert_eq!(status(cx), "Agent exited, restart to continue");
        set(&workspace, Lifecycle::Active, TurnState::Idle, cx);
        assert_eq!(status(cx), "Reviewing 2 changed files");
    }

    #[gpui_kit::test]
    fn rev_review_focused_toolbar_describes_the_reviewed_session(cx: &mut TestAppContext) {
        let (workspace, cx) = shown_session(cx);
        reviewing_files(2, &workspace, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        let title = session.read_with(cx, |s, _| crate::sidebar::session_title(s).to_string());
        let review = workspace.read_with(cx, |w, _| {
            w.panes
                .iter()
                .position(|p| matches!(p, Pane::Review(_)))
                .unwrap()
        });
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.focus_pane(review, window, cx)));
        cx.run_until_parked();
        assert_eq!(label("topbar-title", cx).as_deref(), Some(title.as_str()));
        assert_eq!(status(cx), "Reviewing 2 changed files");
    }
}
