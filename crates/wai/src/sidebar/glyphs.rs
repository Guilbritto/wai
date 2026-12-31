//! The status glyphs: a session's and a subagent's.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::*;
use wai_agent::SubagentState;

use super::Detail;
use crate::aurora;
use crate::chat::TurnState;

/// How faint an idle subagent's glyph is.
pub(super) const IDLE_GLYPH_OPACITY: f32 = 0.6;

/// A session's state as a glyph (the mockup's `.st`, 18 px): a spinner while it works, a hand on
/// a `brasa` disc while it needs the user, a check on a green one when done, a cross on a red
/// one when it failed, a ring with a dot at its centre when nothing runs.
pub(crate) fn status_glyph(
    state: &TurnState,
    done: bool,
    spinning: &Entity<Spinning>,
    cx: &App,
) -> Div {
    let disc = |fill, name| disc_glyph(fill, name, cx);
    match state {
        TurnState::Working => glyph_box().child(spinning.clone()),
        TurnState::NeedsYou => disc(aurora::brasa(cx), Lucide::Hand),
        TurnState::Error(_) => disc(aurora::erro(cx), Lucide::X),
        TurnState::Idle if done => disc(aurora::ok(cx), Lucide::Check),
        TurnState::Idle => ring_glyph(cx).child(idle_dot(cx)),
    }
}

/// A session row's state in a word: its face's name aloud. The lifecycle and the turn's outcome
/// first, else the turn's state.
pub(super) fn state_name(detail: &Detail, state: &TurnState) -> &'static str {
    match (detail, state) {
        (Detail::Until(_), _) => "Snoozed",
        (Detail::MarkedDone, _) => "Done",
        (Detail::Question { .. }, _) => "Question",
        (Detail::PlanWritten, _) => "Plan written",
        (Detail::Finished(_), _) => "Finished",
        (_, TurnState::Working) => "Working",
        (_, TurnState::NeedsYou) => "Needs you",
        (_, TurnState::Error(_)) => "Error",
        (_, TurnState::Idle) => "Idle",
    }
}

/// What a subagent row's glyph draws: the one mapping from state to glyph, colour role and
/// opacity, used by the subagent rows and the fold row alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SubGlyph {
    /// The spinner in the running colour.
    Spinner,
    /// The hand on the signal colour.
    Hand,
    /// A ring with a dot at its centre.
    Idle,
    /// The fold row's: the idle ring, muted.
    Fold,
}

impl SubGlyph {
    pub(super) fn of(state: SubagentState, idle: bool) -> Self {
        match state {
            SubagentState::NeedsYou => Self::Hand,
            _ if idle => Self::Idle,
            _ => Self::Spinner,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Spinner => "Running",
            Self::Hand => "Needs you",
            Self::Idle | Self::Fold => "Idle",
        }
    }

    pub(super) fn opacity(self) -> f32 {
        match self {
            Self::Fold => IDLE_GLYPH_OPACITY,
            _ => 1.,
        }
    }

    /// The palette role that colours it: the spinner, the disc or the ring.
    pub(super) fn tone(self, cx: &App) -> Hsla {
        match self {
            Self::Spinner => aurora::ceu(cx),
            Self::Hand => aurora::brasa(cx),
            Self::Idle | Self::Fold => aurora::borda_forte(cx),
        }
    }

    pub(super) fn draw(self, key: usize, spinning: &Entity<Spinning>, cx: &App) -> Div {
        let mark = |id: &'static str| div().id((id, key)).test_support();
        match self {
            Self::Spinner => glyph_box().child(mark("sub-glyph-spinner").child(spinning.clone())),
            Self::Hand => disc_glyph(self.tone(cx), Lucide::Hand, cx),
            Self::Idle | Self::Fold => ring_glyph(cx)
                .opacity(self.opacity())
                .child(mark("sub-glyph-dot").child(idle_dot(cx))),
        }
    }
}

/// A status glyph's mark on a `fill` disc.
pub(crate) fn disc_glyph(fill: Hsla, name: Lucide, cx: &App) -> Div {
    let mark = Icon::new(name)
        .size(px(11.))
        .text_color(aurora::on_boreal(cx));
    glyph_box().bg(fill).child(mark)
}

/// The working spinner as a view of its own: each frame of its turn redraws only it, not the
/// workspace around it. One serves every glyph; no two of them may share a parent element id.
pub(crate) struct Spinning;

impl Render for Spinning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Spinner::new().xsmall().color(aurora::ceu(cx))
    }
}

pub(super) fn ring_glyph(cx: &App) -> Div {
    glyph_box().border_1().border_color(aurora::borda_forte(cx))
}

/// What an idle glyph has at the centre of its ring.
fn idle_dot(cx: &App) -> Div {
    (div().size(px(7.))).rounded_full().bg(aurora::nevoa(cx))
}

pub(crate) fn glyph_box() -> Div {
    div()
        .flex_none()
        .size(px(18.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
}
