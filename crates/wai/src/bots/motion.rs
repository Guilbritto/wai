//! Motion shared by the Bots pages, after WAI-V4.html: the `--ease` curve and `.rise` (each child
//! of a `.rise` block fades in and rises 4 px over 260 ms, 40 ms after the one before).
use std::sync::OnceLock;
use std::time::Duration;

use gpui_kit::*;

/// `.rise>*{animation:rise .26s var(--ease) both}`.
pub(super) const RISE: Duration = Duration::from_millis(260);
/// The delay between two children of one `.rise` block (`animationDelay = i * 40ms`).
pub(super) const RISE_STEP: Duration = Duration::from_millis(40);
/// `@keyframes rise{from{opacity:0;transform:translateY(4px)}}`.
const RISE_SHIFT: f32 = 4.;

/// `--ease: cubic-bezier(.2,.7,.2,1)`, the prototype's curve for nearly every transition.
pub(super) fn ease(t: f32) -> f32 {
    cubic_bezier(0.2, 0.7, 0.2, 1., t)
}

/// A CSS `cubic-bezier(x1,y1,x2,y2)` at time `t`: solves x(s) = t, returns y(s).
pub(super) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let bez = |a: f32, b: f32, s: f32| {
        let u = 1. - s;
        3. * u * u * s * a + 3. * u * s * s * b + s * s * s
    };
    let slope = |a: f32, b: f32, s: f32| {
        let u = 1. - s;
        3. * u * u * a + 6. * u * s * (b - a) + 3. * s * s * (1. - b)
    };
    let mut s = t;
    for _ in 0..8 {
        let dx = bez(x1, x2, s) - t;
        let d = slope(x1, x2, s);
        if dx.abs() < 1e-5 || d.abs() < 1e-6 {
            break;
        }
        s = (s - dx / d).clamp(0., 1.);
    }
    bez(y1, y2, s)
}

/// macOS "Reduce motion", read once: the pages then appear without rising.
pub(super) fn reduced() -> bool {
    static REDUCED: OnceLock<bool> = OnceLock::new();
    *REDUCED.get_or_init(crate::motion::reduced)
}

/// The `index`th child of a `.rise` block: it fades in and rises 4 px, `index` × 40 ms late. The
/// animation replays whenever `id` is drawn again after a frame without it (a page opened anew).
pub(super) fn rise<E>(id: impl Into<ElementId>, index: usize, el: E) -> AnyElement
where
    E: IntoElement + Styled + 'static,
{
    rise_after(id, RISE_STEP * index as u32, el)
}

pub(crate) fn rise_after<E>(id: impl Into<ElementId>, delay: Duration, el: E) -> AnyElement
where
    E: IntoElement + Styled + 'static,
{
    if reduced() {
        return el.into_any_element();
    }
    let delay = delay.as_secs_f32();
    let run = RISE.as_secs_f32();
    let total = delay + run;
    el.with_animation(
        id,
        Animation::new(Duration::from_secs_f32(total)),
        move |el, d| {
            let t = ease(((d * total - delay) / run).clamp(0., 1.));
            el.relative().top(px(RISE_SHIFT * (1. - t))).opacity(t)
        },
    )
    .into_any_element()
}

/// Fades in over `ms` milliseconds using `--ease`, matching `.isl-pop`, `.menu`, and `.scrim`.
pub(super) fn fade<E>(id: impl Into<ElementId>, ms: u64, el: E) -> AnyElement
where
    E: IntoElement + Styled + 'static,
{
    if reduced() {
        return el.into_any_element();
    }
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(ms)).with_easing(ease),
        |el, t| el.opacity(t),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::ease;

    #[test]
    fn ease_ends_where_css_does() {
        assert!(ease(0.).abs() < 1e-4);
        assert!((ease(1.) - 1.).abs() < 1e-4);
        // cubic-bezier(.2,.7,.2,1) is well past half way at a quarter of the time.
        assert!(ease(0.25) > 0.6);
    }
}
