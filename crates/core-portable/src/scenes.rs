//! Les douze scènes du visualiseur. Chacune se pose sur le fond d'écran, ou sur sa propre couleur.

use crate::paint::{Canvas, Image, Rect, color};
use crate::spectrum::BANDS;
use crate::theme::{Rgb, mix};
use crate::vector::{Point, Shape};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const NAMES: [&str; 12] = [
    "Silos",
    "Rosace",
    "Fil",
    "Pollen",
    "Puits",
    "Étang",
    "Fumée",
    "Strates",
    "Satellites",
    "Voiles",
    "Balises",
    "Marée",
];
/// Scène de départ.
pub const TIDE: usize = 11;

pub const PALETTES: [(&str, [Rgb; 4]); 8] = [
    (
        "Braise",
        [[20, 10, 8], [242, 84, 45], [245, 166, 91], [251, 227, 185]],
    ),
    (
        "Lagune",
        [[4, 20, 26], [14, 154, 167], [91, 209, 201], [228, 247, 238]],
    ),
    (
        "Mousse",
        [[11, 18, 10], [92, 141, 59], [168, 194, 86], [240, 239, 201]],
    ),
    (
        "Prune",
        [
            [18, 10, 24],
            [142, 69, 133],
            [209, 122, 165],
            [247, 217, 227],
        ],
    ),
    (
        "Sable",
        [
            [23, 18, 12],
            [185, 139, 82],
            [223, 192, 138],
            [251, 241, 220],
        ],
    ),
    (
        "Néon doux",
        [
            [10, 10, 24],
            [108, 99, 255],
            [79, 216, 232],
            [255, 143, 199],
        ],
    ),
    (
        "Encre",
        [
            [10, 12, 16],
            [93, 107, 130],
            [167, 180, 200],
            [245, 248, 252],
        ],
    ),
    (
        "Aube",
        [
            [20, 16, 30],
            [91, 107, 181],
            [229, 143, 138],
            [252, 217, 166],
        ],
    ),
];
/// Neuvième palette : dérivée de la couleur d'accent.
pub const ACCENT_PALETTE: usize = PALETTES.len();
/// Dixième palette : couleurs de la pochette en cours.
pub const COVER_PALETTE: usize = ACCENT_PALETTE + 1;

/// Palette tirée d'une pochette, éclaircie pour rester visible sur un fond sombre.
pub fn cover_palette([a, b]: [Rgb; 2]) -> [Rgb; 4] {
    let lift = |c: Rgb| {
        let top = c.into_iter().max().unwrap_or(0);
        let need = 190u8.saturating_sub(top);
        mix(c, [240, 240, 244], f32::from(need) / 255.0)
    };
    [
        mix(b, [8, 8, 10], 0.9),
        lift(b),
        lift(a),
        mix(lift(a), [250; 3], 0.6),
    ]
}

pub fn palette(i: usize, accent: Rgb) -> [Rgb; 4] {
    PALETTES.get(i).map_or_else(
        || {
            [
                [9, 9, 11],
                accent,
                mix(accent, [240, 238, 232], 0.55),
                [240, 238, 232],
            ]
        },
        |p| p.1,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub scene: usize,
    pub palette: usize,
    /// De 0 à 1.
    pub form: f32,
    pub symmetry: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            scene: TIDE,
            palette: COVER_PALETTE,
            form: 0.5,
            symmetry: true,
        }
    }
}

/// Suite pseudo-aléatoire : décorative, jamais utilisée pour la sécurité.
pub struct Rng(pub u32);

impl Rng {
    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

struct Grain {
    a: f32,
    d: f32,
    v: f32,
    ink: usize,
}

/// Ce que le son donne à chaque image.
#[derive(Clone, Copy)]
pub struct Beat<'a> {
    pub bands: &'a [f32; BANDS],
    pub beat: f32,
    /// Secondes depuis l'image précédente.
    pub elapsed: f32,
}

struct Mote {
    at: Point,
    rise: f32,
    age: f32,
    ink: usize,
}

struct Drop {
    at: Point,
    born: f32,
    ink: usize,
}

const TRAILS: usize = 26;
const COLUMNS: usize = 48;
/// Points de mesure des vagues de « Marée ».
const POINTS: usize = 48;
const MOTES: usize = 90;

pub struct Scenes {
    time: f32,
    rng: Rng,
    grains: Vec<Grain>,
    drops: Vec<Drop>,
    last_drop: f32,
    trail: Vec<[f32; COLUMNS]>,
    last_trail: f32,
    smoke: Image,
    tide: [[f32; POINTS]; 3],
    motes: Vec<Mote>,
    /// Première ligne touchée par l'image précédente, si le fond est resté le même.
    top: Option<usize>,
}

impl Default for Scenes {
    fn default() -> Self {
        let mut rng = Rng(0x9E37_79B9);
        let grains = (0..170)
            .map(|i| Grain {
                a: rng.roll() * TAU,
                d: rng.roll(),
                v: 0.1 + rng.roll() * 0.3,
                ink: 1 + i % 3,
            })
            .collect();
        Self {
            time: 0.0,
            rng,
            grains,
            drops: Vec::new(),
            last_drop: 0.0,
            trail: Vec::new(),
            last_trail: 0.0,
            smoke: Image::new(96, 54),
            tide: [[0.0; POINTS]; 3],
            motes: Vec::new(),
            top: None,
        }
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Scenes {
    /// L'image ou le fond a changé : tout redessiner la prochaine fois.
    pub fn restart(&mut self) {
        self.top = None;
    }

    /// Dessine l'image suivante, fond compris : `back`, ou la couleur sombre de la palette.
    /// Rend la première ligne différente de l'image précédente.
    pub fn draw(
        &mut self,
        c: &mut Canvas,
        s: &Style,
        p: [Rgb; 4],
        back: Option<&Image>,
        sound: Beat,
    ) -> usize {
        let Beat {
            bands,
            beat,
            elapsed,
        } = sound;
        self.time += elapsed;
        let t = self.time;
        let ink = |i: usize, a: f32| color(p[i], a);
        let back = back.filter(|b| b.px.len() == c.px.len());
        // « Marée » ne touche que le bas : le haut de l'image précédente est encore bon.
        let kept = self.top.filter(|_| back.is_some() && s.scene == TIDE);
        self.top = None;
        let from = kept.unwrap_or(0).min(c.h) * c.w;
        match back {
            Some(b) => c.px[from..].copy_from_slice(&b.px[from..]),
            None => c.px.fill(ink(0, 1.0)),
        }
        let (w, h) = (c.w as f32, c.h as f32);
        let mid = (w / 2.0, h / 2.0);
        let form = s.form.clamp(0.0, 1.0);
        let band = |i: usize, n: usize| {
            let i = if s.symmetry {
                (i as f32 - (n - 1) as f32 / 2.0).abs() * 2.0
            } else {
                i as f32
            };
            bands[((i / n as f32 * 62.0) as usize).min(BANDS - 1)]
        };
        match s.scene {
            0 => {
                let n = lerp(170.0, 60.0, form) as usize;
                let step = w * 0.84 / n as f32;
                let wide = (step * 0.42).max(1.0);
                let floor = h * 0.66;
                for i in 0..n {
                    // Entre deux bandes, la hauteur glisse : pas de marches.
                    let far = if s.symmetry {
                        (i as f32 - (n - 1) as f32 / 2.0).abs() * 2.0
                    } else {
                        i as f32
                    };
                    let q = (far / n as f32 * 62.0).clamp(0.0, (BANDS - 2) as f32);
                    let level = lerp(bands[q as usize], bands[q as usize + 1], q.fract());
                    let v = level * h * 0.46 + h / 540.0;
                    let r = Rect {
                        x: w * 0.08 + i as f32 * step,
                        y: floor - v,
                        w: wide,
                        h: v,
                    };
                    c.fill(r, 0.0, |_, y| {
                        let u = ((floor - y as f32) / (h * 0.46)).clamp(0.0, 1.0);
                        color(mix(p[1], p[3], (u * 2.2 + 0.25).min(1.0)), 0.95)
                    });
                    let low = Rect {
                        y: floor + h / 270.0,
                        h: v * 0.5,
                        ..r
                    };
                    c.fill(low, 0.0, |_, y| {
                        let u = ((y as f32 - low.y) / low.h).clamp(0.0, 1.0);
                        ink(2, 0.2 * (1.0 - u))
                    });
                }
            }
            1 => {
                let r = h * lerp(0.12, 0.24, form);
                let mut shapes = [Shape::new(), Shape::new()];
                for i in 0..96usize {
                    let (sin, cos) = (i as f32 / 96.0 * TAU + t * 0.12).sin_cos();
                    let v = bands[(i % 48).abs_diff(24) * 2] * h * 0.3 + 2.0;
                    let at = |d: f32| (mid.0 + cos * d, mid.1 + sin * d);
                    shapes[usize::from(i % 3 == 0)].trace(&[at(r), at(r + v)], h / 130.0);
                }
                c.ink(&shapes[0], ink(1, 1.0));
                c.ink(&shapes[1], ink(2, 1.0));
                c.ink(
                    &Shape::new().circle(mid, r * (0.5 + beat * 0.3)),
                    ink(3, 1.0),
                );
            }
            2 => {
                // Un ruban de brins très fins, décalés les uns des autres.
                let strands = 11;
                for k in 0..3usize {
                    let kf = k as f32;
                    let mut ribbon = Shape::new();
                    for j in 0..strands {
                        let o = j as f32 * lerp(0.05, 0.14, form) + kf * 0.9;
                        let line: Vec<Point> = (0..=120)
                            .map(|i| {
                                let u = i as f32 / 120.0;
                                let e = (u * PI).sin().powi(2);
                                let y = (u * 11.0 + t * 1.6 + o).sin() * bands[4 + k * 2] * 0.55
                                    + (u * 23.0 - t * 2.4 + o * 1.7).sin()
                                        * bands[20 + k * 4]
                                        * 0.4
                                    + (u * 5.0 - t * 0.6 + o * 1.3).sin() * 0.26;
                                (u * w, h / 2.0 + e * h * 0.42 * y)
                            })
                            .collect();
                        ribbon.trace(&line, h / 900.0);
                    }
                    c.ink(&ribbon, ink(k + 1, 0.45 + kf * 0.2));
                }
            }
            3 => {
                for g in &mut self.grains {
                    g.d += g.v * (0.24 + beat * 1.05) * elapsed;
                    if g.d > 1.0 {
                        (g.d, g.a) = (0.04, self.rng.roll() * TAU);
                    }
                    let r = g.d.powf(1.3) * w * 0.58;
                    let (sin, cos) = (g.a + t * 0.08 + g.d * lerp(0.0, 2.4, form)).sin_cos();
                    let at = (mid.0 + cos * r, mid.1 + sin * r * 0.7);
                    let size = h / 220.0 + g.d * h / 60.0 * (1.0 + bands[8]);
                    let alpha = (g.d * 3.0).min(1.0) * (1.0 - g.d * 0.5);
                    c.ink(&Shape::new().circle(at, size), ink(g.ink, alpha));
                }
            }
            4 => {
                let twist = lerp(0.03, 0.22, form);
                let turn = (t * 1.4).floor();
                for i in (1..=16usize).rev() {
                    let z = (i as f32 - (t * 1.4).fract()) / 16.0;
                    let r = h * 0.075 / z * (1.0 + bands[(16 - i) * 2] * 0.25);
                    if r > w * 1.4 {
                        continue;
                    }
                    let (sin, cos) = (t * 0.2 + (i as f32 + turn) * twist).sin_cos();
                    let corner = r * 0.3;
                    let mut line = Vec::with_capacity(21);
                    for (q, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
                        .into_iter()
                        .enumerate()
                    {
                        for j in 0..5 {
                            let (b, a) = ((q as f32 + j as f32 / 4.0) * PI / 2.0).sin_cos();
                            let x = sx * (r - corner) + a * corner;
                            let y = sy * (r * 0.7 - corner) + b * corner;
                            line.push((mid.0 + x * cos - y * sin, mid.1 + x * sin + y * cos));
                        }
                    }
                    line.push(line[0]);
                    let shape = Shape::new().stroke(&line, h / 250.0 / z * 0.6);
                    c.ink(&shape, ink(1 + (i + turn as usize) % 3, 1.15 - z));
                }
            }
            5 => {
                if beat > 0.93 && t - self.last_drop > 0.35 {
                    self.last_drop = t;
                    let at = (0.15 + self.rng.roll() * 0.7, 0.35 + self.rng.roll() * 0.5);
                    let ink = 1 + (self.rng.roll() * 3.0) as usize % 3;
                    self.drops.push(Drop { at, born: t, ink });
                }
                self.drops.retain(|d| t - d.born < 4.0);
                for d in &self.drops {
                    for k in 0..4 {
                        let a = t - d.born - k as f32 * 0.22;
                        if a > 0.0 {
                            let r = a * w * 0.13;
                            let shape = Shape::new().ring(
                                (d.at.0 * w, d.at.1 * h),
                                r,
                                r * lerp(0.25, 0.7, form),
                                0.0,
                                h / 160.0,
                            );
                            c.ink(&shape, ink(d.ink, 1.0 - a / 3.6));
                        }
                    }
                }
            }
            6 => {
                let (sw, sh) = (self.smoke.w, self.smoke.h);
                let f = lerp(3.0, 8.0, form);
                for y in 0..sh {
                    for x in 0..sw {
                        let (mut u, mut v) = (x as f32 / sw as f32 * f, y as f32 / sh as f32 * f);
                        u += (v * 1.7 + t * 0.5).sin() * 0.6;
                        v += (u * 1.3 - t * 0.4).sin() * 0.7;
                        let n = ((u + (v + t * 0.3).sin()).sin() + (v * 1.4 - t * 0.2).sin() + 2.0)
                            / 4.0;
                        let n = (n * (0.55 + bands[3] * 0.8)).clamp(0.0, 1.0) * 2.99;
                        let k = n as usize;
                        self.smoke.px[y * sw + x] = color(mix(p[k], p[k + 1], n - k as f32), 1.0);
                    }
                }
                // Agrandie en deux temps : une ligne de l'image source par ligne d'écran, puis
                // d'un point à l'autre en virgule fixe, qui garde les dégradés sans marches.
                let place = |i: usize, all: f32, n: usize| {
                    let v = ((i as f32 + 0.5) * n as f32 / all - 0.5).clamp(0.0, n as f32 - 1.01);
                    (v as usize, v.fract())
                };
                let columns: Vec<(usize, i32)> = (0..c.w)
                    .map(|x| place(x, w, sw))
                    .map(|(i, f)| (i, (f * 256.0) as i32))
                    .collect();
                let mut row = vec![[0i32; 3]; sw];
                for (y, line) in c.px.chunks_exact_mut(c.w).enumerate() {
                    let (j, f) = place(y, h, sh);
                    let f = (f * 256.0) as i32;
                    for (x, o) in row.iter_mut().enumerate() {
                        let (a, b) = (self.smoke.px[j * sw + x], self.smoke.px[(j + 1) * sw + x]);
                        for (o, s) in o.iter_mut().zip([16, 8, 0]) {
                            let (a, b) = ((a >> s & 255) as i32, (b >> s & 255) as i32);
                            *o = a * 256 + (b - a) * f;
                        }
                    }
                    for (o, (i, f)) in line.iter_mut().zip(&columns) {
                        let (a, b) = (&row[*i], &row[*i + 1]);
                        let ch = |k: usize| (a[k] + (((b[k] - a[k]) * f) >> 8)) as u32 >> 8;
                        let smoke = 0xFF00_0000 | ch(0) << 16 | ch(1) << 8 | ch(2);
                        *o = if back.is_some() {
                            // Plus la fumée est claire, plus elle couvre le fond d'écran.
                            blend(*o, smoke, ch(0).max(ch(1)).max(ch(2)) * 200 / 255)
                        } else {
                            smoke
                        };
                    }
                }
            }
            7 => {
                if t - self.last_trail > 0.06 {
                    self.last_trail = t;
                    self.trail.truncate(TRAILS - 1);
                    self.trail
                        .insert(0, std::array::from_fn(|i| band(i, COLUMNS)));
                }
                for (j, row) in self.trail.iter().enumerate().rev() {
                    let k = j as f32 / TRAILS as f32;
                    let (y, m) = (h * lerp(0.9, 0.2, k), w * lerp(0.04, 0.2, k));
                    let tall = h * lerp(0.15, 0.34, form) * (1.0 - k * 0.4);
                    let mut line: Vec<Point> = row
                        .iter()
                        .enumerate()
                        .map(|(i, v)| {
                            (
                                lerp(m, w - m, i as f32 / (COLUMNS - 1) as f32),
                                y - v * tall,
                            )
                        })
                        .collect();
                    let edge = Shape::new().stroke(&line, h / 260.0);
                    line.extend([(w - m, y + 2.0), (m, y + 2.0)]);
                    let cover = if back.is_some() { 0.3 } else { 1.0 };
                    c.ink(&Shape::new().polygon(line), ink(0, cover));
                    c.ink(&edge, color(mix(p[3], p[1], k), 1.0));
                }
            }
            8 => {
                let n = lerp(4.0, 9.0, form) as usize;
                c.ink(
                    &Shape::new().circle(mid, h * 0.05 * (1.0 + beat * 0.6)),
                    ink(3, 1.0),
                );
                for i in 0..n {
                    let f = i as f32;
                    let r = h * (0.12 + f * 0.34 / n as f32) * (1.0 + bands[i * 5] * 0.12);
                    let turn = f * 0.5;
                    c.ink(
                        &Shape::new().ring(mid, r * 1.7, r, turn, h / 360.0),
                        ink(1, 0.4),
                    );
                    let (ts, tc) = turn.sin_cos();
                    for k in 0..12 {
                        let (sin, cos) = (t * (1.4 - f * 0.12) - k as f32 * 0.07).sin_cos();
                        let (x, y) = (cos * r * 1.7, sin * r);
                        let at = (mid.0 + x * tc - y * ts, mid.1 + x * ts + y * tc);
                        let size = h * 0.018 * (1.0 + bands[i * 6]) * (1.0 - k as f32 / 14.0);
                        c.ink(
                            &Shape::new().circle(at, size),
                            ink(1 + i % 3, 1.0 - k as f32 / 12.0),
                        );
                    }
                }
            }
            9 => {
                for k in 0..3usize {
                    let kf = k as f32;
                    let shades: [u32; 256] =
                        std::array::from_fn(|i| color(p[k + 1], 0.4 * i as f32 / 255.0));
                    for x in 0..c.w {
                        let u = x as f32 / w;
                        let y = h * (0.55 + kf * 0.1)
                            + (u * 5.0 + t * 0.4 + kf * 2.0).sin() * h * 0.12
                            + (u * 13.0 - t * 0.6).sin() * h * 0.04;
                        let q = u * 39.0;
                        let i = q as usize;
                        let level = lerp(band(i, 40), band((i + 1).min(39), 40), q.fract());
                        let tall = h * (0.22 + level * lerp(0.3, 0.7, form));
                        let from = (y - tall).max(0.0) as usize;
                        for py in from..(y.max(0.0) as usize).min(c.h) {
                            let v = (py as f32 - y + tall) / tall;
                            let a = if v < 0.8 { v / 0.8 } else { (1.0 - v) / 0.2 };
                            let o = &mut c.px[py * c.w + x];
                            *o = add(*o, shades[(a * 255.0) as usize & 255]);
                        }
                    }
                }
            }
            TIDE => {
                let top = self.tide(c, form, s.symmetry, p, sound);
                self.top = back.map(|_| top);
                return top.min(kept.unwrap_or(0));
            }
            _ => {
                let mut rng = Rng(77_777);
                let points: Vec<(f32, f32, f32)> = (0..46)
                    .map(|i| {
                        let (x, y, u) = (rng.roll(), rng.roll(), rng.roll() * TAU);
                        (
                            w * (x + (t * 0.25 + u).sin() * 0.05),
                            h * (y + (t * 0.2 + u).cos() * 0.06),
                            bands[i],
                        )
                    })
                    .collect();
                let far = w * lerp(0.13, 0.24, form);
                for (i, a) in points.iter().enumerate() {
                    for b in &points[i + 1..] {
                        let d = (a.0 - b.0).hypot(a.1 - b.1);
                        if d < far {
                            let line = Shape::new().stroke(&[(a.0, a.1), (b.0, b.1)], h / 330.0);
                            c.ink(&line, ink(1, (1.0 - d / far) * (0.35 + beat * 0.6)));
                        }
                    }
                }
                for (i, a) in points.iter().enumerate() {
                    let r = h / 130.0 + a.2 * h / 36.0;
                    c.ink(&Shape::new().circle((a.0, a.1), r), ink(2 + i % 2, 1.0));
                }
            }
        }
        0
    }
}

impl Scenes {
    /// Trois nappes de lumière qui montent du bas de l'écran, avec une crête nette et des éclats.
    fn tide(
        &mut self,
        c: &mut Canvas,
        form: f32,
        symmetry: bool,
        p: [Rgb; 4],
        sound: Beat,
    ) -> usize {
        let (w, h, t) = (c.w as f32, c.h as f32, self.time);
        let read = |q: f32| {
            let i = q.clamp(0.0, (BANDS - 1) as f32);
            let (a, b) = (i as usize, (i as usize + 1).min(BANDS - 1));
            lerp(sound.bands[a], sound.bands[b], i.fract())
        };
        let last = (POINTS - 1) as f32;
        for (k, row) in self.tide.iter_mut().enumerate() {
            // Les nappes du fond suivent avec du retard.
            let ease = 1.0 - (-sound.elapsed * [16.0, 7.0, 3.5][k]).exp();
            for (i, v) in row.iter_mut().enumerate() {
                let u = i as f32 / last;
                let q = if symmetry { (u - 0.5).abs() * 2.0 } else { u } * 52.0;
                let near = [-2.0, -1.0, 0.0, 1.0, 2.0].map(|d| read(q + d + k as f32 * 2.0));
                let mean = (near[0] + near[4] + 2.0 * (near[1] + near[3]) + 3.0 * near[2]) / 9.0;
                // Les aigus sont plus faibles que les graves dans presque toute musique.
                let mean = (mean * (1.0 + q / 60.0)).max(0.0).powf(0.7).min(1.15);
                *v += (mean - *v) * ease;
            }
        }
        // Lueur autour de la crête, en quarts de pixel de distance.
        let unit = h / 1080.0;
        const REACH: f32 = 26.0;
        let crest: Vec<u32> = (0..(REACH * 8.0) as usize)
            .map(|i| {
                let d = i as f32 / 4.0 - REACH;
                let glow = (-(d.abs()) / 7.0).exp() * 0.32 * (1.0 - d.abs() / REACH);
                let line = (1.3 - d.abs()).clamp(0.0, 1.0) * 0.8;
                ((glow + line).min(1.0) * 255.0) as u32
            })
            .collect();
        let deep = (h * 0.4).max(1.0);
        let body: Vec<u32> = (0..=deep as usize)
            .map(|d| ((1.0 - d as f32 / deep).max(0.0).powf(1.5) * 120.0) as u32)
            .collect();
        let tall = h * lerp(0.24, 0.5, form);
        let mut highest = c.h;
        let mut alpha = [0u32; GROUP];
        for k in (0..3usize).rev() {
            let strength = [255, 190, 130][k];
            let scaled = |t: &[u32]| -> Vec<u32> { t.iter().map(|a| a * strength / 255).collect() };
            let (body, crest) = (scaled(&body), scaled(&crest));
            let kf = k as f32;
            let row = &self.tide[k];
            let top = |x: f32| {
                let u = x / w;
                let q = u * last;
                let i = (q as usize).min(POINTS - 2);
                let get = |j: isize| row[(i as isize + j).clamp(0, POINTS as isize - 1) as usize];
                let (a, b, c, d, f) = (get(-1), get(0), get(1), get(2), q - i as f32);
                // Courbe de Catmull-Rom : passe par chaque point sans angle.
                let v = b + 0.5
                    * f
                    * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)));
                let swell = (u * 7.0 + t * 0.7 + kf * 1.9).sin() * 0.016
                    + (u * 3.1 - t * 0.45 + kf).sin() * 0.022;
                let edge = 0.4 + 0.6 * (u * PI).sin().max(0.0);
                h * (0.95 - kf * 0.022 + swell) - v.max(0.0) * edge * tall * (1.0 + kf * 0.22)
            };
            let line: Vec<f32> = (0..=c.w).map(|x| top(x as f32)).collect();
            // Calculs en entiers : hauteurs en seizièmes de point, pente sur dix bits.
            let edge: Vec<i32> = line.iter().map(|y| (y * 16.0) as i32).collect();
            let steep: Vec<i32> = line
                .windows(2)
                .map(|p| (256.0 / (unit * (1.0 + (p[1] - p[0]).powi(2)).sqrt())) as i32)
                .collect();
            // Hors de ces lignes, un groupe de colonnes n'a rien à recevoir.
            let limits: Vec<Limit> = edge[..c.w]
                .chunks(GROUP)
                .zip(steep.chunks(GROUP))
                .map(|(edge, steep)| {
                    let high = edge.iter().copied().min().unwrap_or(0);
                    let low = edge.iter().copied().max().unwrap_or(0);
                    let slope = steep.iter().copied().min().unwrap_or(1).max(1);
                    let reach = (REACH as i32 * 4 + 1) * 1024 / slope + 1;
                    Limit {
                        edge: high,
                        end: low + body.len() as i32 * 16,
                        near: high - reach,
                        far: low + reach,
                    }
                })
                .collect();
            let (from, to) = [(p[1], p[2]), (p[2], p[1]), (mix(p[1], p[0], 0.35), p[1])][k];
            let tint: Vec<(u32, u32)> = (0..c.w)
                .map(|x| {
                    let u = (x as f32 / w - 0.5).abs() * 2.0;
                    let m = mix(from, to, u);
                    (color(m, 1.0), color(mix(m, p[3], 0.75 - kf * 0.2), 1.0))
                })
                .collect();
            let first = line.iter().fold(h, |a, b| a.min(*b)) - REACH * unit;
            let first = first.max(0.0) as usize;
            highest = highest.min(first);
            for y in first..c.h {
                let out = &mut c.px[y * c.w..][..c.w];
                let y = y as i32 * 16 + 8;
                for (i, (o, limit)) in out.chunks_mut(GROUP).zip(&limits).enumerate() {
                    let at = i * GROUP..i * GROUP + o.len();
                    let (edge, tint) = (&edge[at.clone()], &tint[at.clone()]);
                    // Les forces sont lues d'abord, puis tout le groupe est mélangé d'un coup.
                    if y > limit.edge && y < limit.end {
                        for (a, edge) in alpha.iter_mut().zip(edge) {
                            let d = (y - edge).max(0) as usize >> 4;
                            *a = if y > *edge && d < body.len() {
                                body[d]
                            } else {
                                0
                            };
                        }
                        for ((o, a), tint) in o.iter_mut().zip(&alpha).zip(tint) {
                            *o = blend(*o, tint.0, *a);
                        }
                    }
                    if y >= limit.near && y <= limit.far {
                        for ((a, edge), steep) in alpha.iter_mut().zip(edge).zip(&steep[at]) {
                            let near = (((y - edge) * steep) >> 10) + REACH as i32 * 4;
                            *a = crest.get(near as usize).copied().unwrap_or(0);
                        }
                        for ((o, a), tint) in o.iter_mut().zip(&alpha).zip(tint) {
                            *o = blend(*o, tint.1, *a);
                        }
                    }
                }
            }
            if k == 0 && sound.beat > 0.85 {
                for _ in 0..2 {
                    let x = self.rng.roll();
                    if self.motes.len() < MOTES {
                        self.motes.push(Mote {
                            at: (x, line[(x * w) as usize] / h),
                            rise: 0.03 + self.rng.roll() * 0.07,
                            age: 0.0,
                            ink: 2 + (self.rng.roll() * 2.0) as usize % 2,
                        });
                    }
                }
            }
        }
        for m in &mut self.motes {
            m.age += sound.elapsed / 3.2;
            m.at.1 -= m.rise * sound.elapsed;
            m.at.0 += (t * 1.3 + m.rise * 90.0).sin() * 0.006 * sound.elapsed;
        }
        self.motes.retain(|m| m.age < 1.0);
        for m in &self.motes {
            let r = unit * (1.0 + m.rise * 18.0);
            highest = highest.min((m.at.1 * h - r - 2.0).max(0.0) as usize);
            let a = (m.age * PI).sin() * 0.7;
            let shape = Shape::new().circle((m.at.0 * w, m.at.1 * h), r);
            c.ink(&shape, color(p[m.ink], a));
        }
        highest
    }
}

/// Colonnes dessinées ensemble dans « Marée ».
const GROUP: usize = 32;

/// Lignes utiles d'un groupe de colonnes, en seizièmes de point.
struct Limit {
    edge: i32,
    end: i32,
    near: i32,
    far: i32,
}

/// Mélange opaque : `a` de 0, le fond, à 255, la couleur.
fn blend(d: u32, s: u32, a: u32) -> u32 {
    let a = a + (a >> 7);
    let part = |m: u32, shift: u32| {
        let (d, s) = (d >> shift & m, s >> shift & m);
        (d * (256 - a) + s * a) >> 8 & m
    };
    0xFF00_0000 | part(0x00FF_00FF, 0) | part(0xFF, 8) << 8
}

/// Fait apparaître ou disparaître une scène au-dessus du fond : `a` de 0 à 255.
pub fn fade(px: &mut [u32], back: &[u32], a: u32) {
    for (o, b) in px.iter_mut().zip(back) {
        *o = blend(*b, *o, a);
    }
}

/// Ajoute de la lumière sans dépasser le blanc.
fn add(d: u32, s: u32) -> u32 {
    let ch = |k: u32| ((d >> k & 255) + (s >> k & 255)).min(255) << k;
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// Boule à neige : flocons, et secousse au clic.
pub struct Snow {
    flakes: Vec<(f32, f32, f32)>,
    shake: f32,
    rng: Rng,
}

impl Snow {
    pub fn new(count: usize) -> Self {
        let mut rng = Rng(0x51_7CC1);
        let flakes = (0..count)
            .map(|_| (rng.roll(), rng.roll(), 0.05 + rng.roll() * 0.1))
            .collect();
        Self {
            flakes,
            shake: 0.0,
            rng,
        }
    }

    pub fn shake(&mut self) {
        self.shake = 1.0;
        for f in &mut self.flakes {
            f.1 = self.rng.roll() * 0.8;
        }
    }

    pub fn draw(&mut self, c: &mut Canvas, area: Rect, elapsed: f32) {
        let r = area.w.min(area.h) * 0.42;
        let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h * 0.44);
        let base = Rect {
            x: cx - r * 0.72,
            y: cy + r * 0.82,
            w: r * 1.44,
            h: area.y + area.h - cy - r * 0.82 - 1.0,
        };
        c.fill(base, r * 0.1, |_, y| {
            color(
                mix([62, 62, 66], [32, 32, 35], (y as f32 - base.y) / base.h),
                1.0,
            )
        });
        // Le contenu est dessiné à part, puis découpé par le rond du verre.
        let side = (2.0 * r).ceil() as usize + 2;
        let mut globe = Image::new(side, side);
        let (left, top) = ((cx - r).floor(), (cy - r).floor());
        let g = |x: f32, y: f32| (cx + x * r - left, cy + y * r - top);
        for (y, line) in globe.px.chunks_exact_mut(side).enumerate() {
            line.fill(color(
                mix([20, 20, 24], [70, 72, 78], y as f32 / side as f32),
                1.0,
            ));
        }
        let mut m = globe.canvas();
        m.ink(
            &Shape::new().ellipse(g(0.0, 0.95), r * 1.2, r * 0.42, 0.0),
            color([214, 215, 218], 1.0),
        );
        for (x, s) in [(-0.4, 0.62), (0.42, 0.5), (0.12, 0.85)] {
            for i in 0..3 {
                let i = i as f32;
                let (half, y) = (s * (0.5 - i * 0.12), 0.62 - i * s * 0.32);
                let tree = vec![g(x - half, y), g(x + half, y), g(x, y - s * 0.52)];
                m.ink(
                    &Shape::new().polygon(tree),
                    color(mix([38, 39, 43], [62, 63, 68], i / 3.0), 1.0),
                );
            }
        }
        self.shake *= (-elapsed * 0.9).exp();
        let mut flakes = Shape::new();
        for f in &mut self.flakes {
            f.1 += f.2 * elapsed * (1.0 + self.shake * 3.0);
            f.0 += ((f.1 * 20.0 + f.2 * 90.0).sin() * 0.06
                + (self.rng.roll() - 0.5) * self.shake * 1.5)
                * elapsed;
            if f.1 > 0.9 {
                f.1 = 0.0;
            }
            f.0 = f.0.rem_euclid(1.0);
            flakes = flakes.circle(
                g(f.0 * 2.0 - 1.0, f.1 * 2.0 - 1.0),
                0.8 + f.2 * 7.0 * r / 130.0,
            );
        }
        m.ink(&flakes, color([255; 3], 0.95));
        c.shape(&Shape::new().circle((cx, cy), r), |x, y| {
            globe.px[(y - top as usize).min(side - 1) * side + (x - left as usize).min(side - 1)]
        });
        c.ink(
            &Shape::new().ring((cx, cy), r, r, 0.0, 1.2),
            color([255; 3], 0.3),
        );
        c.ink(
            &Shape::new().arc((cx, cy), r * 0.86, -1.2, -0.45, 1.4),
            color([255; 3], 0.4),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toutes_les_scenes_dans_tous_les_reglages() {
        let mut m = Image::new(160, 90);
        let mut wall = Image::new(160, 90);
        wall.px.fill(0xFF20_4060);
        for (scene, name) in NAMES.iter().enumerate() {
            for (form, level) in [(0.0, 0.0), (1.0, 1.0), (0.5, 0.4)] {
                let mut s = Scenes::default();
                let style = Style {
                    scene,
                    palette: scene,
                    form,
                    symmetry: form < 0.6,
                };
                for i in 0..12 {
                    let beat = if i % 6 == 0 { 1.0 } else { 0.3 };
                    s.draw(
                        &mut m.canvas(),
                        &style,
                        palette(scene, [80, 90, 200]),
                        (i % 2 == 0).then_some(&wall),
                        Beat {
                            bands: &[level; BANDS],
                            beat,
                            elapsed: 0.1,
                        },
                    );
                }
                assert!(m.px.iter().all(|p| p >> 24 >= 240), "{}", NAMES[scene]);
                if level > 0.3 {
                    assert!(m.px.iter().any(|p| *p != m.px[0]), "{name} vide");
                }
            }
        }
    }

    #[test]
    fn maree_redessine_juste_ce_qui_change() {
        let (style, mut wall) = (Style::default(), Image::new(320, 180));
        wall.px.fill(0xFF20_4060);
        let (mut a, mut b) = (Image::new(320, 180), Image::new(320, 180));
        let (mut quick, mut full) = (Scenes::default(), Scenes::default());
        for i in 0..80 {
            let level = (i as f32 * 0.3).sin().abs();
            let sound = Beat {
                bands: &[level; BANDS],
                beat: level,
                elapsed: 0.03,
            };
            let p = palette(1, [0; 3]);
            quick.draw(&mut a.canvas(), &style, p, Some(&wall), sound);
            full.restart();
            full.draw(&mut b.canvas(), &style, p, Some(&wall), sound);
            assert!(a.px == b.px, "image {i}");
        }
        assert!(quick.top.is_some_and(|t| t > 0));
    }

    #[test]
    fn fondu_et_melange() {
        assert_eq!(blend(0xFF10_2030, 0xFFF0_E0D0, 0), 0xFF10_2030);
        assert_eq!(blend(0xFF10_2030, 0xFFF0_E0D0, 255), 0xFFF0_E0D0);
        let mut px = [0xFFFF_FFFF];
        fade(&mut px, &[0xFF00_0000], 128);
        assert!((0x7E..=0x82).contains(&(px[0] & 255)));
    }

    #[test]
    fn neige() {
        let mut m = Image::new(140, 140);
        let mut s = Snow::new(60);
        s.shake();
        for _ in 0..200 {
            s.draw(
                &mut m.canvas(),
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 140.0,
                    h: 140.0,
                },
                0.05,
            );
        }
        assert!(
            s.flakes
                .iter()
                .all(|f| (0.0..=1.0).contains(&f.0) && f.1 <= 1.0)
        );
    }
}
