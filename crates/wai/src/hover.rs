//! What shows while the pointer rests on something: a tool's peek, a session's card. It opens
//! after a short rest, sooner beside one already open, and stays while the pointer is on the card.
//! One `Hover` per surface, so two cards never stand side by side.

use std::time::Duration;

use gpui_kit::{Context, Task};

/// Milliseconds the pointer rests before a card opens, opens while another is open, and closes.
#[derive(Clone, Copy)]
pub(crate) struct Waits {
    pub(crate) open: u64,
    pub(crate) next: u64,
    pub(crate) close: u64,
}

/// What the pointer is on: the control that opens a card, or the card itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Part {
    Anchor,
    Card,
}

pub(crate) struct Hover<K> {
    waits: Waits,
    /// Where the pointer is.
    over: Option<(K, Part)>,
    shown: Option<K>,
    /// Ends the wait: `shown` then follows `over`.
    wait: Option<Task<()>>,
}

impl<K: Clone + PartialEq + 'static> Hover<K> {
    pub(crate) fn new(waits: Waits) -> Self {
        Self {
            waits,
            over: None,
            shown: None,
            wait: None,
        }
    }

    /// Whose card shows.
    pub(crate) fn shown(&self) -> Option<&K> {
        self.shown.as_ref()
    }

    /// What the pointer is on, its card open or not.
    pub(crate) fn part(&self) -> Option<Part> {
        self.over.as_ref().map(|(_, part)| *part)
    }

    /// For `on_hover` of `key`'s control and of its card: `over` is its flag.
    pub(crate) fn hovered(&mut self, key: K, part: Part, over: bool, cx: &mut Context<Self>) {
        let at = (key, part);
        match over {
            true => self.over = Some(at),
            // The next one's "enter" may come before this one's "leave".
            false if self.over.as_ref() == Some(&at) => self.over = None,
            false => return,
        }
        let key = self.over.as_ref().map(|(key, _)| key);
        if key == self.shown.as_ref() {
            return self.wait = None;
        }
        let wait = match (key, &self.shown) {
            (Some(_), None) => self.waits.open,
            (Some(_), Some(_)) => self.waits.next,
            (None, _) => self.waits.close,
        };
        self.wait = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            this.update(cx, |this, cx| {
                this.shown = this.over.as_ref().map(|(key, _)| key.clone());
                cx.notify();
            })
            .ok();
        }));
    }

    /// At once, and not again until the pointer moves to something else: a click, a scroll, Esc.
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.wait = None;
        if self.shown.take().is_some() {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{AppContext as _, Entity, TestAppContext};

    use super::{Hover, Part, Waits};

    fn hover(cx: &mut TestAppContext) -> Entity<Hover<u8>> {
        let waits = Waits {
            open: 200,
            next: 70,
            close: 260,
        };
        cx.new(|_| Hover::new(waits))
    }

    fn at(hover: &Entity<Hover<u8>>, key: u8, part: Part, over: bool, cx: &mut TestAppContext) {
        hover.update(cx, |h, cx| h.hovered(key, part, over, cx));
    }

    /// Whose card shows once `ms` more have passed.
    fn after(hover: &Entity<Hover<u8>>, ms: u64, cx: &mut TestAppContext) -> Option<u8> {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
        hover.read_with(cx, |h, _| h.shown().copied())
    }

    #[gpui_kit::test]
    fn opens_after_a_rest_and_sooner_beside_an_open_one(cx: &mut TestAppContext) {
        let h = hover(cx);
        at(&h, 1, Part::Anchor, true, cx);
        assert_eq!(after(&h, 190, cx), None);
        assert_eq!(after(&h, 20, cx), Some(1));
        at(&h, 1, Part::Anchor, false, cx);
        at(&h, 2, Part::Anchor, true, cx);
        assert_eq!(after(&h, 60, cx), Some(1));
        assert_eq!(after(&h, 20, cx), Some(2));
    }

    #[gpui_kit::test]
    fn passing_over_opens_nothing(cx: &mut TestAppContext) {
        let h = hover(cx);
        at(&h, 1, Part::Anchor, true, cx);
        after(&h, 100, cx);
        at(&h, 1, Part::Anchor, false, cx);
        assert_eq!(after(&h, 1_000, cx), None);
    }

    #[gpui_kit::test]
    fn stays_while_the_pointer_is_on_the_card(cx: &mut TestAppContext) {
        let h = hover(cx);
        at(&h, 1, Part::Anchor, true, cx);
        after(&h, 200, cx);
        at(&h, 1, Part::Anchor, false, cx);
        assert_eq!(after(&h, 200, cx), Some(1));
        at(&h, 1, Part::Card, true, cx);
        assert_eq!(after(&h, 1_000, cx), Some(1));
        at(&h, 1, Part::Card, false, cx);
        assert_eq!(after(&h, 260, cx), None);
    }

    /// gpui tells the new place before the old one, or after it: both ways the pointer is on 2.
    #[gpui_kit::test]
    fn a_late_leave_does_not_close_the_next_one(cx: &mut TestAppContext) {
        let h = hover(cx);
        at(&h, 1, Part::Anchor, true, cx);
        after(&h, 200, cx);
        at(&h, 2, Part::Anchor, true, cx);
        at(&h, 1, Part::Anchor, false, cx);
        assert_eq!(after(&h, 70, cx), Some(2));
        at(&h, 2, Part::Card, true, cx);
        at(&h, 2, Part::Anchor, false, cx);
        assert_eq!(after(&h, 1_000, cx), Some(2));
    }

    #[gpui_kit::test]
    fn close_is_at_once_and_ends_a_wait(cx: &mut TestAppContext) {
        let h = hover(cx);
        at(&h, 1, Part::Anchor, true, cx);
        after(&h, 200, cx);
        h.update(cx, |h, cx| h.close(cx));
        assert_eq!(after(&h, 1_000, cx), None);
        at(&h, 2, Part::Anchor, true, cx);
        h.update(cx, |h, cx| h.close(cx));
        assert_eq!(after(&h, 1_000, cx), None);
    }
}
