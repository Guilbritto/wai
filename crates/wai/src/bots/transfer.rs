//! Export only the selected parts. A dropped package is previewed before it is imported.
use super::autoui::{self as ui, Kind, Tone};
use super::avatar::{Mood, with_seal};
use super::botpage::serif;
use super::exchange::Preview;
use super::tools::{card, detail, tile};
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};
use gpui_kit::assets::IconName as Icon;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(super) struct Transfer {
    pub identity: bool,
    pub memory: bool,
    pub skills: bool,
    pub automations: bool,
    pub markdown: bool,
    pub preview: Option<Preview>,
    pub imported: Option<usize>,
    pub request: u64,
}
impl Default for Transfer {
    fn default() -> Self {
        Self {
            identity: true,
            memory: false,
            skills: false,
            automations: false,
            markdown: false,
            preview: None,
            imported: None,
            request: 0,
        }
    }
}

fn shell(cx: &App) -> Div {
    card(cx).min_w_0().p(px(18.)).pb(px(16.))
}
fn title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(serif(cx))
        .text_size(fonts::ui(cx, 30.))
        .line_height(relative(1.1))
        .child(text.into())
}
fn subtitle(text: &'static str, cx: &App) -> Div {
    div()
        .text_color(ui::tx2(cx))
        .mt(px(6.))
        .text_size(fonts::ui(cx, 13.))
        .line_height(relative(1.55))
        .child(text)
}
fn part(
    icon: Icon,
    name: impl Into<SharedString>,
    scope: impl Into<SharedString>,
    cx: &App,
) -> Div {
    h_flex()
        .flex_none()
        .gap(px(12.))
        .py(px(8.))
        .px(px(2.))
        .border_b_1()
        .border_color(a::borda(cx))
        .child(tile(cx).child(ui::glyph(icon, 15., ui::tx2(cx))))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(name.into())
                .child(detail(scope, cx)),
        )
}
fn badge(cx: &App) -> Div {
    h_flex()
        .gap(px(16.))
        .px(px(18.))
        .py(px(16.))
        .rounded(px(12.))
        .bg(a::noite_2(cx))
        .border_1()
        .border_color(a::borda_forte(cx))
}
fn size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

impl Bots {
    pub(super) fn transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut grid = if window.viewport_size().width < px(1210.) {
            v_flex()
        } else {
            h_flex().items_start()
        };
        if !self.store.bots.is_empty() {
            grid = grid.child(self.export_card(window, cx).flex_1());
        }
        grid = grid.child(self.import_card(window, cx).flex_1());
        v_flex()
            .id("transfer-page")
            .flex_1()
            .min_h_0()
            .px(px(28.))
            .pt(px(18.))
            .pb(px(32.))
            .overflow_y_scroll()
            .child(
                title("Levar um bot com você", cx)
                    .text_size(fonts::ui(cx, 38.))
                    .line_height(relative(1.)),
            )
            .child(
                subtitle(
                    "Um bot inteiro cabe num arquivo. Você escolhe o que vai junto.",
                    cx,
                )
                .mt(px(6.))
                .mb(px(14.)),
            )
            .child(motion::rise(
                "transfer-grid",
                0,
                grid.flex_none().gap(px(16.)),
            ))
            .into_any_element()
    }

    fn export_card(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let p = &self.store.bots[self.focus].current.profile;
        let state = &self.transfer;
        let skills = p.access.skills.len();
        let routines = self
            .store
            .routines
            .iter()
            .filter(|r| r.bot == self.focus)
            .count();
        let rows = [
            (
                Icon::ScrollText,
                "SOUL.md",
                format!("quem é {} e como trabalha", p.name),
                None,
            ),
            (
                Icon::Tag,
                "Nome e astro",
                "a aparência vai junto".into(),
                Some(state.identity),
            ),
            (
                Icon::Brain,
                "Tópicos de memória",
                if p.memory.is_empty() {
                    "sem tópicos".into()
                } else {
                    "memória escrita no perfil".into()
                },
                (!p.memory.is_empty()).then_some(state.memory),
            ),
            (
                Icon::NotebookPen,
                "Diário",
                "execuções e conversas ficam neste Mac".into(),
                None,
            ),
            (
                Icon::WandSparkles,
                "Habilidades",
                format!("{skills} · chegam desligadas"),
                (skills > 0).then_some(state.skills),
            ),
            (
                Icon::Zap,
                "Automações",
                format!("{routines} · desligadas, sem comandos de pré-verificação"),
                (routines > 0).then_some(state.automations),
            ),
        ];
        let count = 1 + rows.iter().filter(|r| r.3 == Some(true)).count();
        let bytes = self.package().map_or(0, |data| data.len());
        let filename = if state.identity {
            format!("{}.waibot", p.handle)
        } else {
            "bot.waibot".into()
        };
        let face = img(self.thumbs.get_mood(p.look, Mood::Idle, window)).size(px(46.));
        let package = badge(cx)
            .py(px(12.))
            .mt(px(12.))
            .mb(px(4.))
            .child(face.opacity(if state.identity { 1. } else { 0.3 }))
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        div()
                            .font_family(fonts::chat_code_family(cx))
                            .text_size(fonts::ui(cx, 15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(filename.clone()),
                    )
                    .child(detail(format!("{} · {} partes", size(bytes), count), cx).mt(px(2.))),
            )
            .child(ui::glyph(Icon::Package, 22., ui::tx4(cx)));
        let never = v_flex()
            .mt(px(10.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(a::borda_forte(cx))
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_color(ui::tx2(cx))
                    .text_size(fonts::ui(cx, 12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(ui::glyph(Icon::Shield, 13., ui::tx2(cx)))
                    .child("Ficam de fora"),
            )
            .child(
                h_flex().flex_wrap().mt(px(6.)).gap(px(6.)).children(
                    [
                        "credenciais MCP",
                        "conversas",
                        "itens",
                        "execuções",
                        "acesso ao gh",
                    ]
                    .map(|s| ui::chip(s, Some(Icon::Lock), Tone::Plain, cx)),
                ),
            )
            .child(ui::hint(
                "Revise os textos selecionados para não compartilhar segredos.",
                cx,
            ));
        let actions = h_flex()
            .mt(px(16.))
            .justify_end()
            .gap(px(8.))
            .flex_wrap()
            .child(
                ui::btn("export-cancel", None, "Cancelar", Kind::Plain, false, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx))),
            )
            .child(
                ui::btn(
                    "export-write",
                    Some(Icon::Save),
                    &format!("Salvar {filename}…"),
                    Kind::Plain,
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.export_profile(cx))),
            );
        shell(cx)
            .child(title(format!("Exportar {}", p.name), cx))
            .child(subtitle(
                "Gera um arquivo para guardar como cópia ou passar para alguém.",
                cx,
            ))
            .child(package)
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(i, (icon, label, scope, checked))| {
                        let row = part(icon, label, scope, cx);
                        let Some(on) = checked else {
                            return row
                                .child(ui::glyph(Icon::Lock, 13., ui::tx4(cx)))
                                .into_any_element();
                        };
                        let color = if on { a::boreal(cx) } else { ui::tx4(cx) };
                        let check = h_flex()
                            .justify_center()
                            .rounded(px(4.))
                            .size(px(16.))
                            .border_1()
                            .border_color(color)
                            .when(on, |v| {
                                v.bg(color)
                                    .child(ui::glyph(Icon::Check, 13., a::on_boreal(cx)))
                            });
                        row.id(("export-part", i))
                            .role(Role::Button)
                            .tab_index(0)
                            .cursor_pointer()
                            .child(check)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let parts = &mut this.transfer;
                                match i {
                                    1 => parts.identity ^= true,
                                    2 => parts.memory ^= true,
                                    4 => parts.skills ^= true,
                                    5 => parts.automations ^= true,
                                    _ => return,
                                }
                                cx.notify();
                            }))
                            .into_any_element()
                    }),
            )
            .child(never)
            .child(actions)
    }

    fn import_card(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let md = self.transfer.markdown;
        let tabs = ui::seg(cx).children(["Arquivo", "De outro app"].into_iter().enumerate().map(
            |(i, label)| {
                ui::seg_btn(("import-tab", i), None, label, md == (i == 1), cx).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.transfer.markdown = i == 1;
                        this.transfer.preview = None;
                        this.transfer.imported = None;
                        this.transfer.request = this.transfer.request.wrapping_add(1);
                        cx.notify();
                    }),
                )
            },
        ));
        let body = shell(cx)
            .child(
                h_flex()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(title("Importar um bot", cx))
                    .child(tabs),
            )
            .child(subtitle(
                "Um .waibot, um subagente do Claude Code ou uma pasta com SOUL.md.",
                cx,
            ));
        if let Some(id) = self.transfer.imported
            && let Some(bot) = self.store.bots.get(id)
        {
            let p = &bot.current.profile;
            let face = img(self.thumbs.get_mood(p.look, Mood::Pause, window)).size(px(64.));
            let arrival = badge(cx).mt(px(14.)).child(face).child(
                v_flex()
                    .flex_1()
                    .child(title(format!("{} chegou.", p.name), cx).text_size(fonts::ui(cx, 22.)))
                    .child(ui::hint(
                        "O bot chegou pausado. Confira o perfil antes de retomar.",
                        cx,
                    ))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .mt(px(12.))
                            .child(
                                ui::btn(
                                    "transfer-overview",
                                    Some(Icon::Orbit),
                                    "Ver na tripulação",
                                    Kind::Primary,
                                    true,
                                    cx,
                                )
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.go(Page::Overview, cx)),
                                ),
                            )
                            .child(
                                ui::btn("transfer-undo", None, "Desfazer", Kind::Ghost, true, cx)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.store.bots.len() != id + 1
                                            || !this.store.bots[id].paused
                                            || this.store.bots[id].current.number != 1
                                            || !this.store.bots[id].thread.is_empty()
                                            || this
                                                .store
                                                .groups
                                                .iter()
                                                .any(|g| g.members.contains(&id))
                                            || this.store.items.iter().any(|item| item.bot == id)
                                            || this.jobs.iter().any(|j| j.involves(id))
                                        {
                                            return this.warn("O bot já está em uso.", cx);
                                        }
                                        this.store.routines.retain(|r| r.bot != id);
                                        this.store.bots.pop();
                                        this.transfer.imported = None;
                                        this.changed(cx);
                                    })),
                            ),
                    ),
            );
            return body.child(motion::rise(("bot-arrival", id), 0, arrival));
        }
        let entry = self
            .transfer
            .preview
            .as_ref()
            .map(|p| format!("{} · {}", p.filename, size(p.bytes)))
            .unwrap_or_else(|| {
                if md {
                    "Subagente ou AGENTS.md".into()
                } else {
                    "Arraste um .waibot aqui".into()
                }
            });
        let hover = a::boreal(cx);
        let pick = h_flex()
            .id("import-drop")
            .gap(px(10.))
            .mt(px(14.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(a::borda_forte(cx))
            .border_dashed()
            .drag_over::<ExternalPaths>(move |v, _, _, _| {
                v.border_color(hover).bg(hover.opacity(0.12))
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.preview_file(path.clone(), cx);
                }
            }))
            .child(ui::glyph(
                if md { Icon::FileText } else { Icon::Package },
                16.,
                ui::tx2(cx),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(fonts::chat_code_family(cx))
                    .text_size(fonts::ui(cx, 12.))
                    .child(entry),
            )
            .child(
                ui::btn(
                    "import-choose",
                    None,
                    if self.transfer.preview.is_some() {
                        "Trocar"
                    } else {
                        "Escolher…"
                    },
                    Kind::Ghost,
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.choose_profile(false, cx))),
            );
        let body = body.child(pick);
        let Some(preview) = &self.transfer.preview else {
            return body.when(md,|v|v.child(h_flex().mt(px(10.)).child(ui::btn("import-dir",Some(Icon::FolderOpen),"Escolher uma pasta com SOUL.md…",Kind::Ghost,true,cx)
                .on_click(cx.listener(|this,_,_,cx|this.choose_profile(true,cx))))))
                .child(ui::hint("Confira o conteúdo antes de importar. O bot chega pausado e nada roda automaticamente.",cx));
        };
        let p = &preview.data;
        let face = img(self.thumbs.get_mood(p.look, Mood::Pause, window))
            .size(px(64.))
            .into_any_element();
        let preview = badge(cx)
            .mt(px(14.))
            .child(with_seal(face, 64., Mood::Pause, a::noite_2(cx), cx))
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        title(
                            if p.name.is_empty() {
                                "Bot importado".to_owned()
                            } else {
                                p.name.clone()
                            },
                            cx,
                        )
                        .text_size(fonts::ui(cx, 22.)),
                    )
                    .child(detail("Chega pausado", cx))
                    .child(ui::hint(p.role.clone(), cx)),
            );
        body.child(motion::rise("preview-profile",0,preview))
            .child(div().font_weight(FontWeight::SEMIBOLD).mt(px(16.)).child("Vem junto"))
            .child(part(Icon::Zap,format!("{} automações",p.automations.len()),"todas chegam desligadas",cx))
            .child(part(Icon::WandSparkles,format!("{} habilidades",p.skills.len()),"todas chegam desligadas",cx))
            .when(!p.memory.is_empty(),|v|v.child(part(Icon::Brain,"Memória","inclui os tópicos do perfil",cx)))
            .child(div().id("review-soul").max_h(px(160.)).mt(px(12.)).overflow_y_scroll().child(detail(p.instructions.clone(),cx)))
            .child(ui::hint("O bot chega sem permissões especiais, com aprovação antes de iniciar. Revise as instruções antes de ativá-lo.",cx))
            .child(h_flex().justify_end().mt(px(14.)).gap(px(8.))
                .child(ui::btn("import-cancel",None,"Cancelar",Kind::Plain,false,cx).on_click(cx.listener(|this,_,_,cx|{this.transfer.preview=None;cx.notify();})))
                .child(ui::btn("import-paused",Some(Icon::Download),"Importar pausado",Kind::Primary,false,cx).on_click(cx.listener(|this,_,_,cx|this.import_paused(cx)))))
    }
}
