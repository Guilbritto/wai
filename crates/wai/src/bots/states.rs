//! 21 · Estados e casos de borda (`#estados`): every state a bot can be in, with its gesture and
//! badge, and a laboratory that shows one live.
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::Bots;
use super::avatar::{Mood, live, with_seal};
use super::model::Look;
use crate::appearance::fonts;
use crate::aurora as a;

/// The laboratory's choice: a bot and a state, plus the page's own "Movimento reduzido".
#[derive(Default)]
pub(super) struct Lab {
    bot: usize,
    state: usize,
    reduced: bool,
    pub scroll: ScrollHandle,
}

impl Lab {
    #[cfg_attr(not(feature = "demo"), allow(dead_code))]
    /// `<bot>:<state id>` from a demo step (`0:fail`).
    pub fn pick(&mut self, spec: &str) {
        let mut parts = spec.split(':');
        self.bot = parts.next().and_then(|b| b.parse().ok()).unwrap_or(0);
        self.state = parts
            .next()
            .and_then(|s| LAB_STATES.iter().position(|(id, ..)| *id == s))
            .unwrap_or(0);
    }
}

/// `LABST` and `LABD`: id, mood, name, "O astro", "O selo", "Quando". `{vida}` is the astro's own
/// motion.
const LAB_STATES: [(&str, Mood, &str, &str, &str, &str); 9] = [
    (
        "idle",
        Mood::Idle,
        "Livre",
        "Só o astro, vivo do jeito dele: {vida}. Quando o cursor chega perto, a ocular se inclina para você.",
        "Nenhum.",
        "Nada em andamento. Ele espera a próxima tarefa ou automação.",
    ),
    (
        "work",
        Mood::Work,
        "Trabalhando",
        "O satélite dá a volta em 14 segundos, com um rastro curto, e passa por trás do disco. O objeto fica mais vivo enquanto ele trabalha.",
        "O spinner em céu, igual ao das sessões.",
        "Executando uma tarefa, uma automação ou um auxiliar.",
    ),
    (
        "read",
        Mood::Read,
        "Lendo",
        "O satélite anda duas vezes mais rápido enquanto ele lê o que você mandou.",
        "O mesmo spinner.",
        "Logo depois de você escrever para ele.",
    ),
    (
        "need",
        Mood::Ask,
        "Precisa de você",
        "A mira laranja trava sobre o astro: as quatro marcas fecham, seguram e soltam um pouco. Ele acompanha o cursor de qualquer lugar da tela.",
        "A mão em brasa. Só este estado usa laranja.",
        "Um pedido, uma pergunta ou uma permissão espera você.",
    ),
    (
        "wait",
        Mood::Wait,
        "Esperando",
        "O satélite estaciona na órbita tracejada e o astro escurece um pouco.",
        "A ampulheta, que vira de tempos em tempos.",
        "Esperando um evento, uma resposta ou um prazo.",
    ),
    (
        "setup",
        Mood::Setup,
        "Em configuração",
        "A órbita tracejada gira devagar e a cor fica mais baixa até a primeira conversa terminar.",
        "O brilho.",
        "Recém-criado, antes de terminar a primeira conversa.",
    ),
    (
        "paused",
        Mood::Pause,
        "Pausado",
        "Eclipse: uma sombra cobre o astro e deixa só uma lua fina. Ele para de se mexer e não nota o cursor.",
        "A pausa.",
        "Pausado por você ou pelo limite do orçamento. Eventos que chegam são descartados.",
    ),
    (
        "fail",
        Mood::Error,
        "Falhou",
        "O objeto para, perde a cor e treme de vez em quando.",
        "O X em erro.",
        "A última execução falhou. Fica assim até você abrir a execução.",
    ),
    (
        "done",
        Mood::Done,
        "Concluiu",
        "Um anel claro se abre quando ele termina, e o astro volta a viver normalmente.",
        "O check em ok.",
        "Terminou uma tarefa que você pediu. Some quando você vê o resultado.",
    ),
];

/// `STS`: the cards of "O astro e o estado" (the candidate card has no native counterpart).
const CARDS: [(&str, Mood, &str, &str); 11] = [
    (
        "work",
        Mood::Work,
        "Trabalhando",
        "O satélite dá a volta em 14 s, com um rastro curto, e passa por trás do disco.",
    ),
    (
        "need",
        Mood::Ask,
        "Precisa de você",
        "A mira laranja trava sobre o astro. Só este estado usa laranja.",
    ),
    (
        "wait",
        Mood::Wait,
        "Esperando",
        "O satélite estaciona na órbita tracejada.",
    ),
    (
        "idle",
        Mood::Idle,
        "Livre",
        "Só o astro, com o movimento próprio dele.",
    ),
    (
        "read",
        Mood::Read,
        "Lendo",
        "O satélite anda duas vezes mais rápido.",
    ),
    (
        "done",
        Mood::Done,
        "Concluiu",
        "Um anel claro ao terminar e o selo verde.",
    ),
    (
        "setup",
        Mood::Setup,
        "Em configuração",
        "Órbita tracejada que gira devagar e a cor mais baixa.",
    ),
    (
        "paused",
        Mood::Pause,
        "Pausado",
        "Eclipse: só uma lua fina fica acesa. Eventos são descartados.",
    ),
    (
        "fail",
        Mood::Error,
        "Falhou",
        "O objeto para, perde a cor e treme de vez em quando.",
    ),
    (
        "broke",
        Mood::Broke,
        "Sem agente",
        "Eclipse, e o selo diz o que falta.",
    ),
    (
        "work need",
        Mood::Ask,
        "Combinado",
        "Trabalhando e precisando de você: a mira vence.",
    ),
];

/// What each mesh is in the sky (`AST` and `LIFEN`): the astro's name and how it moves.
const ASTROS: [(&str, &str); 5] = [
    ("Plêiades", "as estrelas do aglomerado cintilam"),
    ("Albireo", "as duas estrelas cintilam fora de compasso"),
    ("Rodamoinho", "os braços giram devagar"),
    ("Andrômeda", "o disco balança"),
    ("Sombrero", "o disco balança"),
];
fn astro(look: Look) -> (&'static str, &'static str) {
    ASTROS[look.shape as usize % ASTROS.len()]
}

fn serif(cx: &App, size: f32) -> Div {
    div()
        .font_family(super::cards::serif(cx))
        .font_weight(FontWeight::NORMAL)
        .text_size(fonts::ui(cx, size))
}

/// The sky behind the laboratory: still, faint stars (`stars(400,356,80,5)`).
fn stars() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let mut seed = 5u32;
            let mut next = move || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as f32 / 16777216.
            };
            for _ in 0..80 {
                let (x, y, r, o) = (next(), next(), next() * 0.6 + 0.3, next() * 0.3 + 0.08);
                let at = bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
                let rect = Bounds::new(at, size(px(r * 2.), px(r * 2.)));
                window.paint_quad(fill(rect, white().opacity(o)).corner_radii(px(r)));
            }
        },
    )
    .absolute()
    .size_full()
}

impl Bots {
    pub(super) fn states(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let bots: Vec<(String, Look)> = self
            .store
            .bots
            .iter()
            .map(|b| (b.current.profile.name.clone(), b.current.profile.look))
            .collect();
        let lab_bot = self.states.bot.min(bots.len() - 1);
        let lab_state = self.states.state.min(LAB_STATES.len() - 1);
        let still = self.states.reduced;
        let (name, look) = bots[lab_bot].clone();
        let (_, mood, state_name, astro_text, seal_text, when_text) = LAB_STATES[lab_state];
        let (astro_name, motion) = astro(look);
        let cut_lab = a::noite(cx);

        // The title row and the "Movimento reduzido" switch.
        let on = still;
        let switch = div()
            .id("reduced-motion")
            .role(Role::Switch)
            .cursor_pointer()
            .w(px(30.))
            .h(px(18.))
            .rounded(px(9.))
            .relative()
            .bg(if on {
                a::boreal(cx)
            } else {
                a::vidro_forte(cx)
            })
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(px(if on { 15. } else { 3. }))
                    .size(px(12.))
                    .rounded_full()
                    .bg(a::tinta_2(cx)),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.states.reduced = !this.states.reduced;
                cx.notify();
            }));
        let head = h_flex()
            .items_end()
            .gap(px(24.))
            .child(
                v_flex()
                    .flex_1()
                    .child(serif(cx, 52.).line_height(px(52.)).child("Estados"))
                    .child(
                        div()
                            .mt(px(10.))
                            .max_w(px(640.))
                            .text_size(fonts::ui(cx, 15.))
                            .text_color(a::nevoa(cx))
                            .child("Tudo que um bot pode estar, e o que a interface diz quando algo sai do normal. Cada gesto do astro corresponde a um verbo que o bot está fazendo de verdade, e o selo é o mesmo das sessões do wai."),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(10.))
                    .text_size(fonts::ui(cx, 13.))
                    .text_color(a::nevoa(cx))
                    .child(switch)
                    .child("Movimento reduzido"),
            );

        // The laboratory: the stage on the left, the pickers and descriptions on the right.
        let stage = v_flex()
            .relative()
            .flex_none()
            .w(px(400.))
            .h(px(356.))
            .rounded(px(12.))
            .bg(a::noite(cx))
            .border_1()
            .border_color(a::borda(cx))
            .overflow_hidden()
            .items_center()
            .justify_center()
            .gap(px(50.))
            .child(stars())
            .child(div().relative().mt(px(14.)).child(with_seal(
                live("lab-face", 168., look, mood, still, window, cx),
                168.,
                mood,
                cut_lab,
                cx,
            )))
            .child(
                h_flex()
                    .relative()
                    .items_baseline()
                    .gap(px(7.))
                    .text_size(fonts::ui(cx, 13.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                    .child(
                        serif(cx, 14.)
                            .italic()
                            .text_color(a::tinta_2(cx))
                            .child(astro_name),
                    )
                    .child(
                        div()
                            .text_color(a::nevoa_2(cx))
                            .child(format!("· {}", state_name.to_lowercase())),
                    ),
            );

        let chip = |id: ElementId, on: bool, cx: &App| {
            h_flex()
                .id(id)
                .cursor_pointer()
                .h(px(30.))
                .px(px(11.))
                .rounded(px(8.))
                .gap(px(7.))
                .border_1()
                .border_color(a::borda_forte(cx))
                .bg(if on {
                    a::vidro_forte(cx)
                } else {
                    a::noite_2(cx)
                })
                .text_size(fonts::ui(cx, 12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { a::tinta(cx) } else { a::tinta_2(cx) })
        };
        let label = |text: &'static str, cx: &App| {
            div()
                .mb(px(8.))
                .text_size(fonts::ui(cx, 12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(a::nevoa_2(cx))
                .child(text)
        };
        let bot_chips =
            h_flex()
                .flex_wrap()
                .gap(px(6.))
                .mb(px(18.))
                .children(bots.iter().enumerate().map(|(i, (n, l))| {
                    let face = self.thumbs.get(*l, window);
                    chip(("lab-bot", i).into(), i == lab_bot, cx)
                        .pl(px(7.))
                        .child(img(face).size(px(18.)))
                        .child(n.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.states.bot = i;
                            cx.notify();
                        }))
                }));
        let state_chips = h_flex().flex_wrap().gap(px(6.)).mb(px(18.)).children(
            LAB_STATES.iter().enumerate().map(|(i, s)| {
                chip(("lab-state", i).into(), i == lab_state, cx)
                    .child(s.2)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.states.state = i;
                        cx.notify();
                    }))
            }),
        );
        let row = |key: &'static str, body: AnyElement, cx: &App| {
            h_flex()
                .w_full()
                .items_start()
                .gap(px(12.))
                .text_size(fonts::ui(cx, 13.))
                .line_height(px(20.))
                .child(
                    div()
                        .w(px(76.))
                        .flex_none()
                        .pt(px(1.))
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(a::nevoa_2(cx))
                        .child(key),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(a::tinta_2(cx))
                        .child(body),
                )
        };
        let seal_body = h_flex()
            .gap(px(7.))
            .items_center()
            .children(mood.seal().map(|kind| {
                let bs = super::avatar::badge_size(62.).unwrap_or(19.);
                super::avatar::seal(kind, bs, a::noite(cx).opacity(0.), cx)
            }))
            .child(seal_text)
            .into_any_element();
        let details = v_flex()
            .w_full()
            .gap(px(10.))
            .pt(px(14.))
            .border_t_1()
            .border_color(a::borda(cx))
            .child(row(
                "O astro",
                astro_text.replace("{vida}", motion).into_any_element(),
                cx,
            ))
            .child(row("O selo", seal_body, cx))
            .child(row("Quando", when_text.into_any_element(), cx));
        let controls = v_flex()
            .flex_1()
            .min_w_0()
            .child(label("Bot", cx))
            .child(bot_chips)
            .child(label("Estado", cx))
            .child(state_chips)
            .child(details);
        let lab = v_flex()
            .w_full()
            .child(
                serif(cx, 30.)
                    .line_height(px(33.))
                    .mb(px(6.))
                    .child("Laboratório"),
            )
            .child(
                div()
                    .mb(px(18.))
                    .text_size(fonts::ui(cx, 14.))
                    .text_color(a::nevoa(cx))
                    .child("Escolha um bot e um estado. Passe o mouse no astro e clique nele."),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_stretch()
                    .gap(px(28.))
                    .child(stage)
                    .child(controls),
            );

        // "O astro e o estado": the first bot in every state, 56 px and alive.
        let (_, first) = bots[0].clone();
        let cards =
            div()
                .grid()
                .w_full()
                .grid_cols(6)
                .gap(px(12.))
                .children(
                    CARDS
                        .iter()
                        .enumerate()
                        .map(|(i, (id, mood, title, text))| {
                            let face =
                                live(("state-face", i), 56., first, *mood, still, window, cx);
                            v_flex()
                                .min_w_0()
                                .items_center()
                                .gap(px(6.))
                                .px(px(12.))
                                .pt(px(18.))
                                .pb(px(14.))
                                .rounded(px(10.))
                                .bg(a::noite(cx))
                                .border_1()
                                .border_color(a::borda(cx))
                                .text_center()
                                .child(
                                    div()
                                        .h(px(84.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(with_seal(face, 56., *mood, a::noite(cx), cx)),
                                )
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(*title),
                                )
                                .child(
                                    div()
                                        .text_size(fonts::ui(cx, 11.))
                                        .line_height(px(16.))
                                        .text_color(a::nevoa_2(cx))
                                        .child(*text),
                                )
                                .child(
                                    div()
                                        .font_family(fonts::chat_code_family(cx))
                                        .text_size(fonts::ui(cx, 11.))
                                        .text_color(a::nevoa_2(cx))
                                        .child(format!("s-{}", id.replace(' ', " s-"))),
                                )
                        }),
                );
        let gallery = v_flex()
            .child(
                serif(cx, 30.)
                    .line_height(px(33.))
                    .mb(px(6.))
                    .child("O astro e o estado"),
            )
            .child(div().h(px(16.)))
            .child(cards);

        div()
            .id("states-page")
            .track_scroll(&self.states.scroll)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .px(px(72.))
                    .pt(px(36.))
                    .pb(px(72.))
                    .gap(px(36.))
                    .child(head)
                    .child(lab)
                    .child(gallery),
            )
            .into_any_element()
    }
}
