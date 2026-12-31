//! 16 · Ferramentas (`#ferramentas`): GitHub, webhook, MCP servers, skills, permissions.
use super::Bots;
use super::botpage::BotTab;
use super::i18n;
use gpui_kit::*;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    time::Instant,
};

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Access {
    pub disabled: BTreeSet<String>,
    pub skills: Vec<Skill>,
    pub notify_done: bool,
    pub notify_failed: bool,
    pub skip_late: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Skill {
    pub name: String,
    pub instructions: String,
    pub enabled: bool,
}

#[derive(Default)]
pub(super) struct Tools {
    polls: HashMap<usize, VecDeque<bool>>,
    last: Option<Instant>,
    quota: Option<(u64, u64)>,
    checking: bool,
    failed: bool,
    changed: Option<(usize, Instant)>,
    tick: Option<Task<()>>,
}
impl Tools {
    pub(super) fn poll_started(&mut self) {
        self.last = Some(Instant::now());
    }
    pub(super) fn poll_finished(&mut self, bot: usize, success: bool) {
        let polls = self.polls.entry(bot).or_default();
        polls.push_front(success);
        polls.truncate(96);
    }
    pub(super) fn remove_bot(&mut self, index: usize) {
        self.polls = std::mem::take(&mut self.polls)
            .into_iter()
            .filter_map(|(b, v)| {
                if b == index {
                    None
                } else {
                    Some((if b > index { b - 1 } else { b }, v))
                }
            })
            .collect();
        self.changed = match self.changed {
            Some((b, _)) if b == index => None,
            Some((b, t)) if b > index => Some((b - 1, t)),
            other => other,
        };
    }
}
impl Bots {
    pub(crate) fn allows_server(&self, job: u64, name: &str) -> bool {
        self.jobs.iter().find(|j| j.id == job).is_some_and(|j| {
            !self.store.bots[j.bot]
                .current
                .profile
                .access
                .disabled
                .contains(name)
        })
    }
}
use super::autoui::{self as ui, Kind, Tone};
use super::botpage::budget_ring;
use super::routines::{self, OnceSpec, When};
use super::{BotEvent, Page, motion};
use crate::{appearance::fonts, aurora as a};
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use std::time::Duration;

impl Bots {
    fn github_quota(&mut self, cx: &mut Context<Self>) {
        if self.tools.checking {
            return;
        }
        self.tools.checking = true;
        let project = self.project.clone();
        let bot = self.focus;
        cx.spawn(async move |this, cx| {
            let root = project.clone();
            let quota = cx
                .background_executor()
                .spawn(async move {
                    let json =
                        routines::gh(&root, &["api", "rate_limit", "--jq", ".resources.core"])
                            .ok()?;
                    let core: serde_json::Value = serde_json::from_str(&json).ok()?;
                    Some((core["remaining"].as_u64()?, core["limit"].as_u64()?))
                })
                .await;
            this.update(cx, |this, cx| {
                if this.project != project {
                    return;
                }
                this.tools.checking = false;
                this.tools.failed = quota.is_none();
                this.tools.quota = quota;
                this.tools.poll_finished(bot, quota.is_some());
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn add_skill(&self, cx: &mut Context<Self>) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            directories: false,
            files: true,
            multiple: false,
            prompt: Some("Escolher habilidade .md".into()),
        });
        let project = self.project.clone();
        let bot = self.focus;
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut files))) = dialog.await else {
                return;
            };
            let Some(path) = files.pop() else { return };
            let skill = cx
                .background_executor()
                .spawn(async move {
                    let instructions = super::exchange::read_markdown(&path)?;
                    let mut name = path.file_stem()?.to_string_lossy().into_owned();
                    if name == "SKILL" {
                        name = path.parent()?.file_name()?.to_string_lossy().into_owned();
                    }
                    Some(Skill {
                        name,
                        instructions,
                        enabled: false,
                    })
                })
                .await;
            this.update(cx, |this, cx| {
                if this.project != project || this.focus != bot {
                    return;
                }
                let Some(skill) = skill else {
                    return this.warn("Escolha uma habilidade em Markdown de até 1 MB.", cx);
                };
                let bot = &mut this.store.bots[bot];
                let mut p = bot.current.profile.clone();
                if p.access.skills.iter().any(|s| s.name == skill.name) {
                    return this.warn("Já existe uma habilidade com esse nome.", cx);
                }
                p.access.skills.push(skill);
                bot.revise(p);
                this.changed(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn tools_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(bot) = self.store.bots.get(self.focus) else {
            return div().into_any_element();
        };
        let profile = &bot.current.profile;
        let polling = self.store.routines.iter().any(|r| {
            r.bot == self.focus
                && r.on()
                && matches!(
                    r.when(),
                    When::Event(_) | When::Once(OnceSpec { pr: Some(_), .. })
                )
        });
        let now_ms = chrono::Utc::now().timestamp_millis();
        let grace_mins = bot
            .webhook_grace
            .as_ref()
            .and_then(|(_, until)| grace_minutes(*until, now_ms));
        if (polling || grace_mins.is_some()) && self.tools.tick.is_none() {
            let wait = Duration::from_secs(if polling { 1 } else { 15 });
            self.tools.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update(cx, |this, cx| {
                    this.tools.tick = None;
                    if this.page == Page::Tools {
                        cx.notify();
                    }
                })
                .ok();
            }));
        }
        let bot_ix = self.focus;
        let hook_url = self.webhook_url(&profile.handle);
        let hook_secret = bot.webhook_secret.clone();
        let port_label = self.webhook_port.map_or_else(
            || i18n::t(self.language, i18n::PORT_OFFLINE).to_owned(),
            |p| match self.language {
                wai_settings::UiLanguage::Portuguese => format!("127.0.0.1:{p} ativo"),
                wai_settings::UiLanguage::English => format!("127.0.0.1:{p} active"),
            },
        );
        let deliveries: Vec<super::webhook::WebhookDelivery> = self
            .webhook_log
            .iter()
            .filter(|d| d.handle == profile.handle)
            .take(6)
            .cloned()
            .collect();
        let hook_line = |id: &'static str,
                         label: String,
                         button: Stateful<Div>,
                         extra: Option<Stateful<Div>>| {
            h_flex()
                .id(id)
                .mt(px(8.))
                .pl(px(12.))
                .pr(px(5.))
                .py(px(5.))
                .gap(px(8.))
                .rounded(px(10.))
                .border_1()
                .border_color(a::borda(cx))
                .bg(a::noite(cx))
                .font_family(fonts::chat_code_family(cx))
                .text_size(fonts::ui(cx, 12.))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when_some(extra, |d, b| d.child(b))
                .child(button)
        };
        let copy_url = hook_url.clone();
        let copy_secret = hook_secret.clone();
        let webhook = card(cx)
            .child(
                header(Icon::Webhook, "Webhook", cx)
                    .child(detail("para scripts e outras ferramentas", cx)),
            )
            .child(hook_line(
                "hook-url-row",
                hook_url,
                ui::btn("copy-hook", Some(Icon::Copy), "Copiar", Kind::Plain, true, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_url.clone()));
                        this.warn(
                            "Endereço copiado. Envie um POST com o segredo no cabeçalho X-Wai-Secret.",
                            cx,
                        );
                    })),
                None,
            ))
            .child(hook_line(
                "hook-secret-row",
                "segredo ••••••••••••".into(),
                ui::btn("renew-hook", Some(Icon::RefreshCw), "Renovar", Kind::Ghost, true, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(b) = this.store.bots.get_mut(bot_ix) {
                            b.rotate_webhook_secret(chrono::Utc::now().timestamp_millis());
                            this.changed(cx);
                            this.warn(
                                "Segredo renovado. O antigo para de valer em 10 minutos.",
                                cx,
                            );
                        }
                    })),
                Some(
                    ui::btn("copy-secret", Some(Icon::Copy), "Copiar", Kind::Ghost, true, cx)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_secret.clone()));
                            this.warn("Segredo do webhook copiado.", cx);
                        })),
                ),
            ))
            .child(ui::hint(
                "Só neste Mac (127.0.0.1). O segredo fica salvo só no estado local do wai, fora da pasta do projeto.",
                cx,
            ))
            .child(
                h_flex()
                    .mt(px(8.))
                    .gap(px(6.))
                    .flex_wrap()
                    .child(ui::chip(
                        port_label,
                        None,
                        if self.webhook_port.is_some() {
                            Tone::Ok
                        } else {
                            Tone::Err
                        },
                        cx,
                    ))
                    .when_some(grace_mins, |r, mins| {
                        r.child(ui::chip(
                            format!("Segredo antigo válido: {mins} min"),
                            None,
                            Tone::Info,
                            cx,
                        ))
                    }),
            )
            .child(
                h_flex()
                    .mt(px(10.))
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        ui::btn(
                            "hook-automation",
                            Some(Icon::Webhook),
                            "Nova automação de webhook",
                            Kind::Plain,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.open_webhook_editor(w, cx))),
                    )
                    .child(
                        ui::btn(
                            "hook-test",
                            Some(Icon::Play),
                            i18n::t(self.language, i18n::SEND_TEST),
                            Kind::Ghost,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.test_webhook(bot_ix, cx))),
                    ),
            )
            .when(!deliveries.is_empty(), |card| {
                let rows = deliveries.into_iter().enumerate().map(|(i, d)| {
                    let stamp = chrono::DateTime::from_timestamp_millis(d.time)
                        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
                        .unwrap_or_default();
                    let ok = (200..300).contains(&d.status);
                    h_flex()
                        .id(("hook-delivery", i))
                        .gap(px(8.))
                        .py(px(5.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .bg(a::noite(cx))
                        .items_center()
                        .text_size(fonts::ui(cx, 11.5))
                        .child(
                            div()
                                .font_family(fonts::chat_code_family(cx))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if ok { a::ok(cx) } else { a::brasa_text(cx) })
                                .child(d.status.to_string()),
                        )
                        .child(div().text_color(ui::tx3(cx)).child(stamp))
                        .when(d.test, |r| r.child(ui::chip(i18n::t(self.language, i18n::TEST_CHIP), None, Tone::Ghost, cx)))
                        .when_some(d.topic, |r, topic| {
                            r.child(
                                div()
                                    .max_w(px(160.))
                                    .min_w_0()
                                    .truncate()
                                    .font_family(fonts::chat_code_family(cx))
                                    .text_color(ui::tx2(cx))
                                    .child(topic),
                            )
                        })
                        .child(div().flex_1().min_w_0().truncate().text_color(ui::tx2(cx)).child(d.detail))
                        .child(div().text_color(ui::tx3(cx)).child(format!("{}ms", d.latency_ms)))
                });
                card.child(
                    v_flex()
                        .mt(px(12.))
                        .gap(px(4.))
                        .pt(px(10.))
                        .border_t_1()
                        .border_color(a::borda(cx))
                        .child(detail(i18n::t(self.language, i18n::LATEST_DELIVERIES), cx))
                        .children(rows),
                )
            });
        let connectors = card(cx)
            .child(header(Icon::Plug, "Conectores", cx).child(detail("via MCP", cx)))
            .children(
                [
                    ("S", "Slack", "responder e acompanhar canais"),
                    ("L", "Linear", "atribuições, menções e mudanças"),
                    ("G", "Google", "Gmail e Agenda, com o seu app"),
                ]
                .map(|(letter, name, desc)| {
                    line(cx)
                        .child(tile(cx).child(letter))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(4.))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                                .child(detail(format!("· {desc}"), cx).truncate()),
                        )
                        .child(ui::chip("Em breve", None, Tone::Ghost, cx))
                }),
            )
            .child(ui::hint(
                "Cada conector vai dizer quem pode fazer pedidos ao bot. Os demais falam com você.",
                cx,
            ));
        let left = v_flex()
            .gap(px(14.))
            .min_w_0()
            .child(self.github(polling, cx))
            .child(webhook)
            .child(connectors);
        let mut servers: Vec<_> = self
            .registry
            .read(cx)
            .mcp_servers()
            .into_iter()
            .map(|s| s.name)
            .collect();
        if crate::browser::BUILT {
            servers.push("browser".into());
        }
        servers.sort();
        servers.dedup();
        let mcp = card(cx)
            .child(
                header(Icon::Server, "Servidores MCP", cx).child(
                    ui::btn(
                        "mcp-add",
                        Some(Icon::Plus),
                        "Adicionar",
                        Kind::Ghost,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(BotEvent::Extensions))),
                ),
            )
            .when(servers.is_empty(), |v| {
                v.child(ui::hint(
                    "Nenhum servidor disponível. Adicione extensões com servidores MCP ao wai.",
                    cx,
                ))
            })
            .children(servers.into_iter().enumerate().map(|(i, name)| {
                let enabled = !profile.access.disabled.contains(&name);
                let browser = name == "browser";
                let title = if browser {
                    "playwright".to_owned()
                } else {
                    name.clone()
                };
                let desc = if browser {
                    "Navegador do wai"
                } else {
                    "Extensão do wai · novas tarefas"
                };
                tool_line(
                    if browser { Icon::Globe } else { Icon::Server },
                    title,
                    desc,
                    cx,
                )
                .child(self.tool_switch(i, enabled, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let bot = &mut this.store.bots[this.focus];
                        let mut p = bot.current.profile.clone();
                        if enabled {
                            p.access.disabled.insert(name.clone());
                        } else {
                            p.access.disabled.remove(&name);
                        }
                        bot.revise(p);
                        this.tools.changed = Some((i, Instant::now()));
                        this.changed(cx);
                    },
                )))
            }));
        let skills=card(cx).child(header(Icon::WandSparkles,"Habilidades",cx).child(ui::btn("skill-add",Some(Icon::Plus),"Adicionar",Kind::Ghost,true,cx)
            .on_click(cx.listener(|this,_,_,cx|this.add_skill(cx)))))
            .when(profile.access.skills.is_empty(),|v|v.child(ui::hint("Adicione instruções em Markdown. Quando ativas, elas acompanham os pedidos enviados ao agente.",cx)))
            .children(profile.access.skills.iter().enumerate().map(|(i,skill)|{
                tool_line(Icon::ListChecks,skill.name.clone(),"Instruções anexadas às novas tarefas quando ativa",cx)
                    .child(self.tool_switch(i+10_000,skill.enabled,cx).on_click(cx.listener(move|this,_,_,cx|{
                        let bot=&mut this.store.bots[this.focus];
                        let mut p=bot.current.profile.clone();
                        p.access.skills[i].enabled^=true;
                        bot.revise(p);
                        this.tools.changed=Some((i+10_000,Instant::now()));
                        this.changed(cx);
                    })))
            }));
        let perms = card(cx)
            .child(
                header(Icon::ShieldCheck, "Permissões", cx).child(
                    ui::btn(
                        "tool-settings",
                        None,
                        "Mudar em Ajustes",
                        Kind::Ghost,
                        true,
                        cx,
                    )
                    .child(ui::glyph(Icon::ArrowRight, 13., ui::tx3(cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx))),
                ),
            )
            .child(i18n::autonomy_label(self.language, profile.autonomy))
            .child(detail("Orientações para o agente", cx).mt(px(12.)))
            .child(ui::hint(profile.autonomy.directive(), cx))
            .child(h_flex().flex_wrap().mt(px(10.)).gap(px(6.)).children(
                ["git push origin main", "gh pr merge"].map(|cmd| {
                    ui::chip(cmd, Some(Icon::X), Tone::Err, cx)
                        .font_family(fonts::chat_code_family(cx))
                }),
            ))
            .child(ui::hint(
                "As permissões efetivas também dependem do agente conectado.",
                cx,
            ));
        let right = v_flex()
            .gap(px(14.))
            .min_w_0()
            .child(mcp)
            .child(skills)
            .child(perms);
        let body = columns("tools-page", left, right, 0.528, window, cx);
        self.bot_frame(BotTab::Tools, body, window, cx)
    }

    fn tool_switch(&self, i: usize, on: bool, cx: &App) -> Stateful<Div> {
        let slide = self
            .tools
            .changed
            .is_some_and(|(key, t)| key == i && t.elapsed() < Duration::from_millis(200));
        ui::toggle(("tool-enable", i), i as u64, on, slide, cx)
    }

    fn github(&self, polling: bool, cx: &Context<Self>) -> Div {
        let state = &self.tools;
        let polls = state.polls.get(&self.focus);
        let secs = state
            .last
            .map_or(60, |t| 60 - t.elapsed().as_secs().min(60));
        let progress = if polling { 1. - secs as f32 / 60. } else { 0. };
        let label = if polling {
            format!("Próxima consulta em {secs} s · gatilhos de evento")
        } else {
            "Nenhum evento do GitHub em observação.".into()
        };
        let status = if state.failed || polls.and_then(|p| p.front()) == Some(&false) {
            ui::chip("gh indisponível", Some(Icon::X), Tone::Err, cx)
        } else if state.quota.is_some() || polls.is_some() {
            ui::chip("gh conectado", Some(Icon::Check), Tone::Ok, cx)
        } else {
            ui::chip("Não verificado", None, Tone::Ghost, cx)
        };
        let check = ui::btn(
            "check-gh",
            Some(if state.checking {
                Icon::LoaderCircle
            } else {
                Icon::RefreshCw
            }),
            if state.checking {
                "Consultando…"
            } else {
                "Verificar agora"
            },
            Kind::Plain,
            true,
            cx,
        )
        .when(state.checking, |v| v.opacity(0.55).cursor_default())
        .when(!state.checking, |v| {
            v.on_click(cx.listener(|this, _, _, cx| this.github_quota(cx)))
        });
        let logo = div()
            .relative()
            .size(px(46.))
            .flex_none()
            .child(budget_ring(progress, 46., 2.5, cx))
            .child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .child(ui::glyph(Icon::Github, 20., a::tinta(cx))),
            );
        let graph = h_flex()
            .items_end()
            .gap(px(1.))
            .h(px(44.))
            .mt(px(16.))
            .mb(px(4.))
            .border_b_1()
            .border_color(a::borda(cx))
            .children((0..96).rev().map(|i| {
                let sample = polls.and_then(|p| p.get(i));
                let (h, color) = match sample {
                    None => (5., a::vidro_forte(cx)),
                    Some(true) => (9., a::tinta_2(cx)),
                    Some(false) => (30., a::erro(cx)),
                };
                div().flex_1().h(px(h)).rounded_t(px(1.)).bg(color)
            }));
        let (remaining, total) = state.quota.unwrap_or_default();
        let quota = if total > 0 {
            format!("{remaining} de {total}")
        } else {
            "Verifique a conexão".into()
        };
        let entry = |label: &'static str, child: Div| {
            h_flex()
                .items_start()
                .gap(px(14.))
                .mt(px(9.))
                .text_size(fonts::ui(cx, 12.))
                .child(detail(label, cx).w(px(150.)))
                .child(child)
        };
        let project = self
            .project
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        card(cx)
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(logo)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap(px(7.))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(fonts::ui(cx, 14.))
                                            .child("GitHub"),
                                    )
                                    .child(status),
                            )
                            .child(detail(label, cx).mt(px(3.))),
                    )
                    .child(check),
            )
            .child(graph)
            .child(
                h_flex()
                    .justify_between()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(ui::tx4(cx))
                    .child("Últimas consultas")
                    .child("agora"),
            )
            .child(entry("Conta", div().child("sua conta do gh neste Mac")).mt(px(14.)))
            .child(entry("Projeto", ui::chip(project, None, Tone::Plain, cx)))
            .child(entry(
                "Cota da hora",
                v_flex().flex_1().child(quota).child(
                    div()
                        .mt(px(6.))
                        .max_w(px(220.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(a::vidro_forte(cx))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(ui::tx2(cx))
                                .w(relative(remaining as f32 / total.max(1) as f32)),
                        ),
                ),
            ))
    }
}

pub(super) fn columns(
    id: &'static str,
    left: Div,
    right: Div,
    ratio: f32,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let narrow = window.viewport_size().width < px(1190.);
    let grid = if narrow {
        v_flex().child(left).child(right)
    } else {
        h_flex()
            .items_start()
            .child(left.flex_1().flex_grow(ratio))
            .child(right.flex_1().flex_grow(1. - ratio))
    };
    v_flex()
        .id(id)
        .flex_1()
        .min_h_0()
        .px(px(28.))
        .pt(px(22.))
        .pb(px(40.))
        .overflow_y_scroll()
        .child(motion::rise(
            ("tool-columns", id.len()),
            0,
            grid.flex_none().gap(px(14.)).text_size(fonts::ui(cx, 13.)),
        ))
        .into_any_element()
}
pub(super) fn card(cx: &App) -> Div {
    v_flex()
        .flex_none()
        .rounded(px(12.))
        .border_1()
        .border_color(a::borda(cx))
        .bg(a::noite(cx))
        .p(px(16.))
}
fn header(icon: Icon, label: &'static str, cx: &App) -> Div {
    h_flex()
        .gap(px(8.))
        .mb(px(10.))
        .text_size(fonts::ui(cx, 13.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(ui::glyph(icon, 14., a::tinta(cx)))
        .child(div().flex_1().child(label))
}
pub(super) fn detail(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(fonts::ui(cx, 12.))
        .text_color(ui::tx3(cx))
        .font_weight(FontWeight::NORMAL)
        .child(text.into())
}
pub(super) fn tile(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .size(px(28.))
        .rounded(px(8.))
        .bg(a::vidro(cx))
        .justify_center()
        .text_color(ui::tx2(cx))
}
fn line(cx: &App) -> Div {
    h_flex()
        .gap(px(12.))
        .py(px(10.))
        .border_b_1()
        .border_color(a::borda(cx))
        .text_size(fonts::ui(cx, 12.))
}
fn tool_line(icon: Icon, title: String, desc: &'static str, cx: &App) -> Div {
    line(cx)
        .child(tile(cx).child(ui::glyph(icon, 15., ui::tx2(cx))))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_family(fonts::chat_code_family(cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(detail(desc, cx).mt(px(2.)).text_size(fonts::ui(cx, 11.))),
        )
}

pub(super) fn grace_minutes(until_ms: i64, now_ms: i64) -> Option<i64> {
    if until_ms <= now_ms {
        return None;
    }
    Some(until_ms.saturating_sub(now_ms).saturating_add(59_999) / 60_000)
}

#[cfg(test)]
mod tests {
    use super::grace_minutes;

    #[test]
    fn grace_minutes_handles_expiry_rounding_and_overflow() {
        assert_eq!(grace_minutes(1000, 1000), None);
        assert_eq!(grace_minutes(999, 1000), None);
        assert_eq!(grace_minutes(1001, 1000), Some(1));
        assert_eq!(grace_minutes(61_000, 1000), Some(1));
        assert_eq!(grace_minutes(61_001, 1000), Some(2));
        assert!(grace_minutes(i64::MAX, i64::MIN).is_some());
        assert!(grace_minutes(i64::MAX, 0).is_some());
    }
}
