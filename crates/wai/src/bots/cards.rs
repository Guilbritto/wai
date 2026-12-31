//! The "precisa de você" request card (`dcard` in WAI-V4.html), and where its requests come from:
//! reviews waiting on a job, and the permission requests and questions of bot sessions.
use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::{ChoiceKind, FieldKind, PermissionChoice, QuestionAnswer};

use super::avatar::Mood;
use super::view::first_line;
use super::{BotEvent, Bots};
use crate::chat::{ChatItem, ChatSession};
use crate::{appearance::fonts, aurora as a};

/// The prototype's `--serif`: New York, loaded from the system once (it is not an installed
/// family GPUI can look up by name); Georgia where the file is missing.
pub(crate) fn serif(cx: &App) -> &'static str {
    use std::sync::OnceLock;
    static FAMILY: OnceLock<&'static str> = OnceLock::new();
    FAMILY.get_or_init(|| {
        let fonts = ["NewYork.ttf", "NewYorkItalic.ttf"]
            .iter()
            .filter_map(|f| std::fs::read(format!("/System/Library/Fonts/{f}")).ok())
            .map(std::borrow::Cow::Owned)
            .collect::<Vec<_>>();
        let system = cx.text_system();
        if fonts.len() == 2 {
            let _ = system.add_fonts(fonts);
        }
        // macOS registers it as a hidden family, ".New York".
        let found = system
            .all_font_names()
            .iter()
            .any(|n| n == ".New York")
            .then_some(".New York");
        found.unwrap_or("Georgia")
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Approval,
    Question,
    Access,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Approval => "Aprovação",
            Self::Question => "Pergunta",
            Self::Access => "Acesso",
        }
    }
}

/// A run of text, plain or `code`.
#[derive(Clone)]
pub(super) enum Span {
    Text(String),
    Code(String),
}

/// Splits `text` on backticks: odd parts are code.
pub(super) fn spans(text: &str) -> Vec<Span> {
    text.split('`')
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| {
            if i % 2 == 1 {
                Span::Code(s.to_owned())
            } else {
                Span::Text(s.to_owned())
            }
        })
        .collect()
}

#[derive(Clone)]
#[allow(dead_code)] // `Check` and `Branch` are for the pages that reuse the card.
pub(super) enum Meta {
    Files(usize),
    Diff(usize, usize),
    Check(String),
    Branch(String),
    Origin(String),
    Cost(String),
    Mcp(usize),
}

/// What a choice does when picked.
#[derive(Clone)]
pub(super) enum Act {
    Approve(u64),
    OverrideBudget(u64),
    OpenSettings(usize),
    Deny(u64),
    Open(Entity<ChatSession>),
    Permit(Entity<ChatSession>, PermissionChoice, u64),
    Pick(Entity<ChatSession>, u64, String, String, String),
    Decline(Entity<ChatSession>, u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Primary,
    Plain,
    Quiet,
}

#[derive(Clone)]
pub(super) struct Choice {
    pub label: String,
    pub hint: Option<&'static str>,
    pub role: Tone,
    /// The key that picks it (`⏎`, `V`, or the number).
    pub key: String,
    pub act: Act,
}

#[derive(Clone)]
pub(super) struct Request {
    pub job: u64,
    pub bot: usize,
    pub who: String,
    pub face: Option<Arc<RenderImage>>,
    pub kind: Kind,
    pub ctx: String,
    pub age_ms: i64,
    pub title: Vec<Span>,
    pub detail: Vec<Span>,
    pub meta: Vec<Meta>,
    pub choices: Vec<Choice>,
    pub why: Option<String>,
    pub preview: Option<String>,
    pub handoff_preview: Option<String>,
}

impl Request {
    pub fn time(&self) -> String {
        let min = self.age_ms / 60_000;
        match min {
            0 => "agora".into(),
            1..=59 => format!("{min} min"),
            60..=1439 => format!("{} h", min / 60),
            _ => format!("{} d", min / 1440),
        }
    }
}

pub(super) fn line_counts(old: Option<&str>, new: &str) -> (usize, usize) {
    let old_lines = old.unwrap_or_default().lines().collect::<Vec<_>>();
    let new_lines = new.lines().collect::<Vec<_>>();
    let before = old_lines.iter().copied().collect::<HashSet<_>>();
    let after = new_lines.iter().copied().collect::<HashSet<_>>();
    (
        new_lines.iter().filter(|l| !before.contains(*l)).count(),
        old_lines.iter().filter(|l| !after.contains(*l)).count(),
    )
}

impl Bots {
    /// Renders every bot's resting face so the cards and rows can show them. Whether any was new.
    pub(super) fn warm_faces(&mut self, window: &mut Window) -> bool {
        let mut fresh = false;
        for b in &self.store.bots {
            let look = b.current.profile.look;
            if self.thumbs.peek(look, Mood::Idle).is_none() {
                fresh = true;
                self.thumbs.get_mood(look, Mood::Idle, window);
            }
        }
        fresh
    }

    /// Everything waiting on the user, newest first.
    pub(super) fn requests(&self, cx: &App) -> Vec<Request> {
        let mut out = Vec::new();
        let ids = self
            .jobs
            .iter()
            .filter(|j| j.needs_you(cx))
            .map(|j| j.id)
            .collect::<Vec<_>>();
        for id in ids {
            let Some(j) = self.jobs.iter().find(|j| j.id == id) else {
                continue;
            };
            let (bot, age_ms) = (j.bot, j.elapsed_ms());
            let profile = &self.store.bots[bot].current.profile;
            let who = profile.name.clone();
            let face = self.thumbs.peek(profile.look, Mood::Idle);
            let task = first_line(&j.task);
            let mut r = Request {
                job: id,
                bot,
                who: who.clone(),
                face,
                kind: Kind::Approval,
                ctx: String::new(),
                age_ms,
                title: Vec::new(),
                detail: Vec::new(),
                meta: Vec::new(),
                choices: Vec::new(),
                why: None,
                preview: None,
                handoff_preview: None,
            };
            let origin_label = if let Some(from) = j.from {
                format!("Repasse @{}", self.store.bots[from].current.profile.handle)
            } else if j.fanout.is_some() {
                "Paralelo".into()
            } else if j.run.is_some() {
                "Automação".into()
            } else if let Some(item_id) = j.item {
                format!("Item #{item_id}")
            } else {
                "Direta".into()
            };
            r.meta.push(Meta::Origin(origin_label));
            if let Some(branch) = j
                .branch
                .as_deref()
                .or_else(|| j.artifact.as_ref().and_then(|a| a.branch.as_deref()))
            {
                r.meta.push(Meta::Branch(branch.to_owned()));
            }
            if !profile.access.disabled.is_empty() {
                r.meta.push(Meta::Mcp(profile.access.disabled.len()));
            }
            if let Some(s) = &j.session
                && j.start_cost_known
                && let Some(cur) = s.read(cx).model.usage.as_ref().and_then(|u| u.cost_usd)
            {
                let delta = cur - j.start_cost;
                if delta.is_finite() && delta > 0. {
                    r.meta.push(Meta::Cost(super::runs::usd(delta)));
                }
            }
            let session = j.session.clone();
            if let Some(pause) = &j.budget_pause {
                let scope = if pause.weekly { "semana" } else { "execução" };
                r.kind = Kind::Approval;
                r.title = spans(&pause.reason);
                r.ctx = format!(
                    "pausado por orçamento ({scope}) · {}",
                    super::runs::usd(pause.spent)
                );
                if !task.is_empty() {
                    r.detail = spans(&task);
                }
                r.choices = vec![
                    Choice {
                        label: if j.pending_override {
                            "Retomando…".into()
                        } else {
                            "Continuar só esta vez".into()
                        },
                        hint: None,
                        role: if j.pending_override {
                            Tone::Plain
                        } else {
                            Tone::Primary
                        },
                        key: String::new(),
                        act: Act::OverrideBudget(id),
                    },
                    Choice {
                        label: "Ajustar limite".into(),
                        hint: None,
                        role: Tone::Plain,
                        key: String::new(),
                        act: Act::OpenSettings(bot),
                    },
                    Choice {
                        label: "Encerrar".into(),
                        hint: None,
                        role: Tone::Quiet,
                        key: String::new(),
                        act: Act::Deny(id),
                    },
                ];
                out.push(r);
                continue;
            }
            if j.review {
                match j.from {
                    Some(from) => {
                        let from = &self.store.bots[from].current.profile.name;
                        r.title = spans(&format!(
                            "Autorizar o repasse de {from} para {who} com o histórico recente da sala?"
                        ));
                        r.ctx = format!("repasse de {from}");
                    }
                    None => {
                        r.title = spans(&format!("Posso iniciar a tarefa de {who}?"));
                        r.ctx = "revisão antes de começar".into();
                    }
                }
                if !task.is_empty() {
                    r.detail = spans(&task);
                }
                if let Some(art) = &j.artifact {
                    let mut lines = Vec::new();
                    if !art.files.is_empty() {
                        lines.push(format!(
                            "Arquivos: {} (+{} −{})",
                            art.files
                                .iter()
                                .take(4)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", "),
                            art.additions,
                            art.deletions
                        ));
                    }
                    if !art.checks.is_empty() {
                        lines.push(format!("Checks: {}", art.checks.join(" · ")));
                    }
                    if !art.risks.is_empty() {
                        lines.push(format!("Riscos: {}", art.risks.join(" · ")));
                    }
                    if !art.summary.trim().is_empty() {
                        let brief: String = art.summary.trim().chars().take(240).collect();
                        lines.push(format!("Resumo: {brief}"));
                    }
                    if !lines.is_empty() {
                        r.handoff_preview = Some(lines.join("\n"));
                    }
                }
                r.choices = vec![
                    Choice {
                        label: "Aprovar".into(),
                        hint: None,
                        role: Tone::Primary,
                        key: "⏎".into(),
                        act: Act::Approve(id),
                    },
                    Choice {
                        label: "Negar".into(),
                        hint: None,
                        role: Tone::Quiet,
                        key: String::new(),
                        act: Act::Deny(id),
                    },
                ];
                out.push(r);
                continue;
            }
            let Some(s) = session else { continue };
            r.ctx = if task.is_empty() {
                "sessão do bot".into()
            } else {
                task.chars().take(48).collect()
            };
            let waiting = s.read(cx).model.waiting.first().cloned();
            match waiting {
                Some(ChatItem::Permission { request, .. }) => {
                    let allow = |k| request.options.iter().find(|c| c.kind == k).cloned();
                    let deny = request
                        .options
                        .iter()
                        .find(|c| c.kind == ChoiceKind::RejectOnce)
                        .or_else(|| {
                            request
                                .options
                                .iter()
                                .find(|c| c.kind == ChoiceKind::RejectAlways)
                        })
                        .cloned();
                    let rid = request.id;
                    let mut choices = Vec::new();
                    if let Some(d) = &request.diff {
                        r.kind = Kind::Approval;
                        r.title = spans(&format!("{who} quer editar `{}`", d.path.display()));
                        let (plus, minus) = line_counts(d.old_text.as_deref(), &d.new_text);
                        r.meta.push(Meta::Files(1));
                        r.meta.push(Meta::Diff(plus, minus));
                        let old_lines: Vec<&str> =
                            d.old_text.as_deref().unwrap_or_default().lines().collect();
                        let new_lines: Vec<&str> = d.new_text.lines().collect();
                        let offset = old_lines
                            .iter()
                            .zip(&new_lines)
                            .take_while(|(a, b)| a == b)
                            .count();
                        let mut preview_lines = Vec::new();
                        for line in old_lines.iter().skip(offset).take(3) {
                            preview_lines.push(format!("− {line}"));
                        }
                        for line in new_lines.iter().skip(offset).take(5) {
                            preview_lines.push(format!("+ {line}"));
                        }
                        if !preview_lines.is_empty() {
                            r.preview = Some(preview_lines.join("\n"));
                        }
                        if let Some(c) = allow(ChoiceKind::AllowOnce) {
                            choices.push(Choice {
                                label: "Aprovar".into(),
                                hint: None,
                                role: Tone::Primary,
                                key: "⏎".into(),
                                act: Act::Permit(s.clone(), c, rid),
                            });
                        }
                        choices.push(Choice {
                            label: "Ver alterações".into(),
                            hint: None,
                            role: Tone::Plain,
                            key: "V".into(),
                            act: Act::Open(s.clone()),
                        });
                    } else {
                        r.kind = Kind::Access;
                        r.title = spans(&format!("{who} quer executar `{}`", request.title));
                        if let Some(c) = allow(ChoiceKind::AllowOnce) {
                            choices.push(Choice {
                                label: "Permitir uma vez".into(),
                                hint: None,
                                role: Tone::Primary,
                                key: "⏎".into(),
                                act: Act::Permit(s.clone(), c, rid),
                            });
                        }
                        if let Some(c) = allow(ChoiceKind::AllowAlways) {
                            choices.push(Choice {
                                label: format!("Sempre para {who}"),
                                hint: None,
                                role: Tone::Plain,
                                key: String::new(),
                                act: Act::Permit(s.clone(), c, rid),
                            });
                        }
                    }
                    if let Some(c) = deny {
                        choices.push(Choice {
                            label: "Negar".into(),
                            hint: None,
                            role: Tone::Quiet,
                            key: String::new(),
                            act: Act::Permit(s.clone(), c, rid),
                        });
                    }
                    r.choices = choices;
                }
                Some(ChatItem::Question { request, .. }) => {
                    r.kind = Kind::Question;
                    r.title = spans(&request.message);
                    let qid = request.id;
                    let field = request.fields.iter().find_map(|f| match &f.kind {
                        FieldKind::SingleChoice(options)
                            if f.required || request.fields.len() == 1 =>
                        {
                            Some((f, options))
                        }
                        _ => None,
                    });
                    if let Some((f, options)) = field {
                        for (i, o) in options.iter().take(3).enumerate() {
                            r.choices.push(Choice {
                                label: o.label.clone(),
                                hint: None,
                                role: if i == 0 { Tone::Primary } else { Tone::Plain },
                                key: (i + 1).to_string(),
                                act: Act::Pick(
                                    s.clone(),
                                    qid,
                                    f.key.clone(),
                                    o.value.clone(),
                                    o.label.clone(),
                                ),
                            });
                        }
                    }
                    r.choices.push(Choice {
                        label: "Responder…".into(),
                        hint: None,
                        role: Tone::Quiet,
                        key: String::new(),
                        act: Act::Open(s.clone()),
                    });
                    r.choices.push(Choice {
                        label: "Negar".into(),
                        hint: None,
                        role: Tone::Quiet,
                        key: String::new(),
                        act: Act::Decline(s.clone(), qid),
                    });
                }
                _ => continue,
            }
            out.push(r);
        }
        out.sort_by_key(|r| r.age_ms);
        out
    }

    /// Runs one choice of a request card.
    pub(super) fn resolve(&mut self, act: &Act, cx: &mut Context<Self>) {
        match act.clone() {
            Act::Approve(id) => self.approve(id, cx),
            Act::OverrideBudget(id) => self.override_budget(id, cx),
            Act::OpenSettings(bot) => {
                self.focus = bot;
                self.go(super::Page::Settings, cx);
            }
            Act::Deny(id) => {
                if self
                    .jobs
                    .iter()
                    .any(|j| j.id == id && j.budget_pause.is_some())
                {
                    self.cancel(id, cx);
                } else {
                    self.respond_review(id, false, cx);
                }
            }
            Act::Open(s) => cx.emit(BotEvent::Inspect(s)),
            Act::Permit(s, choice, id) => {
                s.update(cx, |s, cx| {
                    s.answer(id, &choice, cx);
                });
            }
            Act::Pick(s, id, key, value, label) => {
                let mut map = serde_json::Map::new();
                map.insert(key, serde_json::Value::String(value));
                s.update(cx, |s, cx| {
                    s.answer_question(id, QuestionAnswer::Accept(map), label, cx);
                });
            }
            Act::Decline(s, id) => {
                s.update(cx, |s, cx| {
                    s.answer_question(id, QuestionAnswer::Decline, "Declined".into(), cx);
                });
            }
        }
        cx.notify();
    }

    /// The card of one request. `top` gives it the brasa border and key hints (only the first
    /// card of a screen is the one the keys answer); `small` is the compact form of the overview.
    pub(super) fn request_card(
        &self,
        r: &Request,
        top: bool,
        small: bool,
        big: bool,
        cx: &Context<Self>,
    ) -> Div {
        let mono = fonts::chat_code_family(cx);
        let rich = |spans: &[Span], size: f32, weight: FontWeight, color: Hsla| {
            h_flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(4.))
                .children(spans.iter().map(|s| {
                    match s {
                        Span::Text(t) => div()
                            .text_size(fonts::ui(cx, size))
                            .font_weight(weight)
                            .text_color(color)
                            .child(t.clone())
                            .into_any_element(),
                        Span::Code(t) => div()
                            .font_family(mono.clone())
                            .text_size(fonts::ui(cx, size * 0.92))
                            .font_weight(weight)
                            .text_color(a::tinta(cx))
                            .bg(a::vidro(cx))
                            .rounded(px(4.))
                            .px(px(5.))
                            .py(px(1.))
                            .child(t.clone())
                            .into_any_element(),
                    }
                }))
        };
        let face = match &r.face {
            Some(f) => img(f.clone()).size(px(20.)).flex_none().into_any_element(),
            None => div().into_any_element(),
        };
        let head = h_flex()
            .gap(px(8.))
            .items_center()
            .text_size(fonts::ui(cx, 12.))
            .text_color(a::nevoa_2(cx))
            .child(face)
            .child(
                div()
                    .text_color(a::tinta(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(r.who.clone()),
            )
            .child(
                div()
                    .h(px(18.))
                    .px(px(6.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .bg(a::brasa(cx).opacity(0.14))
                    .text_color(a::brasa_text(cx))
                    .text_size(fonts::ui(cx, 11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(r.kind.label()),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(format!("· {}", r.ctx)),
            )
            .child(div().flex_none().child(r.time()));
        let mut card = v_flex()
            .relative()
            .rounded(px(12.))
            .when(small, |c| c.px(px(14.)).py(px(12.)))
            .when(!small, |c| {
                c.px(px(if big { 24. } else { 16. }))
                    .py(px(if big { 22. } else { 14. }))
            })
            .bg(a::noite_2(cx))
            .border_1()
            .border_color(if top {
                a::brasa(cx).opacity(0.45)
            } else {
                a::borda_forte(cx)
            })
            .child(head)
            .child(
                div()
                    .mt(px(if small { 8. } else { 10. }))
                    .when(!small, |d| d.mb(px(4.)))
                    .child(rich(
                        &r.title,
                        if small {
                            13.
                        } else if big {
                            17.
                        } else {
                            14.
                        },
                        FontWeight::SEMIBOLD,
                        a::tinta(cx),
                    )),
            );
        if !small && !r.detail.is_empty() {
            card = card.child(rich(&r.detail, 12., FontWeight::NORMAL, a::nevoa(cx)));
        }
        if !small && let Some(preview) = &r.preview {
            card = card.child(
                div()
                    .mt(px(8.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(a::noite(cx))
                    .border_1()
                    .border_color(a::borda(cx))
                    .font_family(mono.clone())
                    .text_size(fonts::ui(cx, 11.))
                    .line_height(relative(1.45))
                    .text_color(a::tinta_2(cx))
                    .child(preview.clone()),
            );
        }
        if !small && let Some(handoff) = &r.handoff_preview {
            card = card.child(
                v_flex()
                    .mt(px(8.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(a::vidro(cx))
                    .border_1()
                    .border_color(a::borda(cx))
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(a::nevoa(cx))
                            .child("O que o próximo bot vai receber"),
                    )
                    .child(
                        div()
                            .text_size(fonts::ui(cx, 11.5))
                            .line_height(relative(1.45))
                            .text_color(a::tinta_2(cx))
                            .child(handoff.clone()),
                    ),
            );
        }
        if !small && !r.meta.is_empty() {
            card = card.child(
                h_flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .mt(px(10.))
                    .children(r.meta.iter().map(|m| self.meta_chip(m, cx))),
            );
        }
        let job = r.job;
        card = card.child(
            h_flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .mt(px(if small { 10. } else { 12. }))
                .children(r.choices.iter().enumerate().map(|(i, c)| {
                    let act = c.act.clone();
                    self.choice_button((job, i), c, top, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.resolve(&act, cx)))
                })),
        );
        if !small && let Some(why) = &r.why {
            card = card.child(
                h_flex()
                    .mt(px(10.))
                    .gap(px(6.))
                    .items_center()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(a::nevoa_2(cx))
                    .child(
                        Icon::new(Lucide::BookOpen)
                            .size(px(13.))
                            .text_color(a::nevoa_2(cx)),
                    )
                    .child(why.clone()),
            );
        }
        card
    }

    fn meta_chip(&self, m: &Meta, cx: &App) -> Div {
        let chip = h_flex()
            .h(px(20.))
            .px(px(7.))
            .gap(px(5.))
            .items_center()
            .rounded(px(6.))
            .bg(a::vidro(cx))
            .text_size(fonts::ui(cx, 11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(a::nevoa(cx));
        let icon = |i: Lucide, color: Hsla| Icon::new(i).size(px(12.)).text_color(color);
        match m {
            Meta::Files(n) => chip
                .child(icon(Lucide::FileCode, a::nevoa_2(cx)))
                .child(format!(
                    "{n} {}",
                    if *n == 1 { "arquivo" } else { "arquivos" }
                )),
            Meta::Diff(p, l) => chip
                .child(div().text_color(a::ok(cx)).child(format!("+{p}")))
                .child(div().text_color(a::erro(cx)).child(format!("−{l}"))),
            Meta::Check(t) => chip.child(icon(Lucide::Check, a::ok(cx))).child(t.clone()),
            Meta::Branch(t) => chip
                .child(icon(Lucide::GitBranch, a::nevoa_2(cx)))
                .child(t.clone()),
            Meta::Origin(t) => chip
                .child(icon(Lucide::CornerDownRight, a::nevoa_2(cx)))
                .child(t.clone()),
            Meta::Cost(t) => chip
                .child(icon(Lucide::Coins, a::nevoa_2(cx)))
                .child(t.clone()),
            Meta::Mcp(n) => chip
                .child(icon(Lucide::ShieldOff, a::nevoa_2(cx)))
                .child(format!("{n} MCP bloq.")),
        }
    }

    fn choice_button(&self, id: (u64, usize), c: &Choice, top: bool, cx: &App) -> Stateful<Div> {
        let boreal = a::boreal(cx);
        let mut lighter = boreal;
        lighter.l = (lighter.l + 0.05).min(1.);
        let hover_plain = a::vidro_forte(cx);
        let hover_quiet = a::vidro(cx);
        let ink = a::tinta(cx);
        let primary = c.role == Tone::Primary && top;
        let quiet = c.role == Tone::Quiet;
        let kbd_on = top && !c.key.is_empty() && !quiet;
        let mut b = h_flex()
            .id(("choice", (id.0 as usize) << 8 | id.1))
            .role(Role::Button)
            .cursor_pointer()
            .h(px(28.))
            .flex_none()
            .items_center()
            .gap(px(7.))
            .rounded(px(8.))
            .text_size(fonts::ui(cx, 12.))
            .font_weight(FontWeight::MEDIUM)
            .when(!kbd_on, |b| b.px(px(if quiet { 8. } else { 10. })))
            .when(kbd_on, |b| b.pl(px(5.)).pr(px(10.)));
        b = if quiet {
            b.text_color(a::nevoa_2(cx))
                .hover(move |s| s.bg(hover_quiet).text_color(ink))
        } else if primary {
            b.bg(boreal)
                .text_color(a::on_boreal(cx))
                .hover(move |s| s.bg(lighter))
        } else {
            b.bg(a::vidro(cx))
                .border_1()
                .border_color(a::borda_forte(cx))
                .text_color(a::tinta(cx))
                .hover(move |s| s.bg(hover_plain))
        };
        if kbd_on {
            let on = if primary {
                a::on_boreal(cx).opacity(0.16)
            } else {
                a::vidro(cx)
            };
            b = b.child(
                div()
                    .min_w(px(18.))
                    .h(px(18.))
                    .px(px(4.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(on)
                    .when(!primary, |d| {
                        d.border_1()
                            .border_color(a::borda_forte(cx))
                            .text_color(a::nevoa(cx))
                    })
                    .text_size(fonts::ui(cx, 11.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(if c.key == "⏎" {
                        Icon::new(Lucide::CornerDownLeft)
                            .size(px(12.))
                            .into_any_element()
                    } else {
                        c.key.clone().into_any_element()
                    }),
            );
        }
        b = b.child(c.label.clone());
        if let Some(h) = c.hint
            && !primary
        {
            b = b.child(
                div()
                    .text_size(fonts::ui(cx, 11.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(a::nevoa_2(cx))
                    .child(format!("· {h}")),
            );
        }
        b
    }
}

/// A button of the prototype's `.btn`: optional icon before and after the label; `small` is
/// `.btn.sm` (26 px), else 28 px; `primary` is the blue one.
pub(super) fn push_button(
    id: impl Into<ElementId>,
    lead: Option<Lucide>,
    label: &'static str,
    trail: Option<Lucide>,
    primary: bool,
    small: bool,
    cx: &App,
) -> Stateful<Div> {
    let boreal = a::boreal(cx);
    let mut lighter = boreal;
    lighter.l = (lighter.l + 0.05).min(1.);
    let hover = a::vidro_forte(cx);
    let icon = |i: Lucide| Icon::new(i).size(px(if small { 13. } else { 14. }));
    h_flex()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .h(px(if small { 26. } else { 28. }))
        .px(px(if small { 9. } else { 11. }))
        .gap(px(6.))
        .items_center()
        .justify_center()
        .rounded(px(if small { 7. } else { 8. }))
        .text_size(fonts::ui(cx, if small { 12. } else { 13. }))
        .font_weight(FontWeight::MEDIUM)
        .when(primary, |b| {
            b.bg(boreal)
                .text_color(a::on_boreal(cx))
                .hover(move |s| s.bg(lighter))
        })
        .when(!primary, |b| {
            b.bg(a::vidro(cx))
                .border_1()
                .border_color(a::borda_forte(cx))
                .text_color(a::tinta(cx))
                .hover(move |s| s.bg(hover))
        })
        .children(lead.map(icon))
        .child(label)
        .children(trail.map(icon))
}

#[cfg(test)]
mod tests {
    use super::{Span, line_counts, spans};

    #[test]
    fn code_spans_split_on_backticks() {
        let s = spans("Enviar `wai/fix` agora");
        assert_eq!(s.len(), 3);
        assert!(matches!(&s[1], Span::Code(c) if c == "wai/fix"));
    }

    #[test]
    fn line_counts_ignore_unchanged_lines() {
        assert_eq!(line_counts(Some("a\nb"), "a\nc\nd"), (2, 1));
        assert_eq!(line_counts(None, "x"), (1, 0));
    }
}
