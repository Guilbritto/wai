mod appearance;
mod profile;
mod samples;

use super::model::{Bot, Case, Group, Look, Profile, Target};
use super::view::{action, heading, note};
use super::{Bots, Page};
use crate::{aurora, campo};
use appearance::{Appearance, Section};
use gpui_kit::component::{
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::*;

pub(super) enum Field {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}
impl Field {
    fn new(value: &str, area: bool, window: &mut Window, cx: &mut App) -> Self {
        if area {
            let field = cx.new(|cx| TextareaState::new(window, cx).rows(3));
            field.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            Self::Area(field)
        } else {
            let field = cx.new(|cx| InputState::new(window, cx));
            field.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            Self::Line(field)
        }
    }
    fn text(&self, cx: &App) -> String {
        match self {
            Self::Line(s) => s.read(cx).value(),
            Self::Area(s) => s.read(cx).value(),
        }
        .trim()
        .to_string()
    }
    fn render(&self, label: &str, cx: &App) -> Div {
        let control = match self {
            Self::Line(s) => campo::field(Input::new(s), false, cx).into_any_element(),
            Self::Area(s) => Textarea::new(s)
                .rounded(px(8.))
                .bg(campo::recessed(cx))
                .into_any_element(),
        };
        v_flex()
            .gap_1()
            .child(campo::label(label.to_owned(), cx))
            .child(control)
    }
}

pub(super) enum Editor {
    Profile {
        id: Option<usize>,
        draft: Box<Profile>,
        style: Box<Appearance>,
        fields: [Field; 5],
    },
    Room {
        id: Option<usize>,
        name: Field,
        members: Vec<usize>,
        collection: bool,
        search: Entity<InputState>,
        _filter: Subscription,
    },
    Eval {
        id: u64,
        fields: [Field; 5],
    },
}

impl Bots {
    fn edit(&mut self, editor: Editor, cx: &mut Context<Self>) {
        self.editor = Some(editor);
        self.page = Page::Edit;
        self.notice = None;
        self.panel = true;
        cx.notify();
    }
    pub(super) fn profile(
        &mut self,
        id: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut draft = id
            .and_then(|i| self.store.bots.get(i))
            .map(|b| b.current.profile.clone())
            .unwrap_or_default();
        if id.is_none() {
            draft.name.clear();
            draft.handle.clear();
            draft.memory.clear();
            draft.review = true;
            draft.look.color = (self.store.bots.len() % 7) as u8;
        }
        self.profile_form(id, draft, window, cx);
    }

    pub(super) fn profile_details(
        &mut self,
        id: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.profile(id, window, cx);
        if let Some(Editor::Profile { style, .. }) = &mut self.editor {
            style.select(Section::Details);
        }
    }

    pub(super) fn profile_form(
        &mut self,
        id: Option<usize>,
        draft: Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fields =
            [&draft.name, &draft.handle, &draft.role].map(|s| Field::new(s, false, window, cx));
        let [name, handle, role] = fields;
        let fields = [
            name,
            handle,
            role,
            Field::new(&draft.instructions, true, window, cx),
            Field::new(&draft.memory, true, window, cx),
        ];
        let defaults = id
            .and_then(|id| self.store.bots[id].previous.last())
            .map_or(draft.look, |r| r.profile.look);
        let mut style = Box::new(Appearance::new(
            draft.look,
            defaults,
            self.mood(self.focus, cx),
            cx,
        ));
        if id.is_none() {
            style.select(Section::Details);
        }
        self.edit(
            Editor::Profile {
                id,
                draft: Box::new(draft),
                fields,
                style,
            },
            cx,
        );
    }
    pub(super) fn room(&mut self, id: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let g = id.map(|i| &self.store.groups[i]);
        let name = Field::new(g.map_or("", |g| &g.name), false, window, cx);
        let members = g.map_or_else(|| vec![self.focus], |g| g.members.clone());
        let collection = g.is_some_and(|g| g.collection);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar participante"));
        let _filter = cx.subscribe(
            &search,
            |_, _, _: &gpui_kit::component::input::InputEvent, cx| cx.notify(),
        );
        self.edit(
            Editor::Room {
                id,
                name,
                members,
                collection,
                search,
                _filter,
            },
            cx,
        );
    }
    pub(super) fn edit_case(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let case = self.store.bots[self.focus]
            .cases
            .iter()
            .find(|c| c.id == id);
        let values = case.map_or_else(Default::default, |c| {
            [
                c.name.clone(),
                c.task.clone(),
                c.required.join(", "),
                c.forbidden.join(", "),
                c.max_tools.map(|x| x.to_string()).unwrap_or_default(),
            ]
        });
        let fields = std::array::from_fn(|i| Field::new(&values[i], i == 1, window, cx));
        self.edit(Editor::Eval { id, fields }, cx);
    }

    fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else {
            return;
        };
        match editor {
            Editor::Profile {
                id, draft, fields, ..
            } => {
                let [name, mut handle, role, instructions, memory] =
                    fields.each_ref().map(|f| f.text(cx));
                handle = handle.trim_start_matches('@').to_lowercase();
                if name.is_empty()
                    || instructions.is_empty()
                    || handle.is_empty()
                    || !handle
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
                {
                    return self.warn("Preencha nome, instruções e um identificador com letras, números, hífen ou sublinhado.",cx);
                }
                if self
                    .store
                    .bots
                    .iter()
                    .enumerate()
                    .any(|(i, b)| Some(i) != *id && b.current.profile.handle == handle)
                {
                    return self.warn("Este identificador já está em uso.", cx);
                }
                let profile = Profile {
                    name,
                    handle,
                    role,
                    instructions,
                    memory,
                    ..(**draft).clone()
                };
                if let Some(id) = *id {
                    if self.jobs.iter().any(|j| j.involves(id)) {
                        return self.warn("Aguarde o fim da tarefa para alterar o perfil.", cx);
                    }
                    self.store.bots[id].revise(profile);
                    self.page = Page::Chat;
                } else {
                    self.store.bots.push(Bot::new(profile));
                    self.select(Target::Direct(self.store.bots.len() - 1), window, cx);
                }
            }
            Editor::Room {
                id,
                name,
                members,
                collection,
                ..
            } => {
                let name = name.text(cx);
                if members.is_empty() || name.is_empty() {
                    return self.warn("Informe um nome e pelo menos um participante.", cx);
                }
                let i = id.unwrap_or(self.store.groups.len());
                if self.jobs.iter().any(|j| j.target == Target::Group(i)) {
                    return self.warn("Aguarde a tarefa do grupo terminar.", cx);
                }
                if let Some(g) = self.store.groups.get_mut(i) {
                    g.name = name;
                    g.members = members.clone();
                    self.store.paused_chains.retain_mut(|chain| {
                        if chain.target == Target::Group(i) {
                            chain.next.retain(|m| members.contains(m));
                            !chain.next.is_empty()
                        } else {
                            true
                        }
                    });
                } else {
                    self.store.groups.push(Group {
                        name,
                        members: members.clone(),
                        collection: *collection,
                        thread: vec![],
                    });
                }
                self.select(Target::Group(i), window, cx);
            }
            Editor::Eval { id, fields } => {
                if self.jobs.iter().any(|j| j.involves(self.focus)) {
                    return self.warn("Aguarde o fim da execução antes de mudar os critérios.", cx);
                }
                let [name, task, required, forbidden, limit] =
                    fields.each_ref().map(|f| f.text(cx));
                let split = |s: String| {
                    s.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                };
                let max_tools = if limit.is_empty() {
                    None
                } else if let Ok(n) = limit.parse::<usize>() {
                    Some(n)
                } else {
                    return self.warn("Use um limite inteiro, maior ou igual a zero.", cx);
                };
                if task.is_empty() || name.is_empty() {
                    return self.warn("Preencha o nome e o pedido da avaliação.", cx);
                }
                let case = Case {
                    id: *id,
                    name,
                    task,
                    required: split(required),
                    forbidden: split(forbidden),
                    max_tools,
                };
                self.store.bots[self.focus].save_case(case);
                self.page = Page::Evals;
            }
        }
        self.editor = None;
        self.notice = None;
        self.changed(cx);
    }

    pub(super) fn preview(&self) -> Option<Look> {
        match &self.editor {
            Some(Editor::Profile { draft, .. }) => Some(draft.look),
            _ => None,
        }
    }

    fn room_controls(&self, form: &Editor, cx: &Context<Self>) -> Div {
        let body = v_flex().gap_3().pb_4();
        let Editor::Room {
            id,
            name,
            members,
            collection,
            search,
            ..
        } = form
        else {
            return body;
        };
        let q = search.read(cx).value().to_lowercase();
        let filtered: Vec<_> = self
            .store
            .bots
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                let p = &b.current.profile;
                q.is_empty() || p.name.to_lowercase().contains(&q) || p.handle.contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        let description = if *collection {
            "Organiza perfis. Cada conversa permanece privada."
        } else {
            "Os participantes recebem o contexto recente da sala quando forem acionados."
        };
        let mut body = body
            .child(heading(
                if id.is_some() {
                    "Editar grupo"
                } else {
                    "Novo grupo"
                },
                cx,
            ))
            .child(name.render("Nome", cx));
        if id.is_none() {
            let kinds = ["Sala", "Coleção"].into_iter().enumerate().map(|(i, t)| {
                action(
                    cx,
                    ("kind", i),
                    t,
                    *collection == (i == 1),
                    move |this, _, cx| {
                        if let Some(Editor::Room { collection, .. }) = &mut this.editor {
                            *collection = i == 1;
                            cx.notify();
                        }
                    },
                )
            });
            body = body.child(h_flex().gap_2().children(kinds));
        }
        let participants = uniform_list(
            "participants",
            filtered.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row| this.member_row(filtered[row], cx))
                    .collect()
            }),
        );
        body.child(note(description, cx))
            .child(campo::label(
                format!("Participantes · {}", members.len()),
                cx,
            ))
            .child(Input::new(search))
            .child(participants.h(px(236.)).w_full())
    }

    fn member_row(&self, i: usize, cx: &Context<Self>) -> Div {
        let p = &self.store.bots[i].current.profile;
        let active = matches!(&self.editor,Some(Editor::Room{members,..}) if members.contains(&i));
        h_flex().h(px(34.)).child(action(
            cx,
            ("member", i),
            format!("{}  @{}", p.name, p.handle),
            active,
            move |this, _, cx| {
                if let Some(Editor::Room { members, .. }) = &mut this.editor {
                    if members.contains(&i) {
                        members.retain(|m| *m != i);
                    } else {
                        members.push(i);
                    }
                    cx.notify();
                }
            },
        ))
    }

    pub(super) fn editor_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let body = v_flex().gap_3().pb_4();
        let Some(form) = &self.editor else {
            return body;
        };
        let body = match form {
            Editor::Profile { .. } => return self.profile_sheet(window, cx),
            Editor::Room { .. } => self.room_controls(form, cx),
            Editor::Eval { id, fields } => {
                let title = if *id == 0 {
                    "Nova avaliação"
                } else {
                    "Editar avaliação"
                };
                let help = "O pedido usa uma sessão nova no projeto, sem histórico da sala. Só o avaliador recebe as regras.";
                let limit =
                    "O limite é medido após a execução. Ele não bloqueia o uso das ferramentas.";
                let labels = [
                    "Nome",
                    "Pedido",
                    "Deve incluir · separe por vírgulas",
                    "Não pode conter · separe por vírgulas",
                    "Máximo de chamadas de ferramenta · opcional",
                ];
                body.child(heading(title, cx))
                    .child(note(help, cx))
                    .children(fields.iter().zip(labels).map(|(f, l)| f.render(l, cx)))
                    .child(note(limit, cx))
            }
        };
        v_flex()
            .min_h_0()
            .flex_1()
            .child(
                v_flex()
                    .id("edit-bot")
                    .child(body.flex_none())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4(),
            )
            .child(
                h_flex()
                    .flex_none()
                    .p_3()
                    .border_t_1()
                    .border_color(aurora::borda(cx))
                    .justify_end()
                    .gap_2()
                    .child(action(cx, "discard", "Cancelar", false, |this, _, cx| {
                        this.page = if matches!(this.editor, Some(Editor::Eval { .. })) {
                            Page::Evals
                        } else {
                            Page::Chat
                        };
                        this.editor = None;
                        this.notice = None;
                        cx.notify();
                    }))
                    .child(action(cx, "save", "Salvar", true, |this, w, cx| {
                        this.save_editor(w, cx)
                    })),
            )
    }
}
