use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Editor, Field,
    appearance::{Section, comparison, refraction},
    samples::{appearance_options, material},
};
use crate::bots::{
    Bots, Page,
    model::{Look, Profile},
    view::{action, heading, note},
};
use crate::{aurora, campo};

impl Bots {
    pub(super) fn choose_material(
        &mut self,
        satin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Editor::Profile { draft, style, .. }) = &mut self.editor {
            if draft.look.satin != satin {
                std::mem::swap(&mut style.other, &mut draft.look);
                style.slider.update(cx, |s, cx| {
                    s.set_value(refraction(draft.look) as f32, window, cx)
                });
            }
            style.select(Section::Appearance);
            cx.notify();
        }
    }

    fn change_look(&mut self, random: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editor::Profile { draft, style, .. }) = &mut self.editor else {
            return;
        };
        let look = &mut draft.look;
        if random {
            let mut bits = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos();
            let mut pick = |count: u32| {
                let i = bits % count;
                bits /= count;
                i as u8
            };
            look.shape = (look.shape + 1 + pick(4)) % 5;
            look.color = pick(7);
            look.eyes = pick(5);
            if look.satin {
                look.finish = [0, 2, 3][pick(3) as usize];
                look.trim = pick(4);
            } else {
                look.refraction = Some(20 + pick(81));
            }
        } else {
            *look = Look {
                satin: look.satin,
                ..style.original
            };
        }
        style.slider.update(cx, |s, cx| {
            s.set_value(refraction(*look) as f32, window, cx)
        });
        cx.notify();
    }

    pub(super) fn change_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if let Some(Editor::Profile { style, .. }) = &mut self.editor {
            style.select(section);
        }
        cx.notify();
    }

    fn close_profile(&mut self, cx: &mut Context<Self>) {
        if matches!(&self.editor, Some(Editor::Profile{style,..}) if style.section==Section::Compare)
        {
            return self.change_section(Section::Appearance, cx);
        }
        self.editor = None;
        self.notice = None;
        self.page = if self.store.bots.is_empty() {
            Page::Welcome
        } else {
            Page::Chat
        };
        cx.notify();
    }

    pub(super) fn profile_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(Editor::Profile {
            id,
            draft,
            fields,
            style,
        }) = &self.editor
        else {
            return div();
        };
        let look = draft.look;
        let name = fields[0].text(cx);
        let name = if name.is_empty() {
            "Novo bot".into()
        } else {
            name
        };
        let details = style.section == Section::Details;
        let compare = style.section == Section::Compare;
        let title = match style.section {
            Section::Compare => format!("Comparar · {name}"),
            Section::Appearance => format!("Aparência de {name}"),
            Section::Details if id.is_some() => format!("Perfil de {name}"),
            Section::Details => "Novo bot".into(),
        };
        let compact = window.viewport_size().width < px(680.);
        let mut sheet = v_flex()
            .size_full()
            .gap(px(15.))
            .p(px(if compact { 12. } else { 20. }))
            .rounded(px(14.))
            .border_1()
            .border_color(aurora::borda_forte(cx))
            .bg(aurora::noite_2(cx))
            .shadow_lg()
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_none()
                    .h(px(30.))
                    .gap_2()
                    .child(heading(title, cx).min_w_0().flex_1().truncate())
                    .when(!compare, |row| {
                        row.child(icon(
                            "profile-page",
                            if details {
                                Lucide::SlidersHorizontal
                            } else {
                                Lucide::Settings2
                            },
                            if details {
                                "Aparência"
                            } else {
                                "Editar perfil"
                            },
                            cx,
                            move |this, _, cx| {
                                this.change_section(
                                    if details {
                                        Section::Appearance
                                    } else {
                                        Section::Details
                                    },
                                    cx,
                                )
                            },
                        ))
                    })
                    .child(icon(
                        "close-profile",
                        Lucide::X,
                        "Fechar",
                        cx,
                        |this, _, cx| this.close_profile(cx),
                    )),
            );
        if let Some(msg) = self.store.error.as_ref().or(self.notice.as_ref()) {
            sheet = sheet.child(note(msg.clone(), cx).text_color(aurora::ambar_text(cx)));
        }
        if compare {
            return sheet.child(comparison(look, style, &mut self.thumbs, window, cx));
        }
        let size = if compact {
            122.
        } else {
            (f32::from(window.viewport_size().height) * 0.45)
                .min(382.)
                .min(f32::from(window.viewport_size().width) - 434.)
                .max(150.)
        };
        let mood = self.mood(self.focus, cx);
        let portrait = &style.portraits[look.satin as usize];
        portrait.update(cx, |p, cx| p.set(look, mood, cx));
        let demo = v_flex()
            .bg(aurora::noite(cx))
            .items_center()
            .justify_center()
            .gap(px(if compact { 6. } else { 20. }))
            .when(compact, |el| el.flex_row().flex_wrap().flex_none())
            .when(!compact, |el| el.flex_1().min_w_0())
            .child(material(look.satin, cx))
            .child(div().size(px(size)).child(portrait.clone()))
            .when(!compact, |el| {
                el.child(
                    h_flex()
                        .gap(px(10.))
                        .child(img(self.thumbs.get_mood(look, mood, window)).size(px(28.)))
                        .child(
                            div()
                                .max_w(px(160.))
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(name),
                        )
                        .child(note(mood.label(), cx)),
                )
            });
        let titlebar = h_flex()
            .justify_between()
            .flex_none()
            .px_4()
            .pt(px(10.))
            .gap_1()
            .child(heading(if details { "Perfil" } else { "Aparência" }, cx).flex_1())
            .when(!details, |row| {
                row.child(icon(
                    "compare-looks",
                    Lucide::Columns2,
                    "Comparar Vidro e Cetim",
                    cx,
                    |this, _, cx| this.change_section(Section::Compare, cx),
                ))
                .child(icon(
                    "shuffle-look",
                    Lucide::Dices,
                    "Sortear visual",
                    cx,
                    |this, w, cx| this.change_look(true, w, cx),
                ))
                .child(icon(
                    "reset-look",
                    Lucide::RotateCcw,
                    "Restaurar padrão",
                    cx,
                    |this, w, cx| this.change_look(false, w, cx),
                ))
            });
        let fields = if details {
            self.profile_controls(id, draft, fields, cx)
        } else {
            appearance_options(look, style, &mut self.thumbs, window, cx)
        };
        let foot = h_flex()
            .gap_2()
            .flex_none()
            .px(px(14.))
            .py(px(10.))
            .border_t_1()
            .border_color(aurora::borda(cx))
            .child(
                h_flex().flex_1().min_w_0().child(
                    Button::new("look-detail")
                        .ghost()
                        .label(if details { "Aparência" } else { "Comparar" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_section(
                                if details {
                                    Section::Appearance
                                } else {
                                    Section::Compare
                                },
                                cx,
                            )
                        })),
                ),
            )
            .child(Styled::h(
                action(cx, "discard", "Cancelar", false, |this, _, cx| {
                    this.close_profile(cx)
                }),
                px(33.),
            ))
            .child(Styled::h(
                action(cx, "save", "Salvar", true, |this, w, cx| {
                    this.save_editor(w, cx)
                }),
                px(33.),
            ));
        let controls = v_flex()
            .min_h_0()
            .border_color(aurora::borda(cx))
            .when(compact, |el| el.flex_1().border_t_1())
            .when(!compact, |el| el.w(px(344.)).flex_none().border_l_1())
            .child(titlebar)
            .child(
                v_flex()
                    .id(if details {
                        "profile-fields"
                    } else {
                        "appearance-fields"
                    })
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(fields.flex_none()),
            )
            .child(foot);
        let grid = div()
            .flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .rounded(px(12.))
            .border_1()
            .border_color(aurora::borda(cx))
            .overflow_hidden()
            .when(compact, |el| el.flex_col())
            .child(demo)
            .child(controls);
        sheet.child(grid)
    }

    fn profile_controls(
        &self,
        id: &Option<usize>,
        draft: &Profile,
        fields: &[Field; 5],
        cx: &Context<Self>,
    ) -> Div {
        let body = v_flex().gap_3().pb_4();
        let agents = self.registry.read(cx).names();
        let mut content = body
            .children(
                fields
                    .iter()
                    .zip([
                        "Nome",
                        "Identificador único (@)",
                        "Função",
                        "Instruções",
                        "Memória do projeto",
                    ])
                    .map(|(f, label)| f.render(label, cx)),
            )
            .child(campo::label("Agente · modelo configurado no WAI", cx))
            .child(
                h_flex().gap_1().flex_wrap().children(
                    std::iter::once(None)
                        .chain(agents.into_iter().map(Some))
                        .enumerate()
                        .map(|(i, name)| {
                            action(
                                cx,
                                ("adapter", i),
                                name.clone().unwrap_or_else(|| "Padrão".into()),
                                name == draft.agent,
                                move |this, _, cx| {
                                    if let Some(Editor::Profile { draft, .. }) = &mut this.editor {
                                        draft.agent = name.clone();
                                        cx.notify();
                                    }
                                },
                            )
                        }),
                ),
            )
            .child(h_flex().child(action(
                cx,
                "review",
                "Pedir aprovação antes de iniciar",
                draft.review,
                |this, _, cx| {
                    if let Some(Editor::Profile { draft, .. }) = &mut this.editor {
                        draft.review = !draft.review;
                        cx.notify();
                    }
                },
            )))
            .child(note(
                "Repasses sempre exigem confirmação. As permissões do agente continuam valendo.",
                cx,
            ));
        if let Some(i) = *id
            && let Some(rev) = self.store.bots[i].previous.first()
        {
            let version = rev.number;
            content =
                content.child(h_flex().child(action(
                    cx,
                    "rollback",
                    format!("Restaurar v{version}"),
                    false,
                    move |this, _, cx| {
                        if this.jobs.iter().any(|j| j.involves(i)) {
                            return this.warn("Aguarde o fim da execução.", cx);
                        }
                        let previous_handle = &this.store.bots[i].previous[0].profile.handle;
                        if this.store.bots.iter().enumerate().any(|(idx, b)| {
                            idx != i && &b.current.profile.handle == previous_handle
                        }) {
                            return this
                                .warn("O identificador da versão anterior já está em uso.", cx);
                        }
                        let bot = &mut this.store.bots[i];
                        bot.revise(bot.previous[0].profile.clone());
                        this.editor = None;
                        this.page = Page::Chat;
                        this.changed(cx);
                    },
                )));
        }
        content
    }
}
fn icon(
    id: &'static str,
    glyph: Lucide,
    title: &'static str,
    cx: &Context<Bots>,
    run: impl Fn(&mut Bots, &mut Window, &mut Context<Bots>) + 'static,
) -> Button {
    campo::icon(
        Button::new(id)
            .icon(glyph)
            .accessibility_label(title)
            .tooltip(title)
            .on_click(cx.listener(move |this, _, w, cx| run(this, w, cx))),
    )
}
