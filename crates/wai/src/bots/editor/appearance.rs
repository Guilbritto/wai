//! Ephemeral appearance drafts and synchronized comparison. Only the selected
//! material is saved by the profile editor.
use super::Editor;
use crate::aurora;
use crate::bots::{
    Bots,
    avatar::{Mood, Portrait, Thumbnails},
    model::Look,
    view::{action, note},
};
use gpui_kit::component::{
    h_flex,
    slider::{SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Appearance,
    Details,
    Compare,
}

pub(in crate::bots) struct Appearance {
    pub(super) section: Section,
    pub(super) original: Look,
    pub(super) other: Look,
    pub(super) slider: Entity<SliderState>,
    _slider_events: Subscription,
    pub(super) portraits: [Entity<Portrait>; 2],
    mood: Mood,
    sequence: Option<Task<()>>,
}

pub(super) fn refraction(look: Look) -> u8 {
    look.refraction
        .unwrap_or((look.finish.min(3) as f32 * 100. / 3.).round() as u8)
}

impl Appearance {
    pub(super) fn new(look: Look, defaults: Look, mood: Mood, cx: &mut Context<Bots>) -> Self {
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(refraction(look) as f32)
        });
        let events = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(value) = event
                && let Some(Editor::Profile { draft, .. }) = &mut this.editor
                && !draft.look.satin
            {
                draft.look.refraction = Some(value.start().round() as u8);
                cx.notify();
            }
        });
        Self {
            section: Section::Appearance,
            original: defaults,
            other: Look {
                satin: !look.satin,
                ..look
            },
            slider,
            _slider_events: events,
            portraits: std::array::from_fn(|_| cx.new(|_| Portrait::default())),
            mood,
            sequence: None,
        }
    }
    pub(super) fn select(&mut self, section: Section) {
        self.section = section;
        self.sequence = None;
    }
    fn toggle_sequence(&mut self, cx: &mut Context<Bots>) {
        if self.sequence.take().is_some() {
            return;
        }
        self.sequence = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(2400))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        if let Some(Editor::Profile { style, .. }) = &mut this.editor {
                            style.mood = next_mood(style.mood);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
}
fn next_mood(m: Mood) -> Mood {
    match m {
        Mood::Idle => Mood::Work,
        Mood::Work => Mood::Listen,
        Mood::Listen => Mood::Ask,
        Mood::Ask => Mood::Done,
        Mood::Done => Mood::Error,
        Mood::Error => Mood::Pause,
        Mood::Pause | Mood::Read | Mood::Wait | Mood::Setup | Mood::Broke => Mood::Idle,
    }
}

pub(super) fn comparison(
    look: Look,
    style: &Appearance,
    thumbs: &mut Thumbnails,
    window: &mut Window,
    cx: &mut Context<Bots>,
) -> Div {
    let size = (f32::from(window.viewport_size().height) * 0.46)
        .min(f32::from(window.viewport_size().width) * 0.4)
        .min(355.);
    let mut pair = h_flex()
        .flex_1()
        .min_h_0()
        .rounded(px(12.))
        .border_1()
        .border_color(aurora::borda(cx))
        .bg(aurora::noite(cx));
    for satin in [false, true] {
        let current = look.satin == satin;
        let variant = if current { look } else { style.other };
        let portrait = &style.portraits[satin as usize];
        portrait.update(cx, |p, cx| p.set(variant, style.mood, cx));
        let mini = thumbs.get_mood(variant, style.mood, window);
        let samples = h_flex()
            .items_end()
            .gap_4()
            .children([20., 36., 56.].map(|size| {
                v_flex()
                    .items_center()
                    .gap_1()
                    .child(img(mini.clone()).size(px(size)))
                    .child(note(format!("{size} px"), cx))
            }));
        pair = pair.child(
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .when(satin, |el| el.border_l_1().border_color(aurora::borda(cx)))
                .child(div().size(px(size)).child(portrait.clone()))
                .child(samples)
                .child(action(
                    cx,
                    ("pick-material", satin as usize),
                    if satin { "Cetim" } else { "Vidro" },
                    current,
                    move |this, w, cx| this.choose_material(satin, w, cx),
                )),
        );
    }
    let controls = h_flex()
        .justify_center()
        .gap_2()
        .flex_wrap()
        .child(
            action(
                cx,
                "cycle-mood",
                style.mood.label(),
                false,
                |this, _, cx| {
                    if let Some(Editor::Profile { style, .. }) = &mut this.editor {
                        style.sequence = None;
                        style.mood = next_mood(style.mood);
                        cx.notify();
                    }
                },
            )
            .tooltip("Próximo estado"),
        )
        .child(action(
            cx,
            "sequence",
            if style.sequence.is_some() {
                "Parar"
            } else {
                "Ver sequência"
            },
            false,
            |this, _, cx| {
                if let Some(Editor::Profile { style, .. }) = &mut this.editor {
                    style.toggle_sequence(cx);
                    cx.notify();
                }
            },
        ))
        .child(action(cx, "back-editor", "Voltar", false, |this, _, cx| {
            this.change_section(Section::Appearance, cx)
        }));
    v_flex()
        .flex_1()
        .min_h_0()
        .gap_3()
        .child(pair)
        .child(controls)
}
