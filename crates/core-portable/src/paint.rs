//! Dessin logiciel. Pixels `0xAARRGGBB` à alpha prémultiplié, le format attendu par Windows.

// Décalages et masques de couleurs : l'ordre habituel se lit mieux que des parenthèses partout.
#![allow(clippy::precedence)]

use crate::theme::Rgb;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// Transparence d'un texte, un octet par pixel.
#[derive(Debug, Clone, Default)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub a: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn color(c: Rgb, alpha: f32) -> u32 {
    let a = alpha.clamp(0.0, 1.0);
    let ch = |v: u8| (f32::from(v) * a) as u32;
    ((a * 255.0) as u32) << 24 | ch(c[0]) << 16 | ch(c[1]) << 8 | ch(c[2])
}

/// Multiplie les quatre composantes par `a / 255`.
pub fn scale(c: u32, a: u32) -> u32 {
    let a = a + (a >> 7);
    ((c & 0x00FF_00FF) * a >> 8) & 0x00FF_00FF | ((c >> 8 & 0x00FF_00FF) * a) & 0xFF00_FF00
}

/// Pose `s` sur `d`. Les deux doivent être prémultipliés.
pub fn over(d: u32, s: u32) -> u32 {
    s + scale(d, 255 - (s >> 24))
}

/// Ramène une image quelconque à des pixels prémultipliés valides.
pub fn sanitize(px: &mut [u32]) {
    let opaque = px.iter().all(|p| p >> 24 == 0);
    for p in px {
        if opaque {
            *p |= 0xFF00_0000;
        }
        let a = *p >> 24;
        let ch = |s: u32| (*p >> s & 255).min(a) << s;
        *p = a << 24 | ch(16) | ch(8) | ch(0);
    }
}

/// Distance signée au bord d'un rectangle arrondi, négative à l'intérieur.
fn distance(x: f32, y: f32, r: Rect, radius: f32) -> f32 {
    let qx = (x - r.x - r.w / 2.0).abs() - r.w / 2.0 + radius;
    let qy = (y - r.y - r.h / 2.0).abs() - r.h / 2.0 + radius;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

pub struct Canvas<'a> {
    pub w: usize,
    pub h: usize,
    pub px: &'a mut [u32],
}

impl Canvas<'_> {
    /// Parcourt les pixels à moins de `margin` du rectangle : `f(x, y, distance)`.
    fn around(
        &mut self,
        r: Rect,
        radius: f32,
        margin: f32,
        mut f: impl FnMut(usize, usize, f32) -> u32,
    ) {
        let span = |a: f32, b: f32, max: usize| {
            ((a - margin).floor().max(0.0) as usize).min(max)
                ..((b + margin).ceil().max(0.0) as usize).min(max)
        };
        let columns = span(r.x, r.x + r.w, self.w);
        for y in span(r.y, r.y + r.h, self.h) {
            for x in columns.clone() {
                let d = distance(x as f32 + 0.5, y as f32 + 0.5, r, radius);
                if d < margin {
                    let s = f(x, y, d);
                    if s != 0 {
                        let p = &mut self.px[y * self.w + x];
                        *p = over(*p, s);
                    }
                }
            }
        }
    }

    pub fn fill(&mut self, r: Rect, radius: f32, mut paint: impl FnMut(usize, usize) -> u32) {
        self.around(r, radius, 0.5, |x, y, d| {
            let s = paint(x, y);
            if d <= -0.5 {
                s
            } else {
                scale(s, ((0.5 - d) * 255.0) as u32)
            }
        });
    }

    /// Ombre extérieure douce ; l'intérieur est supposé recouvert ensuite.
    pub fn shadow(&mut self, r: Rect, radius: f32, spread: f32, alpha: f32) {
        self.around(r, radius, spread, |_, _, d| {
            let t = 1.0 - (d / spread).clamp(0.0, 1.0);
            color([0; 3], alpha * t * t)
        });
    }

    /// Liseré d'un pixel, à l'intérieur du bord. `alpha(x, y)` donne son intensité.
    pub fn rim(
        &mut self,
        r: Rect,
        radius: f32,
        width: f32,
        c: Rgb,
        alpha: impl Fn(f32, f32) -> f32,
    ) {
        self.around(r, radius, 0.5, |x, y, d| {
            let line = (width / 2.0 + 0.5 - (d + width / 2.0).abs()).clamp(0.0, 1.0);
            if line == 0.0 {
                return 0;
            }
            let (u, v) = ((x as f32 - r.x) / r.w, (y as f32 - r.y) / r.h);
            color(c, alpha(u, v) * line)
        });
    }

    pub fn mask(&mut self, m: &Mask, x: i32, y: i32, c: Rgb, alpha: f32) {
        let ink = color(c, alpha);
        for (row, line) in m.a.chunks_exact(m.w.max(1)).enumerate() {
            let Some(py) = usize::try_from(y + row as i32).ok().filter(|v| *v < self.h) else {
                continue;
            };
            for (col, &a) in line.iter().enumerate() {
                if a != 0
                    && let Some(px) = usize::try_from(x + col as i32).ok().filter(|v| *v < self.w)
                {
                    let p = &mut self.px[py * self.w + px];
                    *p = over(*p, scale(ink, u32::from(a)));
                }
            }
        }
    }

    /// Dessine l'image dans un carré de côté `size`, avec lissage. `alpha` de 0 à 255.
    pub fn image(&mut self, m: &Image, x: f32, y: f32, size: f32, alpha: u32) {
        if m.w == 0 || size < 1.0 {
            return;
        }
        let step = m.w as f32 / size;
        let exact = (step - 1.0).abs() < 1e-4 && x.fract() == 0.0 && y.fract() == 0.0;
        let span = |a: f32, max: usize| {
            (a.floor().max(0.0) as usize).min(max)..((a + size).ceil().max(0.0) as usize).min(max)
        };
        let columns = span(x, self.w);
        for py in span(y, self.h) {
            let sy = (py as f32 + 0.5 - y) * step - 0.5;
            for px in columns.clone() {
                let sx = (px as f32 + 0.5 - x) * step - 0.5;
                let s = if exact {
                    m.at(sx.round() as i32, sy.round() as i32)
                } else {
                    m.soft(sx, sy, step)
                };
                if s != 0 {
                    let p = &mut self.px[py * self.w + px];
                    *p = over(*p, scale(s, alpha));
                }
            }
        }
    }
}

impl Image {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![0; w * h],
        }
    }

    pub fn canvas(&mut self) -> Canvas<'_> {
        Canvas {
            w: self.w,
            h: self.h,
            px: &mut self.px,
        }
    }

    fn at(&self, x: i32, y: i32) -> u32 {
        match (usize::try_from(x), usize::try_from(y)) {
            (Ok(x), Ok(y)) if x < self.w && y < self.h => self.px[y * self.w + x],
            _ => 0,
        }
    }

    /// Lecture entre quatre pixels ; transparent hors de l'image.
    fn smooth(&self, x: f32, y: f32) -> u32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (((x - x0) * 256.0) as u32, ((y - y0) * 256.0) as u32);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let row = |y| blend(self.at(x0, y), self.at(x0 + 1, y), fx);
        blend(row(y0), row(y0 + 1), fy)
    }

    /// Même lecture, bords prolongés : pour agrandir un fond.
    pub fn stretch(&self, x: f32, y: f32) -> u32 {
        self.smooth(
            x.clamp(0.0, self.w as f32 - 1.01),
            y.clamp(0.0, self.h as f32 - 1.01),
        )
    }

    /// Lecture pour une image réduite `step` fois : moyenne de plusieurs points, sans crénelage.
    pub fn soft(&self, x: f32, y: f32, step: f32) -> u32 {
        let n = (step.ceil() as i32).clamp(1, 6);
        if n == 1 {
            return self.smooth(x, y);
        }
        let mut sum = [0u32; 4];
        for j in 0..n {
            for i in 0..n {
                let at = |v: i32| ((v as f32 + 0.5) / n as f32 - 0.5) * step;
                let p = self.smooth(x + at(i), y + at(j));
                for (k, s) in sum.iter_mut().enumerate() {
                    *s += p >> (8 * k) & 255;
                }
            }
        }
        let all = (n * n) as u32;
        let ch = |k: usize| ((sum[k] + all / 2) / all) << (8 * k);
        ch(0) | ch(1) | ch(2) | ch(3)
    }

    /// Réduction par moyenne des surfaces, sans crénelage.
    pub fn shrink(&self, w: usize, h: usize) -> Self {
        let mut out = Self::new(w, h);
        let (kx, ky) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        for y in 0..h {
            for x in 0..w {
                let (x0, x1) = (x as f32 * kx, (x + 1) as f32 * kx);
                let (y0, y1) = (y as f32 * ky, (y + 1) as f32 * ky);
                let (mut sum, mut total) = ([0.0f32; 4], 0.0);
                for sy in y0 as usize..(y1.ceil() as usize).min(self.h) {
                    let wy = y1.min(sy as f32 + 1.0) - y0.max(sy as f32);
                    for sx in x0 as usize..(x1.ceil() as usize).min(self.w) {
                        let k = wy * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32));
                        let p = self.px[sy * self.w + sx];
                        for (i, s) in sum.iter_mut().enumerate() {
                            *s += (p >> (8 * i) & 255) as f32 * k;
                        }
                        total += k;
                    }
                }
                let ch = |i: usize| ((sum[i] / total) as u32) << (8 * i);
                out.px[y * w + x] = ch(0) | ch(1) | ch(2) | ch(3);
            }
        }
        out
    }

    /// Gauche, haut, droite et bas de ce qui se voit, sans compter `margin` pixels au bord.
    pub fn content(&self, margin: usize) -> Option<[usize; 4]> {
        let mut found: Option<[usize; 4]> = None;
        for y in margin..self.h.saturating_sub(margin) {
            for x in margin..self.w.saturating_sub(margin) {
                if self.px[y * self.w + x] >> 24 > 8 {
                    let b = found.get_or_insert([x, y, x + 1, y + 1]);
                    *b = [b[0].min(x), b[1], b[2].max(x + 1), y + 1];
                }
            }
        }
        found
    }

    /// Agrandit la partie `b` au centre d'une image carrée, sans la déformer.
    pub fn enlarge(&self, b: [usize; 4], side: usize) -> Self {
        let (w, h) = ((b[2] - b[0]) as f32, (b[3] - b[1]) as f32);
        let step = w.max(h) / side as f32;
        let (cx, cy) = (b[0] as f32 + w / 2.0, b[1] as f32 + h / 2.0);
        let mut out = Self::new(side, side);
        for y in 0..side {
            for x in 0..side {
                let at = |v: usize| (v as f32 + 0.5 - side as f32 / 2.0) * step - 0.5;
                out.px[y * side + x] = self.soft(cx + at(x), cy + at(y), step);
            }
        }
        out
    }

    /// Flou proche d'une gaussienne : trois passes de moyenne glissante.
    pub fn blur(&mut self, radius: usize) {
        if radius == 0 || self.px.is_empty() {
            return;
        }
        let mut line = vec![0; self.w.max(self.h)];
        for _ in 0..3 {
            for y in 0..self.h {
                slide(&mut self.px, y * self.w, 1, self.w, radius, &mut line);
            }
            for x in 0..self.w {
                slide(&mut self.px, x, self.w, self.h, radius, &mut line);
            }
        }
    }

    /// Image opaque : avive les couleurs puis pose une teinte.
    pub fn tint(&mut self, saturation: f32, c: Rgb, amount: f32) {
        for p in &mut self.px {
            let rgb = [*p >> 16 & 255, *p >> 8 & 255, *p & 255].map(|v| v as f32);
            let grey = 0.213 * rgb[0] + 0.715 * rgb[1] + 0.072 * rgb[2];
            let ch = |i: usize| {
                let v = (grey + (rgb[i] - grey) * saturation).clamp(0.0, 255.0);
                (v + (f32::from(c[i]) - v) * amount) as u32
            };
            *p = 0xFF00_0000 | ch(0) << 16 | ch(1) << 8 | ch(2);
        }
    }

    /// Ajoute autour de l'image une marge portant une ombre douce décalée vers le bas.
    pub fn with_shadow(&self, margin: usize, drop: usize, alpha: f32) -> Self {
        let mut out = Self::new(self.w + 2 * margin, self.h + 2 * margin);
        for y in 0..self.h {
            for x in 0..self.w {
                let a = (self.px[y * self.w + x] >> 24) as f32 * alpha;
                if y + margin + drop < out.h {
                    out.px[(y + margin + drop) * out.w + x + margin] = (a as u32) << 24;
                }
            }
        }
        out.blur((margin / 3).max(1));
        for y in 0..self.h {
            for x in 0..self.w {
                let p = &mut out.px[(y + margin) * out.w + x + margin];
                *p = over(*p, self.px[y * self.w + x]);
            }
        }
        out
    }
}

/// Mélange deux pixels ; `t` de 0 à 256.
fn blend(a: u32, b: u32, t: u32) -> u32 {
    if a == b {
        return a;
    }
    let mix = |a: u32, b: u32| (a * (256 - t) + b * t) >> 8 & 0x00FF_00FF;
    mix(a & 0x00FF_00FF, b & 0x00FF_00FF) | mix(a >> 8 & 0x00FF_00FF, b >> 8 & 0x00FF_00FF) << 8
}

fn slide(px: &mut [u32], start: usize, step: usize, n: usize, radius: usize, line: &mut [u32]) {
    for i in 0..n {
        line[i] = px[start + i * step];
    }
    let get = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
    let r = radius as isize;
    let size = 2 * radius as u32 + 1;
    let mut sum = [0u32; 4];
    let mut add = |p: u32, sign: bool| {
        for (i, s) in sum.iter_mut().enumerate() {
            let v = p >> (8 * i) & 255;
            *s = if sign { *s + v } else { *s - v };
        }
        sum
    };
    for i in -r..r {
        add(get(i), true);
    }
    for i in 0..n as isize {
        let s = add(get(i + r), true);
        let ch = |k: usize| (s[k] / size) << (8 * k);
        px[start + i as usize * step] = ch(0) | ch(1) | ch(2) | ch(3);
        add(get(i - r), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(p: u32) -> bool {
        let a = p >> 24;
        [16, 8, 0].iter().all(|s| p >> s & 255 <= a)
    }

    #[test]
    fn petite_icone_agrandie() {
        let mut m = Image::new(48, 48);
        assert_eq!(m.content(0), None);
        for y in 20..30 {
            for x in 10..30 {
                m.px[y * 48 + x] = 0xFF80_8080;
            }
        }
        m.px[0] = 0xFFFF_FFFF;
        let b = m.content(2).unwrap();
        assert_eq!(b, [10, 20, 30, 30]);
        let big = m.enlarge(b, 40);
        assert_eq!(big.px[20 * 40 + 20], 0xFF80_8080);
        assert_eq!(big.px[2 * 40 + 20], 0);
        assert!(big.px.iter().all(|p| valid(*p)));
    }

    #[test]
    fn melange_sans_debordement() {
        let vals = [0, 1, 64, 127, 128, 200, 254, 255];
        for &a in &vals {
            for &b in &vals {
                let s = color([255, 128, 0], a as f32 / 255.0);
                let d = color([0, 255, 255], b as f32 / 255.0);
                assert!(valid(s) && valid(over(d, s)), "{a} {b}");
                assert_eq!(over(d, 0), d);
            }
            assert!(valid(scale(0xFFFF_FFFF, a)));
        }
        assert_eq!(over(0xFF12_3456, 0xFFAB_CDEF), 0xFFAB_CDEF);
    }

    #[test]
    fn nettoyage_des_icones() {
        let mut opaque = [0x0012_3456, 0x00FF_FFFF];
        sanitize(&mut opaque);
        assert_eq!(opaque, [0xFF12_3456, 0xFFFF_FFFF]);
        let mut bad = [0x40FF_FF00, 0];
        sanitize(&mut bad);
        assert_eq!(bad, [0x4040_4000, 0]);
    }

    #[test]
    fn rectangle_arrondi_reste_dans_ses_bords() {
        let mut m = Image::new(40, 30);
        m.canvas().fill(
            Rect {
                x: 5.0,
                y: 5.0,
                w: 30.0,
                h: 20.0,
            },
            8.0,
            |_, _| 0xFFFF_FFFF,
        );
        assert_eq!((m.at(20, 15), m.at(4, 15), m.at(5, 5)), (0xFFFF_FFFF, 0, 0));
        assert!(m.px.iter().all(|p| valid(*p)));
        // Rectangle hors de l'image : aucun plantage.
        m.canvas().fill(
            Rect {
                x: -90.0,
                y: 200.0,
                w: 30.0,
                h: 20.0,
            },
            8.0,
            |_, _| 0xFFFF_FFFF,
        );
        m.canvas().shadow(
            Rect {
                x: -5.0,
                y: 20.0,
                w: 90.0,
                h: 90.0,
            },
            8.0,
            12.0,
            0.6,
        );
        assert!(m.px.iter().all(|p| valid(*p)));
    }

    #[test]
    fn flou_et_reduction_gardent_un_aplat() {
        let mut m = Image {
            w: 20,
            h: 10,
            px: vec![0xFF20_4060; 200],
        };
        m.blur(4);
        assert!(m.px.iter().all(|p| *p == 0xFF20_4060));
        assert!(
            m.shrink(7, 3)
                .px
                .iter()
                .all(|p| (*p >> 24) >= 254 && (*p & 255).abs_diff(0x60) <= 1)
        );
        m.tint(1.0, [0; 3], 0.5);
        assert_eq!(m.px[0], 0xFF10_2030);
    }

    #[test]
    fn image_a_l_echelle_exacte_et_agrandie() {
        let src = Image {
            w: 4,
            h: 4,
            px: (0..16).map(|i| 0xFF00_0000 | i).collect(),
        };
        let mut out = Image::new(6, 6);
        out.canvas().image(&src, 1.0, 1.0, 4.0, 255);
        assert_eq!(
            (out.at(1, 1), out.at(4, 4), out.at(0, 0)),
            (0xFF00_0000, 0xFF00_000F, 0)
        );
        out.canvas().image(&src, -3.0, 2.5, 9.0, 128);
        assert!(out.px.iter().all(|p| valid(*p)));
        assert!(src.with_shadow(6, 2, 0.4).px.iter().all(|p| valid(*p)));
    }
}
