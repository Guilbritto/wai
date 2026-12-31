//! 10 · Caixa de entrada (`#caixa`): everything that needs you, as a list or in focus mode, and
//! the page's own column of filters (`inbox_side`).
use chrono::{Local, TimeZone};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::avatar::Mood;
use super::cards::{Act, Kind, Request, Tone, push_button, serif};
use super::i18n;
use super::view::{first_line, icon_button};
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};

/// Which requests the inbox lists.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Kind(Kind),
    Bot(usize),
    Sessions,
    Resolved,
}

pub(super) struct Needs {
    /// "Foco" mode: one request at a time.
    pub focus_mode: bool,
    pub filter: Filter,
    /// The most requests seen at once, for the progress of the focus mode.
    pub peak: usize,
    /// Requests skipped with J, at the end of the line.
    pub skipped: Vec<u64>,
    /// Currently selected request job in list mode (`J`/`K` navigation).
    pub selected: Option<u64>,
    pub keys: FocusHandle,
}

impl Needs {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus_mode: false,
            filter: Filter::All,
            peak: 0,
            skipped: Vec::new(),
            selected: None,
            keys: cx.focus_handle(),
        }
    }
}

impl Bots {
    pub(super) fn respond_review(
        &mut self,
        id: u64,
        approve: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.jobs.iter().any(|j| j.id == id && j.review) {
            return false;
        }
        if approve {
            self.approve(id, cx);
        } else {
            self.cancel(id, cx);
        }
        true
    }

    fn resolved_today(&self) -> Vec<(usize, i64, String)> {
        let midnight = Local::now()
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|t| t.and_local_timezone(Local).earliest())
            .map_or(0, |t| t.timestamp_millis());
        let mut rows: Vec<(usize, i64, String)> = self
            .store
            .bots
            .iter()
            .enumerate()
            .flat_map(|(i, b)| {
                b.receipts
                    .iter()
                    .filter(|r| r.finished >= midnight)
                    .map(move |r| (i, r.finished, first_line(&r.label)))
            })
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.1));
        rows
    }

    fn inbox_requests(&self, cx: &App) -> Vec<Request> {
        let filter = self.needs.filter;
        let skipped = self.needs.skipped.clone();
        let mut all = self.requests(cx);
        all.retain(|r| match filter {
            Filter::All => true,
            Filter::Kind(k) => r.kind == k,
            Filter::Bot(b) => r.bot == b,
            Filter::Sessions | Filter::Resolved => false,
        });
        all.sort_by_key(|r| {
            skipped
                .iter()
                .position(|j| *j == r.job)
                .map_or(0, |p| p + 1)
        });
        all
    }

    /// The inbox's own column of filters, in place of the roster.
    pub(super) fn inbox_side(&self, width: f32, cx: &Context<Self>) -> Div {
        let all = self.requests(cx);
        let count = |f: &dyn Fn(&Request) -> bool| all.iter().filter(|r| f(r)).count();
        let ink = a::tinta_2(cx);
        let quiet = a::nevoa_2(cx);
        let active = self.needs.filter;
        let row = |id: ElementId,
                   filter: Filter,
                   icon: AnyElement,
                   label: String,
                   n: usize,
                   amber: bool,
                   cx: &Context<Self>| {
            let on = active == filter;
            let hover = a::vidro(cx);
            h_flex()
                .id(id)
                .h(px(30.))
                .px(px(8.))
                .gap(px(9.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(fonts::ui(cx, 13.))
                .text_color(if on { a::tinta(cx) } else { ink })
                .when(on, |r| r.bg(cx.theme().list_active))
                .when(!on, |r| r.hover(move |s| s.bg(hover)))
                .child(icon)
                .child(div().flex_1().child(label))
                .child(
                    div()
                        .when(amber && n > 0, |d| {
                            d.min_w(px(18.))
                                .px(px(5.))
                                .rounded(px(6.))
                                .bg(a::brasa(cx).opacity(0.14))
                                .text_color(a::brasa_text(cx))
                                .text_size(fonts::ui(cx, 11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_height(px(18.))
                                .text_center()
                        })
                        .when(!(amber && n > 0), |d| {
                            d.text_size(fonts::ui(cx, 12.)).text_color(a::nevoa_2(cx))
                        })
                        .child(n.to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.needs.filter = filter;
                    cx.notify();
                }))
        };
        let glyph = |i: Lucide, on: bool| {
            Icon::new(i)
                .size(px(16.))
                .text_color(if on { a::tinta(cx) } else { quiet })
                .into_any_element()
        };
        let heading = |text: &'static str| {
            div()
                .px(px(8.))
                .pt(px(14.))
                .pb(px(6.))
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(quiet)
                .child(text)
        };
        let mut list = v_flex()
            .px(px(10.))
            .child(heading(i18n::t(self.language, i18n::NAV_INBOX)))
            .child(row(
                "inbox-all".into(),
                Filter::All,
                glyph(Lucide::Inbox, active == Filter::All),
                i18n::t(self.language, i18n::FILTER_ALL).into(),
                all.len(),
                true,
                cx,
            ));
        for (id, kind, icon) in [
            ("inbox-approvals", Kind::Approval, Lucide::ShieldCheck),
            (
                "inbox-questions",
                Kind::Question,
                Lucide::CircleQuestionMark,
            ),
            ("inbox-access", Kind::Access, Lucide::KeyRound),
        ] {
            let label = match kind {
                Kind::Approval => i18n::t(self.language, i18n::FILTER_APPROVALS),
                Kind::Question => i18n::t(self.language, i18n::FILTER_QUESTIONS),
                Kind::Access => i18n::t(self.language, i18n::FILTER_ACCESS),
            };
            list = list.child(row(
                id.into(),
                Filter::Kind(kind),
                glyph(icon, active == Filter::Kind(kind)),
                label.into(),
                count(&|r| r.kind == kind),
                false,
                cx,
            ));
        }
        list = list.child(heading(i18n::t(self.language, i18n::FILTER_FROM)));
        for b in 0..self.store.bots.len() {
            let n = count(&|r| r.bot == b);
            let busy = all.iter().any(|r| r.bot == b);
            let (look, name) = {
                let p = &self.store.bots[b].current.profile;
                (p.look, p.name.clone())
            };
            if n == 0 && !busy && b >= 6 {
                continue;
            }
            let face = self.thumbs.peek(look, Mood::Idle);
            list = list.child(row(
                ("inbox-bot", b).into(),
                Filter::Bot(b),
                match face {
                    Some(f) => img(f).size(px(18.)).flex_none().into_any_element(),
                    None => div().size(px(18.)).into_any_element(),
                },
                name,
                n,
                false,
                cx,
            ));
        }
        list = list
            .child(row(
                "inbox-sessions".into(),
                Filter::Sessions,
                glyph(Lucide::SquareTerminal, active == Filter::Sessions),
                i18n::t(self.language, i18n::FILTER_SESSIONS).into(),
                0,
                false,
                cx,
            ))
            .child(heading(i18n::t(self.language, i18n::FILTER_EARLIER)))
            .child(row(
                "inbox-resolved".into(),
                Filter::Resolved,
                glyph(Lucide::RotateCcw, active == Filter::Resolved),
                i18n::t(self.language, i18n::RESOLVED_TODAY).into(),
                self.resolved_today().len(),
                false,
                cx,
            ));
        v_flex()
            .flex_none()
            .w(px(width))
            .h_full()
            .border_r_1()
            .border_color(a::vidro_forte(cx))
            .bg(a::glass(cx))
            .child(
                h_flex()
                    .h(px(46.))
                    .flex_none()
                    .justify_end()
                    .pr(px(6.))
                    .border_b_1()
                    .border_color(a::borda(cx))
                    .child(icon_button(
                        "hide-inbox-side",
                        i18n::t(self.language, i18n::HIDE_FILTERS),
                        Lucide::PanelLeft,
                        cx,
                        |this, _, cx| {
                            this.nav.hidden = true;
                            cx.notify();
                        },
                    )),
            )
            .child(
                v_flex()
                    .id("inbox-filters")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
    }

    pub(super) fn inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.warm_faces(window) {
            cx.notify();
        }
        let requests = self.inbox_requests(cx);
        let filter = self.needs.filter;
        let pending = self.pending(cx);
        self.needs.peak = if pending == 0 {
            0
        } else {
            self.needs.peak.max(requests.len())
        };
        if window.focused(cx).is_none() {
            window.focus(&self.needs.keys, cx);
        }
        let focus_mode = self.needs.focus_mode;
        let seg_button =
            |id: &'static str, icon: Lucide, label: &'static str, on: bool, mode: bool| {
                let ink = a::tinta(cx);
                h_flex()
                    .id(id)
                    .h(px(24.))
                    .px(px(10.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if on {
                        a::borda_forte(cx)
                    } else {
                        transparent_black()
                    })
                    .when(on, |b| b.bg(a::vidro_forte(cx)))
                    .text_color(if on { ink } else { a::nevoa(cx) })
                    .hover(move |s| s.text_color(ink))
                    .cursor_pointer()
                    .text_size(fonts::ui(cx, 12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(Icon::new(icon).size(px(13.)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.needs.focus_mode = mode;
                        cx.notify();
                    }))
            };
        let head = h_flex()
            .items_end()
            .gap(px(14.))
            .mb(px(20.))
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        div()
                            .font_family(serif(cx))
                            .text_size(fonts::ui(cx, 34.))
                            .line_height(relative(1.))
                            .child(i18n::t(self.language, i18n::NAV_INBOX)),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .text_size(fonts::ui(cx, 13.))
                            .text_color(a::nevoa(cx))
                            .child(i18n::t(self.language, i18n::INBOX_SUBTITLE)),
                    ),
            )
            .child(
                h_flex()
                    .p(px(2.))
                    .gap(px(2.))
                    .rounded(px(8.))
                    .bg(a::vidro(cx))
                    .child(seg_button(
                        "inbox-list",
                        Lucide::List,
                        i18n::t(self.language, i18n::MODE_LIST),
                        !focus_mode,
                        false,
                    ))
                    .child(seg_button(
                        "inbox-focus",
                        Lucide::Target,
                        i18n::t(self.language, i18n::MODE_FOCUS),
                        focus_mode,
                        true,
                    )),
            );
        let body = if filter == Filter::Resolved {
            self.resolved_list(window, cx)
        } else if requests.is_empty()
            && !(filter == Filter::All && !focus_mode && !self.store.paused_chains.is_empty())
        {
            self.inbox_zero(filter, window, cx)
        } else if focus_mode && !requests.is_empty() {
            self.inbox_focus(&requests, cx)
        } else {
            self.inbox_list(&requests, window, cx)
        };
        let ordered_requests: Vec<&Request> = if focus_mode {
            requests.iter().collect()
        } else {
            let (now, earlier): (Vec<&Request>, Vec<&Request>) =
                requests.iter().partition(|r| r.age_ms < 15 * 60_000);
            now.into_iter().chain(earlier).collect()
        };
        let ordered_ids: Vec<u64> = ordered_requests.iter().map(|r| r.job).collect();
        let active_ix = if focus_mode {
            0
        } else {
            self.needs
                .selected
                .and_then(|sel| ordered_ids.iter().position(|id| *id == sel))
                .unwrap_or(0)
        };
        let active_job = ordered_ids.get(active_ix).copied();
        let keys = ordered_requests.get(active_ix).map(|r| r.choices.clone());
        let first = ordered_ids.first().copied();
        let live_ids: Vec<u64> = ordered_ids.clone();
        v_flex()
            .id("inbox-page")
            .track_focus(&self.needs.keys)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if key == "escape" && this.needs.focus_mode {
                    this.needs.focus_mode = false;
                    cx.notify();
                    return;
                }
                if matches!(key, "j" | "down") {
                    if this.needs.focus_mode {
                        if let Some(job) = first {
                            this.needs.skipped.retain(|j| *j != job);
                            this.needs.skipped.push(job);
                            cx.notify();
                        }
                    } else if !ordered_ids.is_empty() {
                        let next_ix = (active_ix + 1).min(ordered_ids.len() - 1);
                        this.needs.selected = Some(ordered_ids[next_ix]);
                        cx.notify();
                    }
                    return;
                }
                if matches!(key, "k" | "up") {
                    if this.needs.focus_mode {
                        while let Some(popped) = this.needs.skipped.pop() {
                            if live_ids.contains(&popped) {
                                cx.notify();
                                break;
                            }
                        }
                    } else if !ordered_ids.is_empty() {
                        let prev_ix = active_ix.saturating_sub(1);
                        this.needs.selected = Some(ordered_ids[prev_ix]);
                        cx.notify();
                    }
                    return;
                }
                let Some(choices) = &keys else { return };
                let pick = match key {
                    "a" => choices.iter().find(|c| {
                        matches!(c.act, Act::Approve(_) | Act::Permit(..))
                            && c.role == Tone::Primary
                    }),
                    "d" => choices.iter().find(|c| match &c.act {
                        Act::Deny(jid) => !this
                            .jobs
                            .iter()
                            .any(|j| j.id == *jid && j.budget_pause.is_some()),
                        Act::Decline(..) => true,
                        Act::Permit(_, ch, _) => matches!(
                            ch.kind,
                            wai_agent::ChoiceKind::RejectOnce | wai_agent::ChoiceKind::RejectAlways
                        ),
                        _ => false,
                    }),
                    "enter" => {
                        if this.needs.focus_mode {
                            choices.iter().find(|c| c.key == "⏎")
                        } else {
                            choices.iter().find(|c| matches!(c.act, Act::Open(_)))
                        }
                    }
                    "v" => choices
                        .iter()
                        .find(|c| c.key.eq_ignore_ascii_case("v") || matches!(c.act, Act::Open(_))),
                    d if matches!(d, "1" | "2" | "3") => choices.iter().find(|c| c.key == d),
                    _ => None,
                };
                if let Some(c) = pick {
                    let act = c.act.clone();
                    this.resolve(&act, cx);
                } else if let Some(job) = active_job {
                    this.needs.selected = Some(job);
                }
            }))
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(900.))
                    .px(px(32.))
                    .pt(px(24.))
                    .pb(px(40.))
                    .child(head)
                    .child(body),
            )
            .into_any_element()
    }

    fn inbox_section(&self, text: &'static str, first: bool, cx: &App) -> Div {
        div()
            .mt(px(if first { 0. } else { 18. }))
            .mb(px(2.))
            .text_size(fonts::ui(cx, 12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(a::nevoa_2(cx))
            .child(text)
    }

    fn inbox_list(
        &mut self,
        requests: &[Request],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // "Agora" is the last quarter hour; the rest is "Mais cedo".
        let (now, earlier): (Vec<_>, Vec<_>) =
            requests.iter().partition(|r| r.age_ms < 15 * 60_000);
        let first_visual = now.first().or_else(|| earlier.first()).map(|r| r.job);
        let selected = self
            .needs
            .selected
            .filter(|sel| requests.iter().any(|r| r.job == *sel))
            .or(first_visual);
        let mut i = 0;
        let mut list = v_flex().gap(px(12.)).child(
            div()
                .text_size(fonts::ui(cx, 11.5))
                .text_color(a::nevoa_2(cx))
                .child(i18n::t(self.language, i18n::INBOX_SHORTCUTS)),
        );
        if self.needs.filter == Filter::All && !self.store.paused_chains.is_empty() {
            i = 1;
            let chains = self.store.paused_chains.clone();
            list = list.child(self.inbox_section(
                i18n::t(self.language, i18n::PAUSED_CHAINS),
                true,
                cx,
            ));
            for chain in chains {
                let cid = chain.id;
                let target = chain.target;
                let next = chain
                    .next
                    .iter()
                    .filter_map(|&b| {
                        self.store
                            .bots
                            .get(b)
                            .map(|entry| format!("@{}", entry.current.profile.handle))
                    })
                    .collect::<Vec<_>>()
                    .join(" → ");
                list = list.child(
                    h_flex()
                        .gap(px(10.))
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(a::brasa(cx).opacity(0.4))
                        .bg(a::brasa(cx).opacity(0.06))
                        .items_center()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(match self.language {
                                            wai_settings::UiLanguage::Portuguese => {
                                                format!("Cadeia pausada · próximo: {next}")
                                            }
                                            wai_settings::UiLanguage::English => {
                                                format!("Paused chain · next: {next}")
                                            }
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 11.5))
                                        .text_color(a::nevoa(cx))
                                        .truncate()
                                        .child(chain.reason),
                                ),
                        )
                        .child(
                            push_button(
                                ("inbox-chain-open", cid as usize),
                                Some(Lucide::ArrowRight),
                                i18n::t(self.language, i18n::OPEN),
                                None,
                                false,
                                false,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, w, cx| {
                                    this.select(target, w, cx);
                                },
                            )),
                        ),
                );
            }
        }
        for (title, group) in [
            (i18n::t(self.language, i18n::SECTION_NOW), now),
            (i18n::t(self.language, i18n::SECTION_EARLIER), earlier),
        ] {
            if group.is_empty() {
                continue;
            }
            list = list.child(self.inbox_section(title, i == 0, cx));
            for r in group {
                list = list.child(motion::rise(
                    ("inbox-card", r.job as usize),
                    i,
                    self.request_card(r, Some(r.job) == selected, false, false, cx),
                ));
                i += 1;
            }
        }
        let resolved = self.resolved_today();
        if !resolved.is_empty() {
            list = list
                .child(self.inbox_section(i18n::t(self.language, i18n::RESOLVED_TODAY), false, cx))
                .child(self.past_list(&resolved[..resolved.len().min(3)], window, cx));
        }
        list
    }

    fn resolved_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let resolved = self.resolved_today();
        if resolved.is_empty() {
            return v_flex().child(super::view::note(
                i18n::t(self.language, i18n::NOTHING_RESOLVED_TODAY),
                cx,
            ));
        }
        v_flex()
            .child(self.inbox_section(i18n::t(self.language, i18n::RESOLVED_TODAY), true, cx))
            .child(self.past_list(&resolved, window, cx))
    }

    fn past_list(
        &mut self,
        rows: &[(usize, i64, String)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut list = v_flex()
            .rounded(px(12.))
            .border_1()
            .border_color(a::borda(cx))
            .overflow_hidden();
        for (n, (bot, at, label)) in rows.iter().enumerate() {
            let p = &self.store.bots[*bot].current.profile;
            let (look, name) = (p.look, p.name.clone());
            let face = self.thumbs.get_mood(look, Mood::Idle, window);
            let time = Local
                .timestamp_millis_opt(*at)
                .single()
                .map(|d| d.format("%H:%M").to_string())
                .unwrap_or_default();
            list = list.child(
                h_flex()
                    .gap(px(12.))
                    .px(px(14.))
                    .py(px(10.))
                    .items_center()
                    .when(n + 1 < rows.len(), |r| {
                        r.border_b_1().border_color(a::borda(cx))
                    })
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa(cx))
                    .child(img(face).size(px(20.)).flex_none())
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(a::tinta(cx))
                                    .child(name),
                            )
                            .child(div().truncate().child(first_line(label))),
                    )
                    .child(div().text_color(a::nevoa_2(cx).opacity(0.8)).child(time)),
            );
        }
        list
    }

    fn inbox_focus(&self, requests: &[Request], cx: &Context<Self>) -> Div {
        let total = self.needs.peak.max(requests.len());
        let done = total - requests.len();
        let kbd = |k: &'static str| {
            div()
                .min_w(px(18.))
                .h(px(18.))
                .px(px(4.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .bg(a::vidro(cx))
                .border_1()
                .border_color(a::borda_forte(cx))
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(a::nevoa(cx))
                .child(k)
        };
        let hint = |keys: &[&'static str], text: &'static str| {
            h_flex()
                .gap(px(6.))
                .items_center()
                .children(keys.iter().map(|k| kbd(k)))
                .child(text)
        };
        v_flex()
            .items_center()
            .px(px(40.))
            .pt(px(34.))
            .child(
                h_flex()
                    .gap(px(10.))
                    .mb(px(18.))
                    .items_center()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .children((0..total).map(|i| {
                        div().w(px(22.)).h(px(4.)).rounded(px(2.)).bg(if i < done {
                            a::nevoa_2(cx)
                        } else if i == done {
                            a::brasa(cx)
                        } else {
                            a::vidro_forte(cx)
                        })
                    }))
                    .child(match self.language {
                        wai_settings::UiLanguage::Portuguese => {
                            format!("{} de {}", done + 1, total)
                        }
                        wai_settings::UiLanguage::English => format!("{} of {}", done + 1, total),
                    }),
            )
            .child(div().w(px(640.)).max_w_full().child(self.request_card(
                &requests[0],
                true,
                false,
                true,
                cx,
            )))
            .child(
                h_flex()
                    .mt(px(18.))
                    .gap(px(18.))
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(hint(&["A"], i18n::t(self.language, ("aprovar", "approve"))))
                    .child(hint(&["D"], i18n::t(self.language, ("recusar", "deny"))))
                    .child(hint(
                        &["1", "2", "3"],
                        i18n::t(self.language, ("opções", "options")),
                    ))
                    .child(hint(
                        &["V"],
                        i18n::t(self.language, ("contexto", "context")),
                    ))
                    .child(hint(
                        &["J", "K"],
                        i18n::t(self.language, ("pular / voltar", "next / prev")),
                    ))
                    .child(hint(&["esc"], i18n::t(self.language, ("lista", "list")))),
            )
    }

    /// The empty inbox: the team in silence, no party.
    fn inbox_zero(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let sizes = [40., 64., 44., 36.];
        let faces = (0..self.store.bots.len().min(4))
            .map(|i| {
                let p = &self.store.bots[i].current.profile;
                let look = p.look;
                self.thumbs.get_mood(look, Mood::Idle, window)
            })
            .collect::<Vec<_>>();
        v_flex()
            .items_center()
            .justify_center()
            .min_h(px(520.))
            .text_center()
            .child(
                h_flex().gap(px(26.)).items_end().children(
                    faces
                        .into_iter()
                        .zip(sizes)
                        .map(|(f, s)| img(f).size(px(s))),
                ),
            )
            .child(
                div()
                    .mt(px(26.))
                    .font_family(serif(cx))
                    .text_size(fonts::ui(cx, 44.))
                    .line_height(relative(1.))
                    .child(if filter == Filter::All {
                        i18n::t(self.language, i18n::ALL_CAUGHT_UP)
                    } else {
                        i18n::t(self.language, i18n::NOTHING_HERE)
                    }),
            )
            .child(
                div()
                    .mt(px(12.))
                    .mb(px(22.))
                    .text_size(fonts::ui(cx, 14.))
                    .text_color(a::nevoa(cx))
                    .child(i18n::t(self.language, i18n::INBOX_ZERO_SUB)),
            )
            .child(
                push_button(
                    "inbox-overview",
                    Some(Lucide::Telescope),
                    i18n::t(self.language, i18n::NAV_OVERVIEW),
                    None,
                    false,
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Overview, cx))),
            )
    }
}
