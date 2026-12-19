//! Review: the changes of a session, as a diff pane shows them.

use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::appearance::fonts;
use crate::aurora;
use crate::chat::ChatSession;

pub(crate) mod diff;

pub(crate) const NO_SESSION: &str = "Open a session to review its changes.";
const CLOSE: &str = "Close Review, \u{2318}\u{2325}R";

/// What the pane asks the workspace for.
pub(crate) enum ReviewEvent {
    Close,
    /// Open `path` (absolute) at `line` in the editor.
    #[allow(dead_code)]
    OpenFile {
        path: PathBuf,
        line: u32,
    },
    #[allow(dead_code)]
    Discard,
}

/// Words on screen that a window test can read back by `id`.
fn said(id: impl Into<ElementId>, text: impl Into<SharedString>) -> impl IntoElement + Styled {
    let text: SharedString = text.into();
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .child(text)
}

pub(crate) struct ReviewPane {
    session: Option<Entity<ChatSession>>,
}

impl EventEmitter<ReviewEvent> for ReviewPane {}

impl ReviewPane {
    pub(crate) fn new(
        session: Option<Entity<ChatSession>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self { session }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn session(&self) -> Option<&Entity<ChatSession>> {
        self.session.as_ref()
    }

    pub(crate) fn set_session(
        &mut self,
        session: Option<Entity<ChatSession>>,
        cx: &mut Context<Self>,
    ) {
        if self.session == session {
            return;
        }
        self.session = session;
        cx.notify();
    }
}

impl Render for ReviewPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = Button::new("review-close")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip(CLOSE)
            .accessibility_label(CLOSE)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Close)));
        let header = h_flex()
            .flex_none()
            .justify_between()
            .px_4()
            .py_3()
            .child(
                said("review-title", "Review")
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx)),
            )
            .child(close);
        v_flex()
            .size_full()
            .child(header)
            .when(self.session.is_none(), |el| {
                el.child(
                    said("review-note", NO_SESSION)
                        .px_4()
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(aurora::nevoa(cx)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use wai_settings::Settings;

    use super::{NO_SESSION, ReviewEvent, ReviewPane};
    use crate::app;
    use crate::workspace::tests::click;
    use gpui_kit::Entity;

    fn bare_pane(cx: &mut TestAppContext) -> (Entity<ReviewPane>, &mut VisualTestContext) {
        cx.update(|cx| app::init(&Settings::default(), cx));
        cx.add_window_view(|window, cx| ReviewPane::new(None, window, cx))
    }

    #[gpui_kit::test]
    fn rev_no_session_reads_open_a_session(cx: &mut TestAppContext) {
        let (_pane, cx) = bare_pane(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label("Review");
            window.find_by_label(NO_SESSION);
        });
    }

    #[gpui_kit::test]
    fn rev_close_button_emits_close(cx: &mut TestAppContext) {
        let (pane, cx) = bare_pane(cx);
        let closed = Rc::new(RefCell::new(0));
        cx.update(|_, cx| {
            let closed = closed.clone();
            cx.subscribe(&pane, move |_, event: &ReviewEvent, _| {
                if matches!(event, ReviewEvent::Close) {
                    *closed.borrow_mut() += 1;
                }
            })
            .detach()
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label("Close Review, \u{2318}\u{2325}R");
        });
        click("review-close", cx);
        assert_eq!(*closed.borrow(), 1);
    }
}
