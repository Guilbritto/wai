//! Project-local memory. Rule edits and notes use the same revisions as the profile editor.
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::autoui::{self as ui, Kind};
use super::botpage::{BotTab, serif};
use super::i18n;
use super::model::Profile;
use super::view::{icon_button, note};
use super::{Bots, Page, motion};
use crate::{appearance::fonts, aurora as a};

pub(super) struct Notebook {
    owner: usize,
    rule: Entity<InputState>,
    editing: Option<(bool, u64, Entity<TextareaState>)>,
    selected_rev: Option<u64>,
}

impl Notebook {
    fn new(owner: usize, window: &mut Window, cx: &mut App) -> Self {
        Self {
            owner,
            rule: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Ex.: sempre rodar cargo fmt antes de um commit")
            }),
            editing: None,
            selected_rev: None,
        }
    }
}

fn panel(cx: &App) -> Div {
    v_flex()
        .min_w_0()
        .rounded(px(12.))
        .border_1()
        .border_color(a::borda(cx))
        .p(px(16.))
}

fn label(icon: Lucide, title: &'static str, detail: &'static str, cx: &App) -> Div {
    h_flex()
        .gap(px(8.))
        .mb(px(11.))
        .child(ui::glyph(icon, 14., a::tinta(cx)))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().flex_1())
        .child(note(detail, cx).truncate().text_color(ui::tx3(cx)))
}

impl Bots {
    fn change_memory(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Profile)) -> bool {
        if self.jobs.iter().any(|j| j.involves(self.focus)) {
            self.warn("Aguarde o fim da tarefa para alterar a memória.", cx);
            return false;
        }
        let bot = &mut self.store.bots[self.focus];
        let mut profile = bot.current.profile.clone();
        change(&mut profile);
        bot.revise(profile);
        self.notice = None;
        self.changed(cx);
        true
    }

    fn memory_file(&mut self, soul: bool, window: &mut Window, cx: &mut Context<Self>) {
        let bot = &self.store.bots[self.focus].current;
        let text = if soul {
            &bot.profile.instructions
        } else {
            &bot.profile.memory
        };
        let field = cx.new(|cx| TextareaState::new(window, cx).rows(10));
        field.update(cx, |s, cx| s.set_value(text.clone(), window, cx));
        if let Some(book) = &mut self.notebook {
            book.editing = Some((soul, bot.number, field));
        }
        cx.notify();
    }

    fn memory_tree(&self, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let p = &bot.current.profile;
        let mut tree = panel(cx).px(px(8.)).py(px(10.)).flex_none().child(
            h_flex()
                .gap(px(8.))
                .px(px(8.))
                .pt(px(4.))
                .pb(px(10.))
                .mb(px(6.))
                .border_b_1()
                .border_color(a::borda(cx))
                .text_color(ui::tx3(cx))
                .text_size(fonts::ui(cx, 11.))
                .font_family(fonts::chat_code_family(cx))
                .child(ui::glyph(Lucide::Folder, 13., ui::tx3(cx)))
                .child("Bots do projeto"),
        );
        let selected = self
            .notebook
            .as_ref()
            .and_then(|book| book.editing.as_ref())
            .is_some_and(|e| e.0);
        let runs = self
            .store
            .runs
            .iter()
            .filter(|r| r.bot == self.focus)
            .count();
        for (i, (icon, name, detail)) in [
            (Lucide::FolderOpen, format!("{}/", p.handle), String::new()),
            (Lucide::FileText, "SOUL.md".into(), "identidade".into()),
            (
                Lucide::FileText,
                "MEMORY.md".into(),
                format!("{} linhas", p.memory.lines().count()),
            ),
            (
                Lucide::RotateCcw,
                "Versões".into(),
                format!("v{}", bot.current.number),
            ),
            (Lucide::Settings, "Ajustes".into(), String::new()),
            (Lucide::CalendarClock, "Automações".into(), String::new()),
            (Lucide::ListChecks, "Execuções".into(), runs.to_string()),
        ]
        .into_iter()
        .enumerate()
        {
            let on = if selected { i == 1 } else { i == 2 };
            tree = tree.child(
                super::view::control(("memory-file", i), cx)
                    .pl(px(if i == 0 { 8. } else { 22. }))
                    .h(px(28.))
                    .gap(px(8.))
                    .when(on, |v| v.bg(a::vidro_forte(cx)))
                    .child(ui::glyph(icon, 14., ui::tx2(cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(fonts::chat_code_family(cx))
                            .text_size(fonts::ui(cx, 12.))
                            .child(name),
                    )
                    .child(note(detail, cx).text_size(fonts::ui(cx, 11.)))
                    .on_click(cx.listener(move |this, _, w, cx| match i {
                        0 => this.go(Page::Today, cx),
                        1 | 2 => this.memory_file(i == 1, w, cx),
                        3 => this.profile_details(Some(this.focus), w, cx),
                        4 => this.go(Page::Settings, cx),
                        5 => this.go(Page::Automations, cx),
                        _ => this.go(Page::Runs, cx),
                    })),
            );
        }
        tree.child(
            note(
                "Os textos ficam no perfil deste projeto. Alterações valem na próxima execução.",
                cx,
            )
            .text_size(fonts::ui(cx, 11.))
            .line_height(px(16.))
            .px(px(8.))
            .mt(px(6.))
            .pt(px(10.))
            .border_t_1()
            .border_color(a::borda(cx)),
        )
    }

    fn memory_changes(&self, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let current = &bot.current.profile;
        let previous = bot
            .previous
            .iter()
            .find(|r| r.profile.memory != current.memory);
        let tidy_run = previous.and_then(|_| {
            self.store
                .runs
                .iter()
                .find(|r| r.bot == self.focus && r.produced_revision == Some(bot.current.number))
        });
        let title = if let Some(run) = tidy_run {
            let early_hour = super::runs::local(run.started).is_some_and(|t| {
                use chrono::Timelike;
                t.hour() < 8
            });
            if !run.manual || early_hour {
                format!("Enquanto você dormia, {} arrumou a memória.", current.name)
            } else {
                format!("{} arrumou a memória.", current.name)
            }
        } else if previous.is_some() {
            format!("Mudanças na memória de {}.", current.name)
        } else {
            format!("O que {} guarda na memória.", current.name)
        };
        let hint = match (previous, tidy_run) {
            (Some(r), Some(run)) => {
                let at = super::runs::local(run.finished.unwrap_or(run.started))
                    .map(super::runs::hour)
                    .unwrap_or_default();
                format!(
                    "Versão {} · organizada automaticamente às {at} · compara com a versão {}",
                    bot.current.number, r.number
                )
            }
            (Some(r), None) => format!(
                "Versão {} · compara com a versão {}",
                bot.current.number, r.number
            ),
            (None, _) => "Os aprendizados ficam aqui até você removê-los.".to_string(),
        };
        let mut header = h_flex()
            .gap(px(14.))
            .child(
                h_flex()
                    .size(px(36.))
                    .flex_none()
                    .rounded(px(8.))
                    .bg(a::vidro(cx))
                    .justify_center()
                    .child(ui::glyph(Lucide::Moon, 20., a::tinta_2(cx))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        div()
                            .font_family(serif(cx))
                            .text_size(fonts::ui(cx, 25.))
                            .line_height(relative(1.15))
                            .child(title),
                    )
                    .child(note(hint, cx)),
            );
        let mut body = panel(cx).px(px(20.)).py(px(18.));
        if let Some(old) = previous {
            let prior = old.profile.memory.clone();
            header = header.child(
                ui::btn(
                    "undo-memory",
                    Some(Lucide::RotateCcw),
                    "Desfazer tudo",
                    Kind::Plain,
                    true,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_memory(cx, |p| p.memory = prior.clone());
                })),
            );
            body = body.child(header);
            for (i, text) in old.profile.memory.lines().enumerate().filter(|(_, line)| {
                !line.trim().is_empty() && !current.memory.lines().any(|s| s == *line)
            }) {
                let restored = text.to_owned();
                body = body.child(
                    h_flex()
                        .pt(px(9.))
                        .mt(px(9.))
                        .gap(px(10.))
                        .border_t_1()
                        .border_dashed()
                        .border_color(a::borda_forte(cx))
                        .child(ui::glyph(Lucide::RotateCcw, 14., ui::tx2(cx)))
                        .child(note(format!("Removeu · {text}"), cx).flex_1().min_w_0())
                        .child(
                            ui::btn(("restore", i), None, "Desfazer", Kind::Ghost, true, cx)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_memory(cx, |p| {
                                        if !p.memory.is_empty() {
                                            p.memory.push('\n');
                                        }
                                        p.memory.push_str(&restored);
                                    });
                                })),
                        ),
                );
            }
            for (i, text) in current.memory.lines().enumerate().filter(|(_, line)| {
                !line.trim().is_empty() && !old.profile.memory.lines().any(|s| s == *line)
            }) {
                body = body.child(
                    h_flex()
                        .pt(px(9.))
                        .mt(px(9.))
                        .gap(px(10.))
                        .border_t_1()
                        .border_dashed()
                        .border_color(a::borda_forte(cx))
                        .child(ui::glyph(Lucide::Sparkles, 14., ui::tx2(cx)))
                        .child(note(format!("Aprendeu · {text}"), cx).flex_1().min_w_0())
                        .child(
                            ui::btn(("undo-note", i), None, "Desfazer", Kind::Ghost, true, cx)
                                .on_click(cx.listener(move |this, _, _, cx| this.forget(i, cx))),
                        ),
                );
            }
            body
        } else {
            body.child(
                header.child(
                    ui::btn(
                        "write-memory",
                        Some(Lucide::FileText),
                        "Editar",
                        Kind::Plain,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.memory_file(false, w, cx))),
                ),
            )
        }
    }

    fn memory_history(&self, book: &Notebook, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let current = &bot.current.profile;
        let selected = book.selected_rev;
        let mut box_el = panel(cx).child(label(
            Lucide::Clock,
            i18n::t(self.language, i18n::REV_HISTORY_TITLE),
            i18n::t(self.language, i18n::REV_HISTORY_SUB),
            cx,
        ));
        for rev in bot.previous.iter().take(8) {
            let num = rev.number;
            let open = selected == Some(num);
            let old = &rev.profile;
            let mut tags = Vec::new();
            if old.instructions != current.instructions {
                tags.push("SOUL.md");
            }
            if old.memory != current.memory {
                tags.push("MEMORY.md");
            }
            if old.rules != current.rules {
                tags.push("regras");
            }
            let has_memory_diff = !tags.is_empty();
            if !has_memory_diff {
                tags.push("perfil");
            }
            let restore_profile = old.clone();
            let mut row = v_flex()
                .mt(px(6.))
                .rounded(px(10.))
                .border_1()
                .border_color(if open {
                    a::borda_forte(cx)
                } else {
                    a::borda(cx)
                })
                .bg(a::noite_2(cx))
                .child(
                    h_flex()
                        .id(("rev-toggle", num as usize))
                        .px(px(12.))
                        .py(px(8.))
                        .gap(px(8.))
                        .items_center()
                        .cursor_pointer()
                        .text_size(fonts::ui(cx, 12.5))
                        .child(ui::glyph(
                            if open {
                                Lucide::ChevronDown
                            } else {
                                Lucide::ChevronRight
                            },
                            14.,
                            ui::tx3(cx),
                        ))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Revisão v{num}")),
                        )
                        .child(note(tags.join(" · "), cx).flex_1().min_w_0())
                        .when(has_memory_diff, |r| {
                            r.child(
                                ui::btn(
                                    ("rev-restore", num as usize),
                                    Some(Lucide::RotateCcw),
                                    i18n::t(self.language, i18n::RESTORE),
                                    Kind::Plain,
                                    true,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let target = restore_profile.clone();
                                        if this.change_memory(cx, |p| {
                                            p.instructions = target.instructions;
                                            p.memory = target.memory;
                                            p.rules = target.rules;
                                        }) {
                                            if let Some(book) = this.notebook.as_mut() {
                                                book.selected_rev = None;
                                            }
                                            this.warn(
                                                format!("Memória restaurada a partir da v{num}."),
                                                cx,
                                            );
                                        }
                                    },
                                )),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(book) = this.notebook.as_mut() {
                                book.selected_rev = if open { None } else { Some(num) };
                            }
                            cx.notify();
                        })),
                );
            if open {
                let (diff_lines, omitted, reordered_only) = memory_diff_lines(current, old);
                row = row.child(
                    v_flex()
                        .px(px(12.))
                        .pb(px(10.))
                        .pt(px(6.))
                        .gap(px(2.))
                        .border_t_1()
                        .border_color(a::borda(cx))
                        .font_family(fonts::chat_code_family(cx))
                        .text_size(fonts::ui(cx, 11.))
                        .when(has_memory_diff, |d| {
                            d.child(note(
                                match self.language {
                                    wai_settings::UiLanguage::Portuguese => {
                                        format!("Prévia ao restaurar (atual → v{num})")
                                    }
                                    wai_settings::UiLanguage::English => {
                                        format!("Restore preview (current → v{num})")
                                    }
                                },
                                cx,
                            ))
                        })
                        .when(diff_lines.is_empty(), |d| {
                            d.child(note(
                                if reordered_only {
                                    i18n::t(self.language, i18n::DIFF_REORDERED_ONLY)
                                } else {
                                    i18n::t(self.language, i18n::DIFF_NO_CHANGE)
                                },
                                cx,
                            ))
                        })
                        .children(diff_lines.into_iter().map(|(add, text)| {
                            div()
                                .text_color(if add { a::ok(cx) } else { a::erro(cx) })
                                .child(text)
                        }))
                        .when(omitted > 0, |d| {
                            d.child(note(
                                format!(
                                    "+{omitted} {}",
                                    if omitted == 1 {
                                        "linha omitida"
                                    } else {
                                        "linhas omitidas"
                                    }
                                ),
                                cx,
                            ))
                        }),
                );
            }
            box_el = box_el.child(row);
        }
        box_el
    }

    fn forget(&mut self, i: usize, cx: &mut Context<Self>) {
        self.change_memory(cx, |p| {
            p.memory = p
                .memory
                .lines()
                .enumerate()
                .filter_map(|(j, s)| (j != i).then_some(s))
                .collect::<Vec<_>>()
                .join("\n");
        });
    }

    fn memory_rules(&self, book: &Notebook, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let mut rules = panel(cx).child(label(
            Lucide::Lock,
            "Suas regras",
            "a arrumação não mexe",
            cx,
        ));
        for (i, rule) in bot.current.profile.rules.iter().enumerate() {
            let row = h_flex()
                .mb(px(6.))
                .px(px(12.))
                .py(px(6.))
                .gap(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(a::borda(cx))
                .bg(a::noite_2(cx))
                .child(ui::glyph(Lucide::Lock, 13., ui::tx3(cx)))
                .child(div().flex_1().min_w_0().child(rule.clone()))
                .child(
                    ui::btn(
                        ("remove-rule", i),
                        Some(Lucide::X),
                        "",
                        Kind::Ghost,
                        true,
                        cx,
                    )
                    .aria_label("Remover regra")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_memory(cx, |p| {
                            if i < p.rules.len() {
                                p.rules.remove(i);
                            }
                        });
                    })),
                );
            rules = rules.child(motion::rise(("memory-rule", i), 0, row));
        }
        let field = book.rule.clone();
        rules.child(
            h_flex()
                .mt(px(4.))
                .gap(px(6.))
                .child(Input::new(&field).flex_1().min_w_0())
                .child(
                    ui::btn("save-rule", None, "Guardar", Kind::Primary, true, cx)
                        .h(px(32.))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            let rule = field.read(cx).value().trim().to_owned();
                            if !rule.is_empty()
                                && this.change_memory(cx, |p| {
                                    if !p.rules.contains(&rule) {
                                        p.rules.push(rule);
                                    }
                                })
                            {
                                field.update(cx, |s, cx| s.set_value("", w, cx));
                            }
                        })),
                ),
        )
    }

    fn memory_notes(&self, cx: &Context<Self>) -> Div {
        let bot = &self.store.bots[self.focus];
        let mut notes = panel(cx).child(label(Lucide::Sparkles, "Aprendizados", "MEMORY.md", cx));
        if bot.current.profile.memory.trim().is_empty() {
            notes = notes.child(note("Nenhum aprendizado guardado.", cx));
        }
        for (i, line) in bot
            .current
            .profile
            .memory
            .lines()
            .enumerate()
            .filter(|(_, s)| !s.trim().is_empty())
        {
            notes = notes.child(
                h_flex()
                    .group("note")
                    .items_start()
                    .py(px(12.))
                    .gap(px(10.))
                    .border_b_1()
                    .border_color(a::borda(cx))
                    .child(ui::glyph(Lucide::Sparkles, 13., ui::tx3(cx)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(5.))
                            .child(line.to_owned())
                            .child(
                                note(format!("Perfil · v{}", bot.current.number), cx)
                                    .text_size(fonts::ui(cx, 11.)),
                            ),
                    )
                    .child(
                        ui::btn(
                            ("forget-note", i),
                            Some(Lucide::X),
                            "",
                            Kind::Ghost,
                            true,
                            cx,
                        )
                        .aria_label("Esquecer aprendizado")
                        .on_click(cx.listener(move |this, _, _, cx| this.forget(i, cx))),
                    ),
            );
        }
        notes.child(
            ui::btn(
                "edit-learnings",
                Some(Lucide::FileText),
                "Editar memória",
                Kind::Ghost,
                true,
                cx,
            )
            .mt(px(8.))
            .self_start()
            .on_click(cx.listener(|this, _, w, cx| this.memory_file(false, w, cx))),
        )
    }

    pub(super) fn memory(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.notebook.as_ref().is_none_or(|n| n.owner != self.focus) {
            self.notebook = Some(Notebook::new(self.focus, window, cx));
        }
        let Some(book) = self.notebook.as_ref() else {
            return div().into_any_element();
        };
        let wide = window.viewport_size().width >= px(1140.);
        let mut content = v_flex()
            .min_w_0()
            .gap(px(14.))
            .when(wide, |v| v.flex_1())
            .when(!wide, |v| v.w_full());
        if let Some((soul, rev, field)) = book.editing.clone() {
            content = content.child(
                panel(cx)
                    .gap(px(12.))
                    .child(label(
                        Lucide::FileText,
                        if soul { "SOUL.md" } else { "MEMORY.md" },
                        "",
                        cx,
                    ))
                    .child(Textarea::new(&field))
                    .child(
                        h_flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(icon_button(
                                "cancel-memory",
                                "Cancelar",
                                Lucide::X,
                                cx,
                                |this, _, cx| {
                                    if let Some(book) = this.notebook.as_mut() {
                                        book.editing = None;
                                    }
                                    cx.notify();
                                },
                            ))
                            .child(
                                ui::btn("save-memory", None, "Salvar", Kind::Primary, false, cx)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let text = field.read(cx).value().to_string();
                                        if rev != this.store.bots[this.focus].current.number {
                                            return this.warn(
                                                "O perfil mudou. Reabra o texto antes de salvar.",
                                                cx,
                                            );
                                        }
                                        if soul && text.trim().is_empty() {
                                            return this.warn("Descreva a identidade do bot.", cx);
                                        }
                                        if this.change_memory(cx, |p| {
                                            if soul {
                                                p.instructions = text
                                            } else {
                                                p.memory = text
                                            }
                                        }) && let Some(book) = this.notebook.as_mut()
                                        {
                                            book.editing = None;
                                        }
                                    })),
                            ),
                    ),
            );
        } else {
            content = content
                .child(self.memory_changes(cx))
                .child(
                    h_flex()
                        .items_stretch()
                        .gap(px(14.))
                        .when(!wide, |v| v.flex_col())
                        .child(
                            self.memory_rules(book, cx)
                                .when(wide, |v| v.w(relative(0.465))),
                        )
                        .child(self.memory_notes(cx).when(wide, |v| v.flex_1())),
                )
                .when(!self.store.bots[self.focus].previous.is_empty(), |c| {
                    c.child(self.memory_history(book, cx))
                });
        }
        let body = v_flex()
            .id("memory-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                h_flex()
                    .flex_none()
                    .items_start()
                    .px(px(28.))
                    .pt(px(22.))
                    .pb(px(36.))
                    .gap(px(18.))
                    .when(!wide, |v| v.flex_col())
                    .child(
                        self.memory_tree(cx)
                            .when(wide, |v| v.w(px(236.)))
                            .when(!wide, |v| v.w_full()),
                    )
                    .child(content),
            );
        self.bot_frame(BotTab::Memory, body.into_any_element(), window, cx)
    }
}

fn diff_multiset<'a>(
    target: &[&'a str],
    current: &[&'a str],
    label: &str,
    limit: usize,
    out: &mut Vec<(bool, String)>,
    omitted: &mut usize,
) {
    let mut cur_counts = std::collections::HashMap::<&str, usize>::new();
    for line in current {
        *cur_counts.entry(*line).or_default() += 1;
    }
    let mut added = 0usize;
    for line in target {
        if let Some(c) = cur_counts.get_mut(*line)
            && *c > 0
        {
            *c -= 1;
            continue;
        }
        if added < limit {
            out.push((true, format!("+ [{label}] {line}")));
        } else {
            *omitted += 1;
        }
        added += 1;
    }
    let mut tgt_counts = std::collections::HashMap::<&str, usize>::new();
    for line in target {
        *tgt_counts.entry(*line).or_default() += 1;
    }
    let mut removed = 0usize;
    for line in current {
        if let Some(c) = tgt_counts.get_mut(*line)
            && *c > 0
        {
            *c -= 1;
            continue;
        }
        if removed < limit {
            out.push((false, format!("− [{label}] {line}")));
        } else {
            *omitted += 1;
        }
        removed += 1;
    }
}

pub(super) fn memory_diff_lines(
    current: &Profile,
    old: &Profile,
) -> (Vec<(bool, String)>, usize, bool) {
    let mut out = Vec::new();
    let mut omitted = 0usize;
    for (label, target, cur) in [
        ("SOUL", &old.instructions, &current.instructions),
        ("MEMÓRIA", &old.memory, &current.memory),
    ] {
        if target != cur {
            let t_lines: Vec<&str> = target.lines().filter(|l| !l.trim().is_empty()).collect();
            let c_lines: Vec<&str> = cur.lines().filter(|l| !l.trim().is_empty()).collect();
            diff_multiset(&t_lines, &c_lines, label, 4, &mut out, &mut omitted);
        }
    }
    if old.rules != current.rules {
        let t_rules: Vec<&str> = old
            .rules
            .iter()
            .map(String::as_str)
            .filter(|l| !l.trim().is_empty())
            .collect();
        let c_rules: Vec<&str> = current
            .rules
            .iter()
            .map(String::as_str)
            .filter(|l| !l.trim().is_empty())
            .collect();
        diff_multiset(&t_rules, &c_rules, "REGRA", 3, &mut out, &mut omitted);
    }
    let any_change = old.instructions != current.instructions
        || old.memory != current.memory
        || old.rules != current.rules;
    let reordered_only = out.is_empty() && any_change;
    (out, omitted, reordered_only)
}

#[cfg(test)]
mod tests {
    use super::memory_diff_lines;
    use crate::bots::model::Profile;

    #[test]
    fn memory_diff_lines_direction_blanks_duplicates_reorder_and_truncation() {
        let current = Profile {
            memory: "A\n\nB\nC\n".into(),
            ..Default::default()
        };
        let old = Profile {
            memory: "A\nA\nD\n".into(),
            ..Default::default()
        };
        let (lines, omitted, reordered) = memory_diff_lines(&current, &old);
        assert!(!reordered);
        assert_eq!(omitted, 0);
        assert!(lines.contains(&(true, "+ [MEMÓRIA] A".into())));
        assert!(lines.contains(&(true, "+ [MEMÓRIA] D".into())));
        assert!(lines.contains(&(false, "− [MEMÓRIA] B".into())));
        assert!(lines.contains(&(false, "− [MEMÓRIA] C".into())));
        assert!(!lines.iter().any(|(_, s)| s.ends_with("] ")));

        let mut reord = current.clone();
        reord.memory = "C\nB\nA".into();
        let (r_lines, r_omit, r_only) = memory_diff_lines(&current, &reord);
        assert!(r_lines.is_empty());
        assert_eq!(r_omit, 0);
        assert!(r_only);

        let many_old = Profile {
            memory: (0..7)
                .map(|i| format!("L{i}"))
                .collect::<Vec<_>>()
                .join("\n"),
            ..Default::default()
        };
        let (m_lines, m_omit, _) = memory_diff_lines(&Profile::default(), &many_old);
        assert_eq!(m_lines.len(), 4);
        assert_eq!(m_omit, 3);
    }
}
