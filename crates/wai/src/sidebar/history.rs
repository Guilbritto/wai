//! History (the agent's past sessions by day) and the words for dates and ages.

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::SessionSummary;

use super::canonical;
use super::glyphs::ring_glyph;
use super::list::{list_hint, section_header, shows};
use super::rows::{
    MenuBuild, hover_chip, keyed_menu, menu_key, meta, over_rows, ringed, side_button, two_line_row,
};
use crate::agents::AgentStatus;
use crate::appearance::fonts;
use crate::aurora;
use crate::campo::menu::Menu as _;
use crate::chat::model::clock;
use crate::workspace::{Dragged, DraggedSession, Home, MAX_PANES, Workspace};

/// A history row's date, from the agent's RFC 3339 `updated_at`: its age as `short_age` gives
/// it, but a day old reads `yesterday`.
pub(super) fn relative_date(updated_at: &str, now: DateTime<Utc>) -> Option<String> {
    let at = DateTime::parse_from_rfc3339(updated_at).ok()?;
    let age = (now - at.to_utc()).to_std().unwrap_or_default();
    Some(match age.as_secs() / 86_400 {
        1 => "yesterday".into(),
        _ => short_age(age),
    })
}

/// Whole units, rounded down: `45s`, `3m`, `2h`, `5d`.
pub(crate) fn short_age(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        3600..86_400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86_400),
    }
}

/// One cell of the History list.
pub(super) enum HistoryEntry {
    Day {
        key: &'static str,
        label: &'static str,
        count: usize,
    },
    /// Its place among the rows, and in `Workspace::history`.
    Row(usize, usize),
}

/// A running turn's time in a narrow column: `0:42`, `12:08`; an hour or more as `short_age`.
pub(crate) fn clock_age(d: Duration) -> String {
    match d.as_secs() {
        s @ 0..3600 => clock(s),
        _ => short_age(d),
    }
}

impl Workspace {
    /// What History lists: the sessions of the project on screen, or all of them, as when no
    /// project is.
    #[cfg(any(test, feature = "screenshot"))]
    pub(crate) fn history_rows(&self) -> Vec<&SessionSummary> {
        let all = self.all_history();
        self.history
            .iter()
            .filter(|(cwd, _)| all || self.tabs.here(cwd))
            .map(|(_, summary)| summary)
            .collect()
    }

    /// Lists the default agent's sessions again: on `Ready`, after each turn and each new
    /// session, never on a timer. A newer refresh drops the one in flight.
    pub(crate) fn refresh_history(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.default_agent() else {
            return;
        };
        let ready = matches!(
            self.registry.read(cx).status(&agent),
            Some(AgentStatus::Ready(caps)) if caps.list_sessions
        );
        if !ready {
            return;
        }
        let Some(handle) = self.registry.update(cx, |r, cx| r.handle(&agent, cx)) else {
            return;
        };
        let claude = (agent == "claude").then(|| {
            let open: std::collections::HashSet<String> = (self.sessions.iter())
                .map(|s| s.read(cx))
                .filter(|s| s.agent == "claude")
                .map(|s| s.id.clone())
                .collect();
            (self.claude_home.clone(), self.quiet(), open)
        });
        self.history_task = Some(cx.spawn(async move |this, cx| {
            let sessions = match handle.list_sessions().await {
                Ok(sessions) => sessions,
                Err(e) => return eprintln!("wai: could not list {agent} sessions: {e}"),
            };
            // ponytail: stats ids × project dirs and runs ps once per refresh; read each projects dir once if it shows.
            let (rows, elsewhere, homes) = cx
                .background_spawn(async move {
                    let ids: Vec<String> = match &claude {
                        Some((_, _, open)) => (sessions.iter())
                            .filter(|s| !open.contains(&s.id))
                            .map(|s| s.id.clone())
                            .collect(),
                        None => Vec::new(),
                    };
                    let found = match &claude {
                        Some((home, quiet, _)) => {
                            crate::elsewhere::open_elsewhere(home, &ids, quiet)
                        }
                        None => Default::default(),
                    };
                    let rows = sessions.into_iter().map(|s| (canonical(&s.cwd), s));
                    let rows = rows.collect::<Vec<_>>();
                    let cwds: HashSet<_> = rows.iter().map(|(cwd, _)| cwd).collect();
                    let homes = cwds.into_iter().map(|cwd| (cwd.clone(), Home::of(cwd)));
                    let homes = homes.collect();
                    (rows, found, homes)
                })
                .await;
            this.update(cx, |this, cx| {
                let hidden = &this.hidden_sessions;
                this.history = rows
                    .into_iter()
                    .filter(|(_, row)| !hidden.contains(&row.id))
                    .collect();
                this.elsewhere = elsewhere;
                this.tabs.learn(homes);
                this.sync_drafts(cx);
                // R14: the saved state keeps no titles, so an untitled open session takes its
                // history title; a title the agent sends later still replaces it.
                for session in &this.sessions {
                    session.update(cx, |s, cx| {
                        if s.agent != agent || s.model.title.is_some() {
                            return;
                        }
                        let row = this.history.iter().find(|(_, row)| row.id == s.id);
                        if let Some((_, row)) = row {
                            s.model.title = row.title.clone();
                            cx.notify();
                        }
                    });
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// `history_entries`, made once until the workspace notifies or the filter changes: a frame
    /// that only follows the pointer reads no date again.
    fn history_cells(&self, cx: &App) -> Rc<Vec<HistoryEntry>> {
        let of = (self.filter(cx), self.all_history());
        if let Some((made_for, cells)) = &*self.lines.days.borrow()
            && *made_for == of
        {
            return cells.clone();
        }
        let cells = Rc::new(self.history_entries(&of.0));
        *self.lines.days.borrow_mut() = Some((of, cells.clone()));
        cells
    }

    /// History shows every project's sessions: asked for, or no project is on screen.
    fn all_history(&self) -> bool {
        self.all_projects || self.tabs.active.is_none()
    }

    /// The shared filter, the All projects row, then the agent's sessions the filter leaves by day
    /// (each day foldable), lazily, or the hint to choose an AI.
    pub(crate) fn render_history(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        // Every row the filter leaves brings its day's header.
        let entries = self.history_cells(cx);
        let title = h_flex()
            .flex_none()
            .px(px(16.))
            .pb(px(16.))
            .justify_between()
            .child(
                div()
                    .id("history-title")
                    .role(Role::Heading)
                    .aria_label("History")
                    .text_size(fonts::ui(cx, 24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("History"),
            );
        // With no project open, all of them show.
        let all = self.tabs.active.map(|_| {
            Switch::new("all-projects")
                .xsmall()
                .label("All projects")
                .checked(self.all_projects)
                .on_click(cx.listener(|this, all: &bool, _, cx| {
                    this.all_projects = *all;
                    cx.notify();
                }))
        });
        let status = self.default_agent();
        let status = status.and_then(|agent| self.registry.read(cx).status(&agent));
        // Until the agent has said what it has, nothing is known of its past.
        let none = match status {
            _ if !entries.is_empty() || self.filtering(cx) => None,
            Some(AgentStatus::Ready(caps)) if !caps.list_sessions => {
                Some("This agent does not list its past sessions".to_string())
            }
            Some(AgentStatus::Ready(_)) => Some(match self.history.is_empty() {
                true => "No past sessions yet".into(),
                false => "No past sessions in this project".into(),
            }),
            _ => self.agent_problem(cx),
        };
        v_flex()
            .size_full()
            .pt(px(28.))
            .child(title.children(all))
            .child(self.filter_field(window, cx))
            .children(none.map(|none| list_hint("history-none", none, cx)))
            .children(
                (self.filtering(cx) && entries.is_empty())
                    .then(|| list_hint("sessions-no-match", "No sessions match", cx)),
            )
            .map(|el| match self.default_agent() {
                None => el.child(
                    div()
                        .id("history-hint")
                        .p_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Choose an agent in Settings to see its history.")
                        .test_support(),
                ),
                // Only the visible rows render: an agent can hold thousands of sessions.
                Some(_) => el.child(
                    uniform_list(
                        "history",
                        entries.len(),
                        cx.processor(move |this, range: Range<usize>, _, cx| {
                            range
                                .filter_map(|ix| match &entries[ix] {
                                    HistoryEntry::Day { key, label, count } => {
                                        let header = this.day_header(key, label, *count, cx);
                                        Some(header.into_any_element())
                                    }
                                    HistoryEntry::Row(ix, at) => {
                                        let (_, summary) = this.history.get(*at)?;
                                        Some(this.history_row(*ix, summary, cx).into_any_element())
                                    }
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .px(px(8.)),
                ),
            })
    }

    /// The history list's cells: each day's header (`Today`, `Yesterday`, `Last Week`, `Earlier`)
    /// with its count, then its rows unless folded.
    fn history_entries(&self, filter: &str) -> Vec<HistoryEntry> {
        let (all, now) = (self.all_history(), Utc::now());
        let rows = self.history.iter().enumerate().filter(|(_, (cwd, row))| {
            (all || self.tabs.here(cwd)) && shows(filter, history_title(row))
        });
        let unfolded = !filter.is_empty();
        let day = |row: &SessionSummary| {
            let days = (row.updated_at.as_deref())
                .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                .map(|at| (now - at.to_utc()).num_days());
            match days {
                Some(..1) => ("h-today", "Today"),
                Some(1) => ("h-yesterday", "Yesterday"),
                Some(2..=7) => ("h-week", "Last week"),
                _ => ("h-earlier", "Earlier"),
            }
        };
        let mut entries: Vec<HistoryEntry> = Vec::new();
        let (mut last, mut header) = (None, 0);
        for (ix, (at, (_, row))) in rows.enumerate() {
            let (key, label) = day(row);
            if last != Some(key) {
                (last, header) = (Some(key), entries.len());
                entries.push(HistoryEntry::Day {
                    key,
                    label,
                    count: 0,
                });
            }
            if let HistoryEntry::Day { count, .. } = &mut entries[header] {
                *count += 1;
            }
            if unfolded || !self.folded.contains(key) {
                entries.push(HistoryEntry::Row(ix, at));
            }
        }
        entries
    }

    /// A day's header cell: as tall as a row, the header at its foot, so the list stays uniform.
    fn day_header(
        &self,
        key: &'static str,
        label: &'static str,
        count: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let folded = self.folded.contains(key) && !self.filtering(cx);
        v_flex().w_full().h(px(44.)).justify_end().pb(px(2.)).child(
            section_header(key, label, Some(count), folded, cx)
                // Focusable, and Enter or Space clicks it.
                .tab_index(0)
                .on_click(cx.listener(move |this, _, _, cx| this.fold(key, cx)))
                .test_support(),
        )
    }

    /// What a History row's menu holds, for a right click and for Shift+F10.
    fn history_menu_of(&self, summary: &SessionSummary, cx: &Context<Self>) -> MenuBuild {
        let agent = self.default_agent();
        let forkable = agent.is_some_and(|agent| self.can_fork(&agent, cx));
        let beside = self.panes.len() < MAX_PANES;
        let (workspace, source) = (cx.weak_entity(), summary.clone());
        Rc::new(move |menu, _, _| {
            let item = |label: &'static str, run: fn(&mut Self, &SessionSummary, &mut Window, &mut Context<Self>)| {
                let (workspace, source) = (workspace.clone(), source.clone());
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let run = |w: &mut Self, cx: &mut Context<Self>| run(w, &source, window, cx);
                    workspace.update(cx, run).ok();
                })
            };
            (menu.dressed())
                .row(item("Open", |w, row, window, cx| {
                    w.resume(row, false, window, cx)
                }))
                .when(beside, |menu| {
                    let open = item("Open to the side", |w, row, window, cx| {
                        w.resume(row, true, window, cx)
                    });
                    menu.row(open)
                })
                .when(forkable, |menu| {
                    menu.row(item("Fork", |w, row, window, cx| {
                        let Some(agent) = w.default_agent() else {
                            return;
                        };
                        let (id, title, cwd) = (row.id.clone(), row.title.clone(), row.cwd.clone());
                        w.fork(agent, id, title, cwd, window, cx)
                    }))
                })
        })
    }

    /// Shift+F10 on the row of the past session `id`: its menu under it, with the focus in it. It
    /// gives the focus back, unless what it did took it.
    fn open_history_menu(
        &mut self,
        id: String,
        build: MenuBuild,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = window.focused(cx);
        let build: MenuBuild = Rc::new(move |menu, window, cx| {
            let menu = match &row {
                Some(row) => menu.action_context(row.clone()),
                None => menu,
            };
            build(menu, window, cx)
        });
        let closed = |this: &mut Self, _, _: &mut Window, cx: &mut Context<Self>| {
            this.history_menu = None;
            cx.notify();
        };
        self.history_menu = Some((id, keyed_menu(build, closed, window, cx)));
        cx.notify();
    }

    /// A History row (the mockup's `.r1`): ↺, the title and how long ago it was updated; Open to
    /// the side shows on hover. Tab reaches it, and Return or Space opens it.
    fn history_row(
        &self,
        ix: usize,
        summary: &SessionSummary,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let title = history_title(summary).to_string();
        let date = (summary.updated_at.as_deref()).and_then(|at| relative_date(at, Utc::now()));
        let (open, side, id) = (summary.clone(), summary.clone(), summary.id.clone());
        let menu = self.history_menu_of(summary, cx);
        let keyed = menu.clone();
        let popup = (self.history_menu.as_ref())
            .filter(|(of, _)| *of == summary.id)
            .map(|(_, (menu, _))| {
                let under = div().absolute().top(relative(1.)).left(px(8.));
                under.child(over_rows(menu.clone()))
            });
        let ring = cx.theme().ring;
        let dragged = DraggedSession {
            title: title.clone().into(),
            source: Dragged::History(summary.clone()),
        };
        let elsewhere = self.elsewhere.contains(&summary.id)
            && self.session("claude", &summary.id, cx).is_none();
        let agent = self.default_agent().unwrap_or_default();
        let glyph = match elsewhere {
            true => ring_glyph(cx).child(
                Icon::new(Lucide::AppWindow)
                    .size(px(11.))
                    .text_color(aurora::nevoa(cx)),
            ),
            false => ring_glyph(cx).child(
                Icon::new(Lucide::RotateCcwClock)
                    .size(px(11.))
                    .text_color(aurora::nevoa(cx)),
            ),
        };
        let line = match elsewhere {
            true => div()
                .id(("history-elsewhere", ix))
                .aria_label("Open elsewhere")
                .child("Open elsewhere")
                .test_support()
                .into_any_element(),
            false => div()
                .child(
                    (summary.cwd.file_name())
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                )
                .into_any_element(),
        };
        two_line_row(false, false, cx)
            .id(("history-row", ix))
            // A list's row is laid out on its own: without a width it takes its title's.
            .w_full()
            .h(px(44.))
            .child(
                ringed(h_flex())
                    .rounded(px(8.))
                    .id(("history", ix))
                    .role(Role::Button)
                    .tab_index(0)
                    .focus_visible(move |el| el.border_color(ring))
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .aria_label(title.clone())
                    .child(glyph)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(fonts::ui(cx, 13.))
                                    .line_height(px(18.))
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(fonts::ui(cx, 11.))
                                    .line_height(px(15.))
                                    .text_color(aurora::nevoa(cx))
                                    .child(line),
                            ),
                    )
                    .child(meta(date, agent, ("history-agent", ix), cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.resume(&open, false, window, cx)
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if menu_key(event) {
                            cx.stop_propagation();
                            this.open_history_menu(id.clone(), keyed.clone(), window, cx);
                        }
                    }))
                    .on_drag(dragged, DraggedSession::preview)
                    // Registers the id so tests can find and drag it.
                    .test_support(),
            )
            .when(self.panes.len() < MAX_PANES, |el| {
                el.child(
                    hover_chip().child(side_button(("history-side", ix), cx).on_click(
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.resume(&side, true, window, cx)
                        }),
                    )),
                )
            })
            .children(popup)
            .context_menu(move |now, window, cx| menu(now, window, cx))
    }
}

pub(super) fn history_title(summary: &SessionSummary) -> &str {
    summary.title.as_deref().unwrap_or(&summary.id)
}
