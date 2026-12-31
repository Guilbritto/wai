//! A session's face: a small character that tells it apart and shows how it is. The session's id
//! picks one of twelve looks, its state the expression, and it moves only while the session works.
//! The pictures are in `assets/faces`, beside the script that draws them.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::h_flex;
use gpui_kit::*;
use image::imageops::{self, FilterType};
use image::{Frame, ImageFormat, Rgba, RgbaImage};

use crate::chat::{ChatSession, TurnState};
use crate::lifecycle::Lifecycle;
use crate::{motion, pr};

/// A face's expression, in the order of a look's stills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mood {
    Idle,
    Work,
    Ask,
    Done,
    Error,
}

impl Mood {
    /// The mood of what the session's row says: `sidebar::detail`, then `sidebar::pr_line`.
    pub(crate) fn of(session: &ChatSession) -> Self {
        let m = &session.model;
        let pr = session.pr.as_ref().map(pr::row);
        match (&m.lifecycle, &m.state) {
            (Lifecycle::Snoozed { .. }, _) => Self::Idle,
            (Lifecycle::Active, TurnState::Working) => Self::Work,
            (Lifecycle::Active, TurnState::NeedsYou) => Self::Ask,
            (Lifecycle::Active, TurnState::Error(_)) => Self::Error,
            // At rest, the row says how its pull request stands.
            _ if pr.is_some_and(|pr| pr.tone == pr::Tone::Red) => Self::Error,
            (Lifecycle::Active, TurnState::Idle) if m.done || m.plan_written => Self::Done,
            _ => Self::Idle,
        }
    }
}

struct Look {
    /// One per `Mood`, 128 px square.
    stills: [&'static [u8]; 5],
    /// At work: `FRAMES` of 96 px, side by side. The last one leads back to the first.
    strip: &'static [u8],
}

/// How many frames a strip has.
const FRAMES: usize = 16;

/// How long each shows, in milliseconds.
const STEP: u64 = 100;

macro_rules! picture {
    ($look:literal, $of:literal) => {
        include_bytes!(concat!("../assets/faces/", $look, "_", $of, ".webp"))
    };
}

macro_rules! looks {
    ($($look:literal),*) => {
        [$(Look {
            stills: [
                picture!($look, "idle"),
                picture!($look, "work"),
                picture!($look, "ask"),
                picture!($look, "done"),
                picture!($look, "error"),
            ],
            strip: picture!($look, "strip"),
        }),*]
    };
}

/// A session's look is a place in this list: a new order or length gives every session another
/// face.
static LOOKS: [Look; 12] = looks![
    "atlas", "jade", "violeta", "pessego", "quill", "echo", "nevoa", "star", "nautilus", "bell",
    "lagoon", "orchid"
];

/// The place of `seed`'s look in `LOOKS`. FNV-1a, spelled out: the standard library's hashers may
/// give another number in the next version of Rust.
fn look(seed: &str) -> usize {
    let hash = (seed.bytes()).fold(14_695_981_039_346_656_037, |hash: u64, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(1_099_511_628_211)
    });
    (hash % LOOKS.len() as u64) as usize
}

/// A look's stills or its strip (`true`), and the side they are drawn at, in device pixels.
type Shot = (usize, bool, u32);

/// What all faces share.
#[derive(Default)]
struct Faces {
    /// Each made once, when a face first needs it, and kept; `None` meanwhile.
    pictures: HashMap<Shot, Option<Arc<RenderImage>>>,
    /// When the first face moved: the frames count from here.
    start: Option<Instant>,
    /// The moving faces drawn since the last step, to draw again at the next one. A timer runs
    /// only while there are any.
    moving: Vec<Entity<Moving>>,
}

impl Global for Faces {}

/// A moving face as a view of its own: telling it to redraw takes along what holds it (a list's
/// cached row too) and no one else.
struct Moving;

/// The face of `seed` (a session's id), `size` px square. Words beside it say the state, so it
/// has no name of its own. Until its picture is ready the square is empty.
pub(crate) fn face(seed: &str, mood: Mood, size: f32, cx: &App) -> AnyElement {
    let look = look(seed);
    let moves = mood == Mood::Work && !motion::reduced() && !cx.reduce_motion();
    canvas(
        move |bounds, window, cx| {
            let side = (size * window.scale_factor()).round() as u32;
            let seen = window.content_mask().bounds.intersects(&bounds);
            if moves
                && seen
                && window.is_window_active()
                && let Some(strip) = picture((look, true, side), cx)
            {
                return Some((strip, step(look, window, cx)));
            }
            picture((look, false, side), cx).map(|stills| (stills, mood as usize))
        },
        |bounds, picture, window, _| {
            if let Some((picture, frame)) = picture {
                let corners = Corners::default();
                (window.paint_image(bounds, bounds, corners, picture, frame, false)).ok();
            }
        },
    )
    .flex_none()
    .size(px(size))
    .into_any_element()
}

/// The first three of `faces`, each over the last by a third, for a project's row.
pub(crate) fn pile(faces: &[(SharedString, Mood)], size: f32, cx: &App) -> AnyElement {
    let faces = faces.iter().take(3).enumerate().map(|(k, (seed, mood))| {
        let lap = if k == 0 { 0. } else { size / 3. };
        (div().flex_none().ml(px(-lap))).child(face(seed, *mood, size, cx))
    });
    h_flex().flex_none().children(faces).into_any_element()
}

/// The frame a moving face of `look` is at now. The face is drawn again at the next one: the first
/// to ask starts the wait, so the clock stops by itself when no face moves.
fn step(look: usize, window: &mut Window, cx: &mut App) -> usize {
    let face = cx.new(|_| Moving);
    window.set_view_id(face.entity_id());
    let now = cx.background_executor().now();
    let faces = cx.default_global::<Faces>();
    let gone = (now - *faces.start.get_or_insert(now)).as_millis() as u64;
    faces.moving.push(face);
    if faces.moving.len() == 1 {
        let wait = Duration::from_millis(STEP - gone % STEP);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            cx.update(|cx| {
                for face in std::mem::take(&mut cx.default_global::<Faces>().moving) {
                    cx.notify(face.entity_id());
                }
            });
        })
        .detach();
    }
    // Two looks side by side do not sway as one.
    ((gone / STEP) as usize + look * 5) % FRAMES
}

/// The picture of `shot`, if it is ready. The first to ask has it made, off this thread.
fn picture(shot: Shot, cx: &mut App) -> Option<Arc<RenderImage>> {
    let pictures = &mut cx.default_global::<Faces>().pictures;
    if let Some(picture) = pictures.get(&shot) {
        return picture.clone();
    }
    pictures.insert(shot, None);
    cx.spawn(async move |cx| {
        let picture = cx.background_spawn(async move { make(shot) }).await;
        cx.update(|cx| {
            (cx.default_global::<Faces>().pictures).insert(shot, Some(picture));
            // Cached rows too.
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

/// The five stills or the sixteen frames, at the size they are drawn at: gpui's own shrinking has
/// jagged edges.
fn make((look, strip, side): Shot) -> Arc<RenderImage> {
    let frames = match strip {
        true => cut(LOOKS[look].strip),
        false => LOOKS[look].stills.map(read).into(),
    };
    let frames = frames.into_iter().map(|f| Frame::new(shrink(f, side)));
    Arc::new(RenderImage::new(frames.collect::<Vec<_>>()))
}

fn read(bytes: &[u8]) -> RgbaImage {
    let picture = image::load_from_memory_with_format(bytes, ImageFormat::WebP);
    picture.expect("a picture of assets/faces").into_rgba8()
}

/// The frames of a strip.
fn cut(strip: &[u8]) -> Vec<RgbaImage> {
    let strip = read(strip);
    let side = strip.height();
    (0..strip.width() / side)
        .map(|k| imageops::crop_imm(&strip, k * side, 0, side, side).to_image())
        .collect()
}

/// `image` as gpui draws it (BGRA, the colour not multiplied by the alpha), `side` px square. The
/// alpha weighs the colours while they mix, or a see-through pixel would darken the edge.
fn shrink(mut image: RgbaImage, side: u32) -> RgbaImage {
    for Rgba([r, g, b, a]) in image.pixels_mut() {
        for c in [r, g, b] {
            *c = ((u32::from(*c) * u32::from(*a) + 127) / 255) as u8;
        }
    }
    let mut image = imageops::resize(&image, side, side, FilterType::CatmullRom);
    for Rgba([r, g, b, a]) in image.pixels_mut() {
        let a = u32::from(*a).max(1);
        let full = |c: u8| ((u32::from(c) * 255 + a / 2) / a).min(255) as u8;
        (*r, *g, *b) = (full(*b), full(*g), full(*r));
    }
    image
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::prelude::*;
    use gpui_kit::{
        Bounds, Context, Entity, Pixels, StyleRefinement, TestAppContext, VisualTestContext,
        Window, div, px, size,
    };
    use image::{Rgba, RgbaImage};
    use wai_settings::{Check, CheckStatus, PrState, PullRequest};

    use super::{FRAMES, Faces, LOOKS, Mood, STEP, cut, face, look, make, pile, read, shrink};
    use crate::chat::model::{ScriptAsk, ScriptKind};
    use crate::chat::{ChatItem, ChatSession, TurnState};
    use crate::lifecycle::Lifecycle;
    use crate::motion;
    use crate::sidebar::tests::{asking, request, row_words, with_sessions};
    use crate::workspace::tests::wait_until;

    /// These ids have had these faces since the first release with faces: neither may change.
    #[test]
    fn a_session_keeps_its_face() {
        let looks = [
            ("", 5),
            ("a", 4),
            ("session-1", 1),
            ("7f3c2a10-5b1e-4c8d-9a6f-0e2d4b6c8a01", 6),
            ("019b5e6e-71c4-7d20-8f0a-3c9e5d1b2f77", 1),
            ("ses_5Kq9ZtRw2mXb7NcV3hJd8fGs1a", 4),
        ];
        for (seed, at) in looks {
            assert_eq!(look(seed), at, "{seed:?}");
        }
    }

    #[test]
    fn every_look_is_used_about_as_often() {
        let mut n = 1u64;
        let mut random = || {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            n
        };
        let uuids: Vec<_> = (0..12_000)
            .map(|_| format!("{:016x}{:016x}", random(), random()))
            .collect();
        let counted: Vec<_> = (0..12_000).map(|k| format!("session-{k}")).collect();
        for ids in [uuids, counted] {
            let mut used = [0; LOOKS.len()];
            ids.iter().for_each(|id| used[look(id)] += 1);
            assert!(used.iter().all(|n| (900..1100).contains(n)), "{used:?}");
        }
    }

    /// The words of a session's row and the mood of its face, in each state a session can be in.
    #[gpui_kit::test]
    fn the_mood_is_what_the_row_says(cx: &mut TestAppContext) {
        let (workspace, cx) = with_sessions(1, cx);
        let session = workspace.read_with(cx, |w, _| w.sessions[0].clone());
        wait_until(cx, "the resume to end", |cx| {
            session.read_with(cx, |s, _| s.model.state == TurnState::Idle)
        });
        let mut says = |set: fn(&mut ChatSession)| {
            session.update(cx, |s, cx| {
                s.model.state = TurnState::Idle;
                s.model.lifecycle = Lifecycle::Active;
                (s.model.done, s.model.plan_written) = (false, false);
                s.model.waiting.clear();
                s.pr = None;
                set(s);
                cx.notify();
            });
            cx.run_until_parked();
            (row_words(0, cx), session.read_with(cx, |s, _| Mood::of(s)))
        };
        let row = |words: &str, mood| (words.to_string(), mood);
        // What needs the user.
        let edit = says(|s| s.model.on_permission(request("Write", true, None)));
        assert_eq!(edit, row("Wants to edit notes.md", Mood::Ask));
        let run = says(|s| s.model.on_permission(request("Run ls", false, None)));
        assert_eq!(run, row("Wants approval: Run ls", Mood::Ask));
        let question = says(|s| s.model.on_question(asking("Which one?")));
        assert_eq!(question, row("Asks: Which one?", Mood::Ask));
        let setup = says(|s| {
            s.model.state = TurnState::NeedsYou;
            s.model.waiting.push(ChatItem::ScriptAsk(ScriptAsk {
                kind: ScriptKind::Setup,
                agent: "fake".into(),
                command: "make".into(),
                block: String::new(),
                answered: None,
            }));
        });
        assert_eq!(setup, row("Waiting to run setup", Mood::Ask));
        let waits = says(|s| s.model.state = TurnState::NeedsYou);
        assert_eq!(waits, row("Waiting for you…", Mood::Ask));
        // What runs, and what failed.
        let works = says(|s| s.model.state = TurnState::Working);
        assert_eq!(works, row("Thinking…", Mood::Work));
        let exited = says(|s| s.model.state = TurnState::Error("exit 1".into()));
        let words = "Agent exited, restart to continue";
        assert_eq!(exited, row(words, Mood::Error));
        // What is done and not looked at yet.
        let finished = says(|s| s.model.done = true);
        assert_eq!(finished, row("Finished", Mood::Done));
        let plan = says(|s| s.model.plan_written = true);
        assert_eq!(plan, row("Plan written", Mood::Done));
        // The rest.
        assert_eq!(says(|_| {}), row("Idle", Mood::Idle));
        let marked = says(|s| {
            s.model.done = true;
            s.model.lifecycle = Lifecycle::Done;
        });
        assert_eq!(marked, row("Marked as done", Mood::Idle));
        let (words, mood) = says(|s| {
            s.model.done = true;
            s.model.lifecycle = Lifecycle::Snoozed {
                until: crate::lifecycle::unix_now() + 3600,
                at: 0,
            };
        });
        assert!(words.starts_with("Until "), "{words}");
        assert_eq!(mood, Mood::Idle);
        // A row at rest says how its pull request stands.
        fn failed() -> PullRequest {
            PullRequest {
                number: 7,
                checks: vec![Check {
                    name: "test".into(),
                    status: CheckStatus::Failed,
                    ..Default::default()
                }],
                ..Default::default()
            }
        }
        let checks = says(|s| {
            s.model.done = true;
            s.pr = Some(failed());
        });
        assert_eq!(checks, row("Checks failed on #7", Mood::Error));
        let mends = says(|s| {
            s.model.state = TurnState::Working;
            s.pr = Some(failed());
        });
        assert_eq!(mends, row("Thinking…", Mood::Work));
        let merged = says(|s| {
            s.model.done = true;
            s.pr = Some(PullRequest {
                number: 7,
                state: PrState::Merged,
                ..Default::default()
            });
        });
        assert_eq!(merged, row("Merged in #7", Mood::Done));
    }

    /// How far apart two pictures are, a mean over what they show.
    fn apart(a: &RgbaImage, b: &RgbaImage) -> f64 {
        let seen = |p: &Rgba<u8>| p.0.map(|c| f64::from(c) * f64::from(p[3]) / 255.);
        let each = a.pixels().zip(b.pixels()).map(|(a, b)| {
            let (a, b) = (seen(a), seen(b));
            (0..4).map(|c| (a[c] - b[c]).abs()).sum::<f64>()
        });
        each.sum::<f64>() / f64::from(a.width() * a.height())
    }

    #[test]
    fn every_look_has_its_stills_and_a_strip_that_loops() {
        for (k, look) in LOOKS.iter().enumerate() {
            let stills = look.stills.map(read);
            for still in &stills {
                assert_eq!(still.dimensions(), (128, 128), "look {k}");
                assert_eq!(still.get_pixel(0, 0)[3], 0, "look {k}: nothing around it");
                assert_eq!(still.get_pixel(64, 64)[3], 255, "look {k}: a body");
            }
            for (a, b) in [
                (0, 1),
                (0, 2),
                (0, 3),
                (0, 4),
                (1, 2),
                (1, 4),
                (2, 3),
                (3, 4),
            ] {
                assert!(apart(&stills[a], &stills[b]) > 0.5, "look {k}: {a} is {b}");
            }
            let frames = cut(look.strip);
            assert_eq!(frames.len(), FRAMES, "look {k}");
            assert!(frames.iter().all(|f| f.dimensions() == (96, 96)));
            let step = |at: usize| apart(&frames[at], &frames[(at + 1) % FRAMES]);
            let widest = (0..FRAMES - 1).map(step).fold(0., f64::max);
            assert!(step(FRAMES - 1) <= widest, "look {k} jumps at its end");
            assert!((0..FRAMES).all(|at| step(at) > 0.), "look {k} stands still");
        }
    }

    /// Half red, half see-through: where they meet the red gets thinner, and takes nothing of the
    /// colour that nobody sees.
    #[test]
    fn an_edge_keeps_its_colour() {
        let image = RgbaImage::from_fn(64, 64, |x, _| match x < 33 {
            true => Rgba([255, 0, 0, 255]),
            false => Rgba([0, 255, 0, 0]),
        });
        let image = shrink(image, 32);
        assert_eq!(image.dimensions(), (32, 32));
        let edge = image.pixels().filter(|p| (32..224).contains(&p[3]));
        let edge: Vec<_> = edge.collect();
        assert_eq!(edge.len(), 32, "a column of them");
        for Rgba([b, g, r, _]) in edge {
            assert!(*r > 250 && *g == 0 && *b == 0, "bgra {b} {g} {r}");
        }
    }

    #[test]
    fn a_picture_has_the_size_it_is_drawn_at() {
        for (strip, frames) in [(false, 5), (true, FRAMES)] {
            let picture = make((0, strip, 56));
            assert_eq!(picture.frame_count(), frames);
            for frame in 0..frames {
                let side = picture.size(frame).map(i32::from);
                assert_eq!(side, size(56, 56));
            }
        }
    }

    /// A row of a list with faces of 32 px, and how often it was drawn.
    struct Row {
        faces: Vec<(&'static str, Mood)>,
        drawn: usize,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.drawn += 1;
            let faces = (self.faces.iter()).map(|(seed, mood)| face(seed, *mood, 32., cx));
            let faces = div().flex().children(faces);
            (div().flex().items_start()).child(faces.debug_selector(|| "faces".into()))
        }
    }

    /// Draws its rows as the session list does: each a view that is kept until it is told to
    /// redraw.
    struct List(Vec<Entity<Row>>);

    impl Render for List {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let slot = StyleRefinement::default().w_full().h(px(44.));
            let rows = self.0.iter().map(|row| row.clone().cached(slot.clone()));
            div().size_full().children(rows)
        }
    }

    /// A list in the window in front, a row for each of `rows`, once its pictures are made.
    fn list<'a>(
        rows: &[&[(&'static str, Mood)]],
        cx: &'a mut TestAppContext,
    ) -> (Entity<List>, &'a mut VisualTestContext) {
        assert!(!motion::reduced(), "with Reduce Motion on, no face moves");
        let (list, cx) = cx.add_window_view(|window, cx| {
            window.activate_window();
            let row = |faces: &&[_]| Row {
                faces: faces.to_vec(),
                drawn: 0,
            };
            List(rows.iter().map(|faces| cx.new(|_| row(faces))).collect())
        });
        cx.run_until_parked();
        (list, cx)
    }

    /// Lets `n` steps of the clock pass.
    fn steps(n: usize, cx: &mut VisualTestContext) {
        let time = Duration::from_millis(STEP) * n as u32;
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    /// How many faces wait for the next step. None: no timer runs.
    fn moving(cx: &mut VisualTestContext) -> usize {
        cx.read_global(|faces: &Faces, _| faces.moving.len())
    }

    /// How often each row was drawn.
    fn drawn(list: &Entity<List>, cx: &mut VisualTestContext) -> Vec<usize> {
        list.read_with(cx, |list, cx| {
            list.0.iter().map(|row| row.read(cx).drawn).collect()
        })
    }

    #[gpui_kit::test]
    fn a_working_face_moves_and_only_its_row_is_drawn_again(cx: &mut TestAppContext) {
        let rows: [&[_]; 2] = [&[("a", Mood::Work)], &[("b", Mood::Idle)]];
        let (list, cx) = list(&rows, cx);
        let told = Rc::new(Cell::new(false));
        cx.update(|_, cx| {
            let told = told.clone();
            cx.observe(&list, move |_, _| told.set(true)).detach()
        });
        let strip =
            cx.read_global(|faces: &Faces, _| faces.pictures[&(look("a"), true, 64)].clone());
        let strip = strip.expect("a strip");
        let all = |cx: &mut VisualTestContext| {
            cx.update(|window, _| window.has_image_atlas_entry(&strip))
        };
        let before = drawn(&list, cx);
        steps(FRAMES - 2, cx);
        assert!(!all(cx), "one frame of the loop is still to come");
        steps(1, cx);
        assert!(all(cx), "every frame was drawn");
        assert_eq!(drawn(&list, cx), [before[0] + FRAMES - 1, before[1]]);
        assert!(!told.get(), "what is around the rows heard of it");
    }

    /// The row, the header and a card show the same face at once.
    #[gpui_kit::test]
    fn one_face_moves_in_many_places(cx: &mut TestAppContext) {
        let twice: &[_] = &[("a", Mood::Work), ("a", Mood::Work)];
        let (list, cx) = list(&[twice, &[("a", Mood::Work)]], cx);
        let before = drawn(&list, cx);
        steps(3, cx);
        assert_eq!(moving(cx), 3);
        assert_eq!(drawn(&list, cx), [before[0] + 3, before[1] + 3]);
        let made = cx.read_global(|faces: &Faces, _| faces.pictures.len());
        assert_eq!(made, 2, "its stills and its strip, once each");
    }

    #[gpui_kit::test]
    fn the_clock_stops_when_nothing_works(cx: &mut TestAppContext) {
        let (list, cx) = list(&[&[("a", Mood::Work)]], cx);
        steps(2, cx);
        assert_eq!(moving(cx), 1);
        let row = list.read_with(cx, |list, _| list.0[0].clone());
        row.update(cx, |row, cx| {
            row.faces[0].1 = Mood::Done;
            cx.notify();
        });
        steps(1, cx);
        assert_eq!(moving(cx), 0);
        let before = drawn(&list, cx);
        steps(10, cx);
        assert_eq!(drawn(&list, cx), before);
    }

    #[gpui_kit::test]
    fn the_clock_stops_in_a_window_behind(cx: &mut TestAppContext) {
        let (list, cx) = list(&[&[("a", Mood::Work)]], cx);
        cx.deactivate_window();
        steps(1, cx);
        assert_eq!(moving(cx), 0);
        let before = drawn(&list, cx);
        steps(10, cx);
        assert_eq!(drawn(&list, cx), before);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert_eq!(moving(cx), 1, "it goes on where the window is back");
    }

    #[gpui_kit::test]
    fn reduced_motion_shows_the_still(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let (list, cx) = list(&[&[("a", Mood::Work)]], cx);
        let before = drawn(&list, cx);
        steps(10, cx);
        assert_eq!((moving(cx), drawn(&list, cx)), (0, before));
        cx.read_global(|faces: &Faces, _| {
            let made: Vec<_> = faces.pictures.keys().copied().collect();
            assert_eq!(made, [(look("a"), false, 64)], "a strip is not even read");
        });
    }

    #[gpui_kit::test]
    fn a_face_out_of_sight_stands_still(cx: &mut TestAppContext) {
        let mut rows: Vec<&[_]> = vec![&[("b", Mood::Idle)]; 60];
        rows[59] = &[("a", Mood::Work)];
        let (list, cx) = list(&rows, cx);
        assert_eq!(moving(cx), 0);
        list.update(cx, |list, cx| {
            list.0.rotate_right(1);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(moving(cx), 1, "in sight it moves");
    }

    fn bounds_of(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.debug_bounds(id).expect("drawn")
    }

    #[gpui_kit::test]
    fn a_face_has_its_room_before_its_picture(cx: &mut TestAppContext) {
        let moods = [Mood::Idle, Mood::Work, Mood::Ask, Mood::Done, Mood::Error];
        let row = Row {
            faces: moods.map(|mood| ("a", mood)).into(),
            drawn: 0,
        };
        let window = cx.add_window(|_, _| row);
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        let stills = |cx: &mut VisualTestContext| {
            cx.read_global(|faces: &Faces, _| faces.pictures[&(look("a"), false, 64)].clone())
        };
        assert!(stills(cx).is_none());
        let before = bounds_of("faces", cx);
        assert_eq!(before.size, size(px(5. * 32.), px(32.)));
        cx.run_until_parked();
        let stills = stills(cx).expect("the stills");
        assert!(cx.update(|window, _| window.has_image_atlas_entry(&stills)));
        assert_eq!(bounds_of("faces", cx), before);
    }

    #[gpui_kit::test]
    fn a_pile_shows_three_a_third_over_each_other(cx: &mut TestAppContext) {
        struct Piles;
        impl Render for Piles {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let faces = ["a", "b", "c", "d"].map(|seed| (seed.into(), Mood::Idle));
                let pile = |id: &'static str, n: usize| {
                    let pile = pile(&faces[..n], 30., cx);
                    div().flex().child(
                        (div().flex_none())
                            .debug_selector(move || id.into())
                            .child(pile),
                    )
                };
                div().children([pile("none", 0), pile("one", 1), pile("four", 4)])
            }
        }
        let (_, cx) = cx.add_window_view(|_, _| Piles);
        let mut wide = |id| f32::from(bounds_of(id, cx).size.width);
        assert_eq!((wide("none"), wide("one"), wide("four")), (0., 30., 70.));
    }
}
