//! Fonds d'écran originaux, calculés pixel par pixel comme dans les maquettes.

use crate::paint::{Image, Rect, color};
use crate::scenes::Rng;
use crate::theme::{AMBER, mix};
use serde::{Deserialize, Serialize};
use std::f32::consts::E;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Art {
    Lames,
    Soie,
    Horizon,
}

impl Art {
    pub const ALL: [(Art, &str); 3] = [
        (Self::Lames, "Lames"),
        (Self::Soie, "Soie"),
        (Self::Horizon, "Horizon"),
    ];
}

/// Centre, rayon, sens, largeur du halo, couleur, intensité.
type Blade = (f32, f32, f32, f32, f32, [f32; 3], f32);
const BLADES: [Blade; 5] = [
    (2350.0, -250.0, 1750.0, 1.0, 520.0, [40.0, 86.0, 235.0], 0.9),
    (
        -700.0,
        1500.0,
        1500.0,
        -1.0,
        330.0,
        [70.0, 130.0, 255.0],
        1.0,
    ),
    (
        2700.0,
        1750.0,
        1720.0,
        1.0,
        300.0,
        [38.0, 98.0, 246.0],
        1.05,
    ),
    (
        -320.0,
        -900.0,
        1560.0,
        -1.0,
        230.0,
        [96.0, 92.0, 240.0],
        0.85,
    ),
    (
        1500.0,
        2500.0,
        1690.0,
        -1.0,
        200.0,
        [60.0, 170.0, 255.0],
        0.95,
    ),
];

fn exp(v: f32) -> f32 {
    E.powf(v)
}

/// Rend chaque ligne, du haut vers le bas, en pixels opaques.
pub fn rows(art: Art, w: usize, h: usize, mut line: impl FnMut(&[u32])) {
    let k = (1920.0 / w as f32).min(1080.0 / h as f32);
    let shift = ((1920.0 - w as f32 * k) / 2.0, (1080.0 - h as f32 * k) / 2.0);
    let mut rng = Rng(91);
    let mut row = vec![0u32; w];
    for j in 0..h {
        let y = j as f32 * k + shift.1;
        for (i, out) in row.iter_mut().enumerate() {
            let x = i as f32 * k + shift.0;
            let grain = rng.roll();
            let c = match art {
                Art::Lames => lames(x, y),
                Art::Soie => soie(x, y),
                Art::Horizon => horizon(x, y, rng.roll()),
            };
            let ch = |v: f32| {
                // Les hautes lumières se tassent en douceur ; le grain évite les bandes.
                (255.0 * (1.0 - exp(-v / 190.0)) + (grain - 0.5) * 3.0).clamp(0.0, 255.0) as u32
            };
            *out = 0xFF00_0000 | ch(c[0]) << 16 | ch(c[1]) << 8 | ch(c[2]);
        }
        line(&row);
    }
}

fn lames(x: f32, y: f32) -> [f32; 3] {
    let mut c = [2.0, 3.0, 8.0];
    for (cx, cy, r, side, wide, ink, power) in BLADES {
        let (dx, dy) = (x - cx, y - cy);
        let q = (dx.hypot(dy) - r) * side;
        if q <= -3.0 {
            continue;
        }
        let cover = ((q + 1.0) / 2.0).clamp(0.0, 1.0);
        let e = exp(-q.max(0.0) / wide);
        let a = 0.35 + 0.65 * (0.5 + 0.5 * ((dx - dy) * 0.0021 + r).sin());
        let edge = exp(-q * q / 5.0) * a;
        let high = exp(-q.max(0.0) / (wide * 0.16)) * a;
        let v = power * a * cover;
        let keep = [0.16, 0.16, 0.18];
        let (glow, line) = ([104.5, 112.75, 60.0], [170.0, 200.0, 235.0]);
        for i in 0..3 {
            c[i] += c[i] * (keep[i] - 1.0) * cover;
            c[i] += ink[i] * e * v + glow[i] * high * v + line[i] * edge;
        }
    }
    c
}

fn soie(x: f32, y: f32) -> [f32; 3] {
    let (u, v) = (x / 1080.0, y / 1080.0);
    let w = 0.55 * (u * 2.1 + 0.9 * (v * 2.6 + 0.4).sin()).sin() + 0.22 * (u * 4.3 - v * 3.1).sin();
    let s = 0.5 + 0.5 * ((v * 1.75 + u * 0.62 + w) * 4.1).sin();
    let (f, h) = (s.powf(2.6), s.powi(16));
    let shade = 0.35 + 0.65 * (0.5 + 0.5 * (u * 1.5 - v * 1.1 + 1.1).sin());
    let z = 0.5 + 0.5 * (u * 1.7 + v * 2.2).sin();
    let ch = |base: f32, a: f32, b: f32, lit: f32| {
        base + f * shade * (a + (b - a) * z) + h * shade * lit
    };
    [
        ch(10.0, 150.0, 226.0, 70.0),
        ch(7.0, 44.0, 112.0, 92.0),
        ch(16.0, 104.0, 66.0, 96.0),
    ]
}

fn horizon(x: f32, y: f32, luck: f32) -> [f32; 3] {
    let q = (x - 1010.0).hypot(y - 2560.0) - 1810.0;
    let a = exp(-((x - 1230.0) / 620.0).powi(2));
    if q <= 0.0 {
        let (e, e2) = (exp(q / 16.0) * a, exp(q / 120.0));
        return [
            3.0 + 200.0 * e + 16.0 * e2,
            5.0 + 150.0 * e + 34.0 * e2,
            10.0 + 120.0 * e + 44.0 * e2,
        ];
    }
    let (e1, e2, e3) = (exp(-q / 26.0), exp(-q / 95.0), exp(-q / 330.0));
    let star = if luck > 0.99955 && q > 60.0 {
        60.0 + (luck - 0.99955) * 377_000.0
    } else {
        0.0
    };
    [
        4.0 + 255.0 * e1 * a + 155.0 * e2 * a + 70.0 * e3 * a + 38.0 * e2 * (1.0 - a) + star,
        6.0 + 240.0 * e1 * a
            + 122.0 * e2 * a
            + 78.0 * e3 * (0.25 + a)
            + 96.0 * e2 * (1.0 - a)
            + star,
        14.0 + 215.0 * e1 * a
            + 92.0 * e2 * a
            + 150.0 * e3 * (0.35 + a * 0.7)
            + 112.0 * e2 * (1.0 - a)
            + star,
    ]
}

/// Fichier BMP 24 bits, lisible par Windows comme fond d'écran.
pub fn bmp(art: Art, w: usize, h: usize) -> Vec<u8> {
    let stride = (w * 3).next_multiple_of(4);
    let size = (stride * h) as u32;
    let mut out = Vec::with_capacity(54 + size as usize);
    out.extend(b"BM");
    let header = [
        54 + size,
        0,
        54,
        40,
        w as u32,
        (h as u32).wrapping_neg(),
        1 | 24 << 16,
        0,
        size,
        0,
        0,
        0,
        0,
    ];
    header.iter().for_each(|v| out.extend(v.to_le_bytes()));
    rows(art, w, h, |row| {
        let start = out.len();
        row.iter().for_each(|p| out.extend(&p.to_le_bytes()[..3]));
        out.resize(start + stride, 0);
    });
    out
}

/// Logo de Lucarne : une fenêtre à quatre carreaux, dont un éclairé.
pub fn logo(side: usize) -> Image {
    let n = side as f32;
    let mut out = Image::new(side, side);
    let mut c = out.canvas();
    let area = Rect {
        x: n * 0.03,
        y: n * 0.03,
        w: n * 0.94,
        h: n * 0.94,
    };
    c.fill(area, n * 0.21, |_, y| {
        color(mix([54, 54, 58], [26, 26, 29], y as f32 / n), 1.0)
    });
    c.rim(area, n * 0.21, n * 0.016, [255; 3], |_, v| 0.34 - 0.24 * v);
    // Une seule vitre est éclairée.
    for i in 0..4usize {
        let at = |k: usize| n * (0.27 + 0.245 * k as f32);
        let r = Rect {
            x: at(i % 2),
            y: at(i / 2),
            w: n * 0.215,
            h: n * 0.215,
        };
        let ink = if i == 1 {
            color(AMBER, 1.0)
        } else {
            color([240, 240, 238], 0.9)
        };
        c.fill(r, n * 0.03, |_, _| ink);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonds_complets() {
        for (art, name) in Art::ALL {
            let b = bmp(art, 65, 40);
            assert_eq!(b.len(), 54 + 196 * 40, "{name}");
            assert!(b[54..].iter().max() > Some(&90), "{name} trop sombre");
        }
    }
}
