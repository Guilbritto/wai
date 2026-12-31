//! Meshes from the V4 study. One animated portrait, with the same lighting and
//! projection for library thumbnails. No WebView or browser permission required.
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui_kit::component::Icon;
use gpui_kit::*;
use image::{Frame, RgbaImage};

use super::model::Look;
use crate::appearance::colors::{BOT_MATERIALS, BOT_TRIMS};
use crate::aurora as a;

/// What a bot is doing (`bst()` in the prototype). Each one has a gesture, a badge (`selo`) and a
/// label; the 3D face only has seven poses, so `face` folds the rest into them (`mapState`).
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mood {
    #[default]
    Idle,
    Listen,
    Work,
    Ask,
    Done,
    Error,
    Pause,
    /// Reading what the owner sent: same gesture as `Work`.
    Read,
    /// Waiting for an event, an answer or a deadline: the idle face with an hourglass.
    Wait,
    /// Just created, before the first conversation ends: the idle face with a spark.
    Setup,
    /// A tool is missing on this Mac: the error face, with a plug.
    Broke,
}
/// The badge on a bot's face (`BADGE` in the prototype).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Seal {
    Need,
    Fail,
    Broke,
    Done,
    Wait,
    Paused,
    Setup,
    Work,
}
impl Mood {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Livre",
            Self::Listen => "Conversando",
            Self::Work => "Trabalhando",
            Self::Read => "Lendo",
            Self::Ask => "Precisa de você",
            Self::Wait => "Esperando",
            Self::Setup => "Em configuração",
            Self::Done => "Concluiu",
            Self::Error => "Falhou",
            Self::Broke => "Sem agente",
            Self::Pause => "Pausado",
        }
    }
    /// The pose the 3D face takes (`mapState` in v4Faces.ts).
    pub fn face(self) -> Self {
        match self {
            Self::Read => Self::Work,
            Self::Wait | Self::Setup => Self::Idle,
            Self::Broke => Self::Error,
            m => m,
        }
    }
    /// The badge `badgeOf` draws on this state's face.
    pub fn seal(self) -> Option<Seal> {
        Some(match self {
            Self::Ask => Seal::Need,
            Self::Error => Seal::Fail,
            Self::Broke => Seal::Broke,
            Self::Done => Seal::Done,
            Self::Pause => Seal::Paused,
            Self::Wait => Seal::Wait,
            Self::Setup => Seal::Setup,
            Self::Work | Self::Read | Self::Listen => Seal::Work,
            Self::Idle => return None,
        })
    }
}

const W: usize = 65;
const H: usize = 33;
type Vec3 = [f32; 3];
struct Mesh {
    eyes: Vec3,
    surfaces: Vec<Vec<(Vec3, Vec3)>>,
}
static MESHES: LazyLock<Vec<Mesh>> = LazyLock::new(|| {
    let mut data = include_bytes!("../../assets/bots/mesh.bin")
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]));
    (0..10)
        .map(|_| {
            let count = data.next().unwrap_or(0).clamp(0, 16);
            let mut vec3 = || std::array::from_fn(|_| data.next().unwrap_or(0) as f32 / 16384.);
            Mesh {
                eyes: vec3(),
                surfaces: (0..count)
                    .map(|_| (0..W * H).map(|_| (vec3(), vec3())).collect())
                    .collect(),
            }
        })
        .collect()
});

fn color(n: u32) -> Vec3 {
    [16, 8, 0].map(|shift| ((n >> shift) & 255) as f32 / 255.)
}
fn bell(x: f32, k: f32) -> f32 {
    (-x * x * k).exp()
}
// Same nine channels as the original actor. Their order is the destructuring in
// Pose::new. Interpolate the body and eyes together so a handoff has one gesture.
type Expression = [f32; 9];

impl Mood {
    fn expression(self) -> Expression {
        // Energy, rise, lean, turn, eye lift, aperture, width, dimming, attention.
        match self.face() {
            Self::Idle => [0.12, 0., -0.06, -0.1, 0., 1., 1., 0., 0.],
            Self::Listen => [0.44, 0.03, 0.11, 0.08, 0.018, 1.2, 1., 0., 1.],
            Self::Work => [0.86, -0.08, -0.13, -0.17, -0.105, 0.72, 1.1, 0., 0.],
            Self::Ask => [0.16, 0., 0.018, 0.02, 0., 1., 1., 0., 0.83],
            Self::Done => [0.12, 0.065, 0.13, 0.14, 0.035, 0.52, 1.22, 0., 0.65],
            Self::Error => [0.07, -0.034, -0.16, 0.04, -0.024, 0.81, 1.2, 0.32, 0.7],
            Self::Pause => [0., -0.125, -0.2, -0.14, -0.068, 0.155, 1.54, 1., 0.],
            _ => unreachable!(),
        }
    }
}

fn smooth(low: f32, high: f32, value: f32) -> f32 {
    let x = ((value - low) / (high - low)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn mix(x: f32, y: f32, k: f32) -> f32 {
    x + (y - x) * k
}

struct Motion {
    clock: f32,
    expression: Expression,
    mouse: [f32; 2],
    changed: f32,
    tap: f32,
}

impl Motion {
    fn still(mood: Mood) -> Self {
        Self {
            clock: 0.75,
            expression: mood.expression(),
            mouse: [0.; 2],
            changed: -10.,
            tap: -10.,
        }
    }
    fn advance(&mut self, dt: f32, mood: Mood, target: [f32; 2]) {
        self.clock += dt;
        let amount = 1. - (-8. * dt).exp();
        for (v, to) in self.expression.iter_mut().zip(mood.expression()) {
            *v = mix(*v, to, amount);
        }
        for (v, to) in self.mouse.iter_mut().zip(target) {
            *v = mix(*v, to, 1. - (-5. * dt).exp());
        }
    }
}

struct Pose {
    look: Look,
    mood: Mood,
    size: usize,
    time: f32,
    zoom: f32,
    pitch: (f32, f32),
    yaw: (f32, f32),
    roll: (f32, f32),
    stretch: [f32; 2],
    shift: [f32; 2],
    energy: f32,
    pulse: f32,
    attention: f32,
    dim: f32,
    gaze: [f32; 2],
    width: f32,
    opening: f32,
    hue: Vec3,
    tint: Vec3,
    aqua: Vec3,
    violet: Vec3,
    strength: f32,
}

impl Pose {
    fn new(look: Look, mood: Mood, size: usize, motion: Option<&Motion>) -> Self {
        let mood = mood.face();
        let still = Motion::still(mood);
        let moving = motion.is_some() && mood != Mood::Pause;
        let m = motion.unwrap_or(&still);
        let [energy, rise, lean, turn, lift, open, wide, dim, attention] = m.expression;
        let [x, y] = if moving { m.mouse } else { [0., 0.] };
        let t = if moving { m.clock } else { 0.75 };
        let age = t - m.changed;
        let tap = t - m.tap;
        let jump = |s: f32| (9.4 * s).sin() * (-3.75 * s).exp();
        let pulse = if moving {
            jump(tap) * 1.12 + jump(age) * if mood == Mood::Done { 1.4 } else { 0.57 }
        } else {
            0.
        };
        let bob = if moving {
            0.035 * (t * 2.).sin() + 0.013 * (t * 3.7).cos()
        } else {
            0.
        };
        let wave = if moving && mood == Mood::Listen {
            0.54 * (6. * t).sin() + 0.33 * (11. * t).sin() + 0.13 * (19. * t).sin()
        } else {
            0.
        };
        let shake = if moving && mood == Mood::Error {
            0.08 * (31. * age).sin() * (-5. * age).exp()
        } else {
            0.
        };
        let scan = if moving && mood == Mood::Work {
            0.092 * (3.63 * t).sin()
        } else {
            0.
        };
        let blink = |s: f32| bell(s - 0.13, 174.);
        let lid = if moving {
            1. - 0.93 * blink(t % 4.3).max(blink(t % 7.13)).max(blink(tap))
        } else {
            1.
        };
        let activity = if moving { energy } else { 0. };
        let volume = 1. + 0.05 * pulse + 0.045 * wave + activity * 0.024 * (4. * t).cos();
        let zoom = if size <= 80 {
            1.06
        } else if look.satin {
            1.04
        } else {
            0.967
        };
        let hue = color(BOT_MATERIALS[look.satin as usize][look.color as usize % 7]);
        let strength = if look.satin {
            match look.finish {
                0 => 0.,
                3 => 2.,
                _ => 1.,
            }
        } else {
            look.refraction
                .map_or(look.finish.min(3) as f32 / 3., |r| r.min(100) as f32 / 100.)
        };
        let curved = mood == Mood::Done || (look.eyes == 2 && mood != Mood::Pause);
        Self {
            look,
            mood,
            size,
            time: t,
            zoom: zoom * size as f32 / 2.44,
            pitch: (-y * 0.12 + 0.045 * (t * 2.).sin() * activity).sin_cos(),
            yaw: (turn + 0.105 * x + (3. * t).sin() * activity * 0.102).sin_cos(),
            roll: (lean + 0.84 * bob + 0.14 * pulse).sin_cos(),
            stretch: [volume.sqrt().recip(), volume],
            shift: [shake, rise + bob + 0.14 * pulse + 0.024 * wave],
            energy: activity + wave * 0.29,
            pulse,
            attention,
            dim,
            gaze: [
                x * 0.031 + scan * if look.satin { 0.46 } else { 0.84 },
                y * 0.023 + lift * if look.satin { 0.28 } else { 1. },
            ],
            width: wide * if look.eyes == 1 { 1.14 } else { 1. },
            opening: lid
                * if curved { 1. } else { open }
                * match look.eyes {
                    1 => 0.87,
                    3 => 0.65,
                    _ => 1.,
                },
            hue,
            strength,
            tint: [hue[0].powf(1.55), hue[1].powf(1.32), hue[2].powf(1.15)],
            aqua: [
                hue[0] * 0.62,
                (hue[1] + 0.48).min(1.),
                (hue[2] + 0.09).min(1.),
            ],
            violet: [hue[0] + 0.34, hue[1] * 0.74, hue[2] + 0.13],
        }
    }

    // Three's XYZ Euler convention applies roll first. The eyes use this same
    // projection as the surface, including the nonuniform breathing scale.
    fn rotate(&self, [x, y, z]: Vec3) -> Vec3 {
        let (s, c) = self.roll;
        let (x, y) = (c * x - s * y, s * x + c * y);
        let (s, c) = self.yaw;
        let (x, z) = (c * x + s * z, c * z - s * x);
        let (s, c) = self.pitch;
        [x, c * y - s * z, c * z + s * y]
    }
    fn screen(&self, [x, y, z]: Vec3) -> Vec3 {
        let [x, y, z] = self.rotate([x * self.stretch[0], y * self.stretch[1], z]);
        let half = self.size as f32 * 0.5;
        [
            half + self.zoom * (x + self.shift[0]),
            half - self.zoom * (y + self.shift[1]),
            z,
        ]
    }

    fn vertex(&self, (mut p, n): (Vec3, Vec3), u: f32, v: f32, inside: bool) -> Vertex {
        let t = self.time * 1.6;
        let cloth = self.look.satin && !inside;
        let wave = (3. * p[0] + t + 1.3 * p[1]).sin() * 0.56
            + (1.7 * p[0] - 1.4 * t + 3.5 * p[1]).sin() * 0.44;
        let k = if cloth { u } else { v };
        let fade = smooth(0., 0.18, k.min(1. - k));
        let swell = (wave * (0.019 + 0.052 * self.energy) + 0.048 * self.pulse) * fade;
        p[0] += n[0] * swell;
        p[1] += n[1] * swell;
        p[2] += n[2] * swell;
        if cloth {
            p[1] += fade * 0.018 * (p[0] * 4. + t).sin() * (0.7 + self.energy);
            p[2] += (0.031 + 0.06 * self.energy)
                * (u * std::f32::consts::TAU + self.time * 1.43).sin()
                * (u * std::f32::consts::PI).sin();
        }
        p[1] += 0.043 * self.energy * (p[0] * 3. + t * 3.).sin() * (0.55 + p[1] * 0.45);
        let [a, b, c] = self.rotate([
            (n[0] + 0.055 * (t + 3. * p[0]).cos() * (0.48 + self.energy)) / self.stretch[0],
            (n[1] + 0.048 * (t - 4. * p[1]).sin() * (0.48 + self.energy)) / self.stretch[1],
            n[2],
        ]);
        let scale = c.signum() / (a * a + b * b + c * c).max(1e-10).sqrt();
        let normal = [a * scale, b * scale, c * scale];
        let mut rgb = if inside {
            let k = 0.07
                + 0.058 * p[0]
                + 0.28 * (1. - normal[2]).max(0.).powf(1.6)
                + 0.075 * (0.35 - p[1]);
            [
                0.067 + self.hue[0] * k,
                0.057 + self.hue[1] * k,
                0.061 + self.hue[2] * k,
            ]
        } else if cloth {
            self.textile(p, normal, u, v)
        } else {
            self.glass(p, normal, v)
        };
        let grey = rgb[0] * 0.25 + rgb[1] * 0.55 + rgb[2] * 0.2;
        for channel in &mut rgb {
            *channel = 255.
                * (mix(*channel, grey, self.dim * 0.77) * (1. - self.dim * 0.31)
                    + self.pulse * 0.035);
        }
        Vertex {
            p: self.screen(p),
            c: rgb,
        }
    }

    fn textile(&self, [_, y, z]: Vec3, [a, b, c]: Vec3, u: f32, v: f32) -> Vec3 {
        let t = self.time;
        let spec = self.strength;
        let light = (-0.33 * a + 0.82 * b + 0.6 * c) * 0.936;
        let nap = 0.5 + 0.5 * (8. * u - 3. * v + 0.3 * (0.7 * t).sin()).cos();
        let shine = (0.13 * nap
            + 0.38 * (0.397 * a + 0.492 * b + 0.775 * c).max(0.).powi(9)
            + 0.29 * (-0.483 * a + 0.255 * b + 0.837 * c).max(0.).powi(19))
            * (0.3 + spec * 0.76);
        let bright = 0.47 + 0.22 * light + 0.18 * c + 0.07 * y + 0.27 * (1. - c).powi(2);
        let depth = (0.74 + 0.26 * smooth(-0.15, 0.33, z)) * (0.8 + 0.22 * smooth(-0.03, 0.44, z));
        let warm = smooth(-0.18, 0.2, z);
        let luster = 0.08 * nap * bell(z - 0.36, 35.) * spec;
        let weave = spec * (u * 9. + v * 5. + t * 0.6).sin();
        let pearl = if spec > 1. {
            (u * 9. - v * 12. + t * 0.42).sin()
        } else {
            0.
        };
        let k = v.min(1. - v);
        if k == 0. && self.look.trim < 3 {
            let rim = 0.74 + 0.23 * (u * 11.).sin() + 0.34 * c;
            return color(BOT_TRIMS[self.look.trim as usize]).map(|h| h * rim);
        }
        let channel = |i: usize| {
            let base = self.hue[i] * bright + shine * [1., 0.97, 0.94][i];
            base * depth * mix([0.93, 0.81, 0.70][i], 1., warm)
                + luster
                + weave * [0.038, 0.029, 0.02][i]
                + pearl * [0.035, 0.014, 0.09][i]
        };
        [channel(0), channel(1), channel(2)]
    }

    fn glass(&self, [x, y, _]: Vec3, [a, b, c]: Vec3, v: f32) -> Vec3 {
        let t = self.time * 0.88;
        let col = self.strength;
        let edge = (1. - c).clamp(0., 1.);
        let r = ((v - 0.5) * std::f32::consts::PI).cos();
        let outer = smooth(0.77, 1., r);
        let line = 2. * c * (b - 0.47 * a);
        let low = (0.45 * x - y).clamp(0., 1.);
        let base = 0.31 + 0.17 * r * r + 0.38 * low + 0.27 * (1. - col);
        let band = 0.23 * bell(y - 0.4 * x - 0.5 + 0.09 * (0.6 * t + 4. * x).sin(), 28.);
        let rim = (0.17 + 0.41 * col) * bell(r - 0.958 + 0.023 * (t + 4. * x).sin(), 530.);
        let rim_mix = 0.5 + 0.5 * (x * 6. + y * 3.).sin();
        let blend = 0.46 + 0.44 * (5. * y - 0.64 * t + 4. * x).sin();
        let refraction = (0.18 + col * 0.38) * bell(edge - 0.46 - 0.065 * x, 100.);
        let caustic = (0.16 + col * 0.43) * bell(line + 0.67 + 0.15 * t.sin(), 78.) * outer;
        let streak = bell(line - 0.924, 112.) * outer * (0.29 + 0.43 * col);
        let gleam = bell(line - 0.859, 1900.) * outer * 0.80;
        let highlight = |x: f32, y: f32, z: f32, k: i32| (x * a + y * b + z * c).max(0.).powi(k);
        let diffuse = 0.56 * highlight(0.228, 0.554, 0.8, 32);
        let shine = highlight(-0.402, 0.664, 0.634, 148)
            + 0.62 * highlight(-0.664, -0.413, 0.624, 180)
            + 0.74 * highlight(0.586, 0.527, 0.616, 97);
        let fringe = bell(edge - 0.79, 85.) * (0.43 + 0.48 * col);
        let fringe_mix = 0.5 + 0.5 * (8. * y + 0.3 * t).sin();
        let fresnel = edge.powi(5) * (0.86 + self.attention * 0.32);
        let sweep = self.energy * 0.35 * bell(y - 0.35 * x + 0.61 * (t * 2.).sin(), 42.);
        let blue = bell(line + 0.91, 56.) * smooth(0.46, 0.98, r) * col;
        let glow = bell(r - 0.87 + 0.034 * (6. * x + 4. * y + t).sin(), 168.)
            * col
            * (0.7 * (y * 4. + t).sin() - 0.3 * x).max(0.);
        let dip = 0.095 * bell(r - 0.91, 1200.) * col;
        let channel = |i: usize| {
            let (a, v) = (self.aqua[i], self.violet[i]);
            let opal = mix(a, v, blend);
            let base = self.tint[i] * base
                + a * (0.28 + col * 0.29) * low * low
                + self.hue[i] * band
                + mix(a, v, rim_mix) * rim;
            let color = mix(base, base * 0.5 + 0.19 * opal, outer * col)
                + opal * refraction
                + a * caustic
                + [0.57, 0.78, 1.][i] * streak
                + [1., 0.95, 1.][i] * gleam
                + [0.44, 0.36, 0.89][i] * diffuse
                + [0.94, 0.96, 1.][i] * shine
                + mix(a, v, fringe_mix) * fringe
                + [0.82, 0.89, 1.][i] * fresnel
                + self.hue[i] * sweep
                + [0.03, 0.27, 0.42][i] * blue
                + [0.05, 0.45, 0.92][i] * glow;
            color * ([0.95, 1.01, 1.][i] - dip)
        };
        [channel(0), channel(1), channel(2)]
    }
    fn eyes(&self, center: Vec3, image: &mut RgbaImage) {
        let factor = if self.size <= 80 { 1.18 } else { 1. };
        let scale = factor * if self.look.satin { 0.875 } else { 1.13 };
        let arc = self.mood == Mood::Done || (self.look.eyes == 2 && self.mood != Mood::Pause);
        for side in [-1.0_f32, 1.] {
            let slant = match self.look.eyes {
                0 => 0.308,
                3 => side * 0.23,
                4 => -0.32,
                _ => 0.,
            };
            let offset = side * scale * if self.look.satin { 0.112 } else { 0.142 };
            let [x, y, _] = self.screen([
                center[0] + offset + self.gaze[0],
                center[1]
                    + self.gaze[1]
                    + if self.look.eyes == 3 {
                        0.
                    } else {
                        offset * slant
                    },
                center[2] + 0.045,
            ]);
            let angle = slant
                + if self.mood == Mood::Error {
                    side * 0.29
                } else {
                    0.
                };
            let (sn, cs) = angle.sin_cos();
            let [ux, uy, _] = self.rotate([self.stretch[0] * cs, self.stretch[1] * sn, 0.]);
            let [vx, vy, _] = self.rotate([-self.stretch[0] * sn, self.stretch[1] * cs, 0.]);
            let height = (self.opening
                * if side < 0. && self.look.eyes == 0 {
                    1.09
                } else {
                    1.
                })
            .max(0.04);
            let unit = scale * self.zoom;
            let inv = 1. / (unit * (ux * vy - uy * vx));
            let radius = unit * 0.19;
            for j in (y - radius) as u32..((y + radius).ceil() as u32).min(image.height()) {
                for i in (x - radius) as u32..((x + radius).ceil() as u32).min(image.width()) {
                    let (dx, dy) = (i as f32 + 0.5 - x, y - j as f32 - 0.5);
                    let (dx, dy) = (
                        (dx * vy - dy * vx) * inv / self.width,
                        (dy * ux - dx * uy) * inv / height,
                    );
                    let dist = if arc {
                        let q = dx.clamp(-0.069, 0.069);
                        let off = dy - 0.039 + 10.2 * q * q;
                        ((dx - q).powi(2) + off * off / (1. + (20.4 * q).powi(2))).sqrt() - 0.023
                    } else {
                        (dx * dx + (dy.abs() - 0.0575).max(0.).powi(2)).sqrt() - 0.054
                    };
                    let k = (0.5 - dist * unit).clamp(0., 1.);
                    if k > 0. {
                        let dst = &mut image.get_pixel_mut(i, j).0;
                        for (v, col) in dst.iter_mut().zip([236., 247., 255., 255.]) {
                            *v = mix(*v as f32, col, k) as u8;
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Vertex {
    p: Vec3,
    c: Vec3,
}

fn triangle(
    a: Vertex,
    b: Vertex,
    c: Vertex,
    size: usize,
    depth: &mut [f32],
    pixels: &mut [[u8; 4]],
    closed: bool,
) {
    let [x, y, _] = a.p;
    let (bx, by, cx, cy) = (b.p[0] - x, b.p[1] - y, c.p[0] - x, c.p[1] - y);
    let det = bx * cy - by * cx;
    // Glass and lining enclose a volume. Satin folds are visible from both sides.
    if det.abs() < 0.00001 || (closed && det > 0.) {
        return;
    }
    let span = |i: usize| {
        a.p[i].min(b.p[i]).min(c.p[i]) as usize
            ..(a.p[i].max(b.p[i]).max(c.p[i]).ceil() as usize).min(size)
    };
    let xs = span(0);
    let (du, dv) = (cy / det, -by / det);
    let dx = xs.start as f32 + 0.5 - x;
    for j in span(1) {
        let dy = j as f32 + 0.5 - y;
        let (mut u, mut v) = ((dx * cy - dy * cx) / det, (bx * dy - by * dx) / det);
        let row = j * size;
        for i in xs.clone() {
            let w = 1. - u - v;
            if u >= -0.00001 && v >= -0.00001 && w >= -0.00001 {
                let d = w * a.p[2] + u * b.p[2] + v * c.p[2];
                if d > depth[row + i] {
                    depth[row + i] = d;
                    let channel = |k: usize| (w * a.c[k] + u * b.c[k] + v * c.c[k]) as u8;
                    pixels[row + i] = [channel(2), channel(1), channel(0), 255];
                }
            }
            u += du;
            v += dv;
        }
    }
}

fn frame(pose: Pose) -> Arc<RenderImage> {
    let Look { satin, shape, .. } = pose.look;
    let size = pose.size;
    let mesh = &MESHES[satin as usize * 5 + shape as usize % 5];
    let mut depth = vec![f32::NEG_INFINITY; size * size];
    let mut image = RgbaImage::new(size as u32, size as u32);
    let pixels = image.as_chunks_mut::<4>().0;
    let mut grid = [Vertex::default(); W * H];
    let step = if size <= 80 { 2 } else { 1 };
    for (index, surface) in mesh.surfaces.iter().enumerate() {
        for j in (0..H).step_by(step) {
            for i in (0..W).step_by(step) {
                let k = j * W + i;
                grid[k] = pose.vertex(
                    surface[k],
                    i as f32 / 64.,
                    j as f32 / 32.,
                    satin && index == 0,
                );
                if i >= step && j >= step {
                    let (a, b, c, d) = (
                        grid[k - step - W * step],
                        grid[k - W * step],
                        grid[k - step],
                        grid[k],
                    );
                    triangle(a, b, c, size, &mut depth, pixels, index == 0);
                    triangle(b, d, c, size, &mut depth, pixels, index == 0);
                }
            }
        }
    }
    pose.eyes(mesh.eyes, &mut image);
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

#[derive(Default)]
pub(super) struct Thumbnails(VecDeque<(Look, Mood, Arc<RenderImage>)>);
impl Thumbnails {
    /// A face already rendered, without rendering it.
    pub fn peek(&self, look: Look, mood: Mood) -> Option<Arc<RenderImage>> {
        self.0
            .iter()
            .find(|(l, m, _)| (*l, *m) == (look, mood))
            .map(|(_, _, i)| i.clone())
    }
    pub fn get(&mut self, look: Look, window: &mut Window) -> Arc<RenderImage> {
        self.get_mood(look, Mood::Idle, window)
    }
    pub fn get_mood(&mut self, look: Look, mood: Mood, window: &mut Window) -> Arc<RenderImage> {
        let mood = mood.face();
        if let Some((_, _, image)) = self.0.iter().find(|(l, m, _)| (*l, *m) == (look, mood)) {
            return image.clone();
        }
        if self.0.len() >= 128
            && let Some((_, _, old)) = self.0.pop_front()
        {
            let _ = window.drop_image(old);
        }
        let image = frame(Pose::new(look, mood, 72, None));
        self.0.push_back((look, mood, image.clone()));
        image
    }
}

#[derive(Default)]
pub(super) struct Portrait {
    style: (Look, Mood),
    image: Option<Arc<RenderImage>>,
    motion: Option<Motion>,
    last: Option<Instant>,
    target: Rc<Cell<[f32; 2]>>,
    busy: bool,
    stale: bool,
    /// Pixels of the rendered frame; 0 means the 320 px portrait.
    side: usize,
    /// "Movimento reduzido": hold the still pose.
    still: bool,
}

impl Portrait {
    /// A portrait rendered at `side` pixels (the prototype draws a face at twice its CSS size).
    pub fn sized(side: usize) -> Self {
        Self {
            side,
            ..Self::default()
        }
    }
    /// Holds the still pose (`.rm` in the prototype).
    pub fn set_still(&mut self, still: bool, cx: &mut Context<Self>) {
        if self.still != still {
            self.still = still;
            self.stale = true;
            self.motion = None;
            cx.notify();
        }
    }
    pub fn set(&mut self, look: Look, mood: Mood, cx: &mut Context<Self>) {
        if self.style != (look, mood) {
            let (previous, state) = self.style;
            if previous.satin != look.satin || previous.shape != look.shape {
                self.motion = None;
            } else if state.face() != mood.face()
                && let Some(m) = &mut self.motion
            {
                m.changed = m.clock;
            }
            self.style = (look, mood);
            self.stale = true;
            cx.notify();
        }
    }
}

/// A face that lives: it follows the cursor, blinks and makes its state's gesture.
pub(super) fn live(
    key: impl Into<ElementId>,
    side: f32,
    look: Look,
    mood: Mood,
    still: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let face = window.use_keyed_state(key, cx, move |_, _| Portrait::sized((side * 2.) as usize));
    face.update(cx, |p, cx| {
        p.set(look, mood, cx);
        p.set_still(still, cx);
    });
    div()
        .size(px(side))
        .flex_none()
        .child(face)
        .into_any_element()
}

impl Render for Portrait {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (look, mood) = self.style;
        let moving = !crate::motion::reduced() && !self.still && window.is_window_active();
        let settling = self
            .motion
            .as_ref()
            .is_some_and(|m| m.clock - m.changed < 0.75);
        let animate = moving && (mood.face() != Mood::Pause || settling);
        if !self.busy && (self.image.is_none() || self.stale || animate) {
            let now = Instant::now();
            let dt = self
                .last
                .replace(now)
                .map_or(0., |prev| (now - prev).as_secs_f32().min(0.07));
            let motion = if animate {
                let m = self.motion.get_or_insert_with(|| Motion::still(mood));
                m.advance(dt, mood, self.target.get());
                Some(&*m)
            } else {
                self.motion = None;
                None
            };
            let period = if self.image.is_none() || self.stale {
                0
            } else if mood.face() == Mood::Work || settling {
                33
            } else {
                55
            };
            self.busy = true;
            self.stale = false;
            let pose = Pose::new(
                look,
                mood,
                if self.side == 0 { 320 } else { self.side },
                motion,
            );
            let work = cx.background_executor().spawn(async move {
                let image = frame(pose);
                // Include rasterization in the frame budget and never queue two frames.
                if let Some(delay) = Duration::from_millis(period).checked_sub(now.elapsed()) {
                    smol::Timer::after(delay).await;
                }
                image
            });
            cx.spawn_in(window, async move |this, cx| {
                let image = work.await;
                this.update_in(cx, |this, window, cx| {
                    this.busy = false;
                    if this.style == (look, mood)
                        && let Some(old) = this.image.replace(image)
                    {
                        let _ = window.drop_image(old);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let target = self.target.clone();
        div()
            .size_full()
            .relative()
            .id(ElementId::View(cx.entity_id()))
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some(m) = &mut this.motion {
                    m.tap = m.clock;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, window, _| {
                        // The prototype aims at the cursor across the whole window.
                        let (mouse, view) = (window.mouse_position(), window.viewport_size());
                        let _ = bounds;
                        target.set([
                            2. * f32::from(mouse.x) / f32::from(view.width).max(1.) - 1.,
                            1. - 2. * f32::from(mouse.y) / f32::from(view.height).max(1.),
                        ]);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(self.image.clone().map(|f| img(f).size_full()))
    }
}

/// The badge diameter `badgeOf` picks for a face of `size` px (none under 24 px).
pub(super) fn badge_size(size: f32) -> Option<f32> {
    (size >= 24.).then(|| (size * 0.3).clamp(12., 28.).round())
}

/// A bot's badge (`.bb`): a disc with its glyph, `size` px wide, cut from the surface behind
/// it by a 2 px ring in `cut`. The spinner and the hourglass move; both stop with reduced motion.
pub(super) fn seal(kind: Seal, size: f32, cut: Hsla, cx: &App) -> Div {
    use gpui_kit::assets::IconName as Lucide;
    let (fill, ink) = match kind {
        Seal::Need => (a::brasa(cx), a::tinta(cx)),
        Seal::Fail | Seal::Broke => (a::erro(cx), a::tinta(cx)),
        Seal::Done => (a::ok(cx), a::tinta(cx)),
        Seal::Wait | Seal::Paused | Seal::Setup => (a::tinta_2(cx), a::noite(cx)),
        Seal::Work => (a::vidro_forte(cx), a::ceu(cx)),
    };
    let icon = (size * 0.58).round().max(7.);
    let still = super::motion::reduced();
    let glyph: AnyElement = match kind {
        Seal::Work => {
            let spin = Icon::new(Lucide::LoaderCircle).size(px(size * 0.7));
            let spin = spin.text_color(ink);
            if still {
                spin.into_any_element()
            } else {
                spin.with_animation(
                    "seal-spin",
                    Animation::new(Duration::from_millis(900)).repeat(),
                    |icon, t| icon.transform(Transformation::rotate(percentage(t))),
                )
                .into_any_element()
            }
        }
        Seal::Wait => {
            let glass = Icon::new(Lucide::Hourglass).size(px(icon)).text_color(ink);
            if still {
                glass.into_any_element()
            } else {
                // `hg`: still for 70% of 3.6 s, then a half turn by 86%.
                glass
                    .with_animation(
                        "seal-hourglass",
                        Animation::new(Duration::from_millis(3600)).repeat(),
                        |icon, t| {
                            let k = super::motion::ease(((t - 0.7) / 0.16).clamp(0., 1.));
                            icon.transform(Transformation::rotate(percentage(k * 0.5)))
                        },
                    )
                    .into_any_element()
            }
        }
        other => Icon::new(match other {
            Seal::Need => Lucide::Hand,
            Seal::Fail => Lucide::X,
            Seal::Broke => Lucide::Plug,
            Seal::Done => Lucide::Check,
            Seal::Paused => Lucide::Pause,
            _ => Lucide::Sparkles,
        })
        .size(px(icon))
        .text_color(ink)
        .into_any_element(),
    };
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(fill)
        .flex()
        .items_center()
        .justify_center()
        .shadow(vec![BoxShadow {
            color: cut,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(2.),
            inset: false,
        }])
        .child(glyph)
}

/// A face of `size` px with its badge at the corner (`orb()` plus `badgeOf()`), the badge cut from
/// `cut`. `face` is the picture or live portrait.
pub(super) fn with_seal(face: AnyElement, size: f32, mood: Mood, cut: Hsla, cx: &App) -> Div {
    let holder = div().relative().size(px(size)).flex_none().child(face);
    match (mood.seal(), badge_size(size)) {
        (Some(kind), Some(bs)) => holder.child(
            seal(kind, bs, cut, cx)
                .absolute()
                .right(px(size * -0.1))
                .bottom(px(size * -0.06)),
        ),
        _ => holder,
    }
}

#[cfg(test)]
mod tests {
    use super::{Mood, Seal, badge_size};

    #[test]
    fn mesh_asset_decodes_all_ten_bot_meshes() {
        assert_eq!(super::MESHES.len(), 10);
        for mesh in super::MESHES.iter() {
            assert!(!mesh.surfaces.is_empty());
            for surface in &mesh.surfaces {
                assert_eq!(surface.len(), super::W * super::H);
            }
        }
    }

    #[test]
    fn states_fold_into_the_faces_seven_poses() {
        assert_eq!(Mood::Read.face(), Mood::Work);
        assert_eq!(Mood::Wait.face(), Mood::Idle);
        assert_eq!(Mood::Setup.face(), Mood::Idle);
        assert_eq!(Mood::Broke.face(), Mood::Error);
        assert_eq!(Mood::Ask.face(), Mood::Ask);
    }

    #[test]
    fn only_idle_has_no_seal() {
        assert!(Mood::Idle.seal().is_none());
        assert!(Mood::Ask.seal() == Some(Seal::Need));
        assert!(Mood::Pause.seal() == Some(Seal::Paused));
    }

    #[test]
    fn badges_follow_the_face_size() {
        assert_eq!(badge_size(18.), None);
        assert_eq!(badge_size(56.), Some(17.));
        assert_eq!(badge_size(168.), Some(28.));
    }
}
