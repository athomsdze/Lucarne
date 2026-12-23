//! Formes lissées : polygones, traits arrondis et tracés au format SVG.

use crate::paint::{Canvas, over, scale};
use std::f32::consts::{PI, TAU};

pub type Point = (f32, f32);

/// Contours fermés. Le remplissage couvre tout ce qui est entouré au moins une fois.
#[derive(Debug, Clone, Default)]
pub struct Shape {
    loops: Vec<Vec<Point>>,
}

impl Shape {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn polygon(mut self, points: Vec<Point>) -> Self {
        self.add(points);
        self
    }

    fn add(&mut self, mut points: Vec<Point>) {
        if points.len() < 3 || points.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
            return;
        }
        // Même sens de rotation partout : deux morceaux superposés s'ajoutent, sans se percer.
        let area: f32 = (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        if area < 0.0 {
            points.reverse();
        }
        self.loops.push(points);
    }

    pub fn ellipse(mut self, c: Point, rx: f32, ry: f32, turn: f32) -> Self {
        self.add(ellipse_points(c, rx, ry, turn));
        self
    }

    pub fn circle(self, c: Point, r: f32) -> Self {
        self.ellipse(c, r, r, 0.0)
    }

    /// Trait à bouts ronds passant par ces points.
    pub fn stroke(mut self, line: &[Point], width: f32) -> Self {
        self.trace(line, width);
        self
    }

    pub fn trace(&mut self, line: &[Point], width: f32) {
        let r = width / 2.0;
        if line.len() == 1 {
            self.add(ellipse_points(line[0], r, r, 0.0));
        }
        let n = ((r * 2.0) as usize).clamp(3, 14);
        for s in line.windows(2) {
            let a = (s[1].1 - s[0].1).atan2(s[1].0 - s[0].0);
            let mut points = Vec::with_capacity(2 * n + 2);
            for (center, from) in [(s[1], a - PI / 2.0), (s[0], a + PI / 2.0)] {
                for i in 0..=n {
                    let t = from + PI * i as f32 / n as f32;
                    points.push((center.0 + t.cos() * r, center.1 + t.sin() * r));
                }
            }
            self.add(points);
        }
    }

    /// Contour d'une ellipse.
    pub fn ring(self, c: Point, rx: f32, ry: f32, turn: f32, width: f32) -> Self {
        let mut p = ellipse_points(c, rx, ry, turn);
        p.push(p[0]);
        self.stroke(&p, width)
    }

    /// Arc de cercle, de l'angle `from` à `to`, 0 étant en haut.
    pub fn arc(self, c: Point, r: f32, from: f32, to: f32, width: f32) -> Self {
        let n = (((to - from).abs() * r / 3.0) as usize).clamp(2, 160);
        let at = |i: usize| from + (to - from) * i as f32 / n as f32;
        let line: Vec<Point> = (0..=n)
            .map(|i| (c.0 + at(i).sin() * r, c.1 - at(i).cos() * r))
            .collect();
        self.stroke(&line, width)
    }
}

fn ellipse_points(c: Point, rx: f32, ry: f32, turn: f32) -> Vec<Point> {
    let n = (6.0 + 6.0 * rx.max(ry).max(0.0).sqrt()) as usize;
    let (s, k) = turn.sin_cos();
    (0..n)
        .map(|i| {
            let (y, x) = (TAU * i as f32 / n as f32).sin_cos();
            let (x, y) = (x * rx, y * ry);
            (c.0 + x * k - y * s, c.1 + x * s + y * k)
        })
        .collect()
}

impl Canvas<'_> {
    pub fn shape(&mut self, s: &Shape, mut paint: impl FnMut(usize, usize) -> u32) {
        let all = || s.loops.iter().flatten();
        if all().next().is_none() {
            return;
        }
        let low = |v: f32| v.floor().max(0.0) as usize;
        let high = |v: f32, max: usize| (v.ceil().max(0.0) as usize).min(max);
        let x0 = low(all().map(|p| p.0).fold(f32::MAX, f32::min));
        let y0 = low(all().map(|p| p.1).fold(f32::MAX, f32::min));
        let x1 = high(all().map(|p| p.0).fold(f32::MIN, f32::max), self.w);
        let y1 = high(all().map(|p| p.1).fold(f32::MIN, f32::max), self.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut cover = vec![0.0f32; (w + 2) * h];
        for l in &s.loops {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                let m = |p: Point| (p.0 - x0 as f32, p.1 - y0 as f32);
                edge(&mut cover, w, h, m(a), m(b));
            }
        }
        for (y, row) in cover.chunks_exact(w + 2).enumerate() {
            let line = &mut self.px[(y0 + y) * self.w + x0..][..w];
            let mut sum = 0.0;
            for (x, (p, c)) in line.iter_mut().zip(row).enumerate() {
                sum += c;
                let a = (sum.abs().min(1.0) * 255.0 + 0.5) as u32;
                if a > 0 {
                    let ink = paint(x0 + x, y0 + y);
                    *p = over(*p, if a == 255 { ink } else { scale(ink, a) });
                }
            }
        }
    }

    pub fn ink(&mut self, s: &Shape, ink: u32) {
        self.shape(s, |_, _| ink);
    }
}

/// Ajoute au tampon la surface exacte couverte à droite d'un bord.
fn edge(cover: &mut [f32], w: usize, h: usize, a: Point, b: Point) {
    if a.1 == b.1 {
        return;
    }
    let (sign, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
    let slope = (b.0 - a.0) / (b.1 - a.1);
    let from = a.1.max(0.0);
    let mut x = a.0 + (from - a.1) * slope;
    let limit = w as f32;
    for y in from as usize..(b.1.ceil().max(0.0) as usize).min(h) {
        let dy = b.1.min(y as f32 + 1.0) - a.1.max(y as f32);
        let next = x + slope * dy;
        let d = dy * sign;
        let (l, r) = (x.min(next).clamp(0.0, limit), x.max(next).clamp(0.0, limit));
        x = next;
        let row = &mut cover[y * (w + 2)..][..w + 2];
        let (li, ri) = (l as usize, r.ceil() as usize);
        if ri <= li + 1 {
            let part = (l + r) / 2.0 - li as f32;
            row[li] += d * (1.0 - part);
            row[li + 1] += d * part;
            continue;
        }
        // Le bord traverse plusieurs pixels. `area(e)` : surface à droite du bord et à gauche
        // de l'abscisse `e` ; sa variation donne la couverture de chaque pixel.
        let area = |e: f32| {
            if e >= r {
                e - (l + r) / 2.0
            } else {
                (e - l).max(0.0).powi(2) * 0.5 / (r - l)
            }
        };
        let mut before = 0.0;
        for (i, v) in row[li..=ri].iter_mut().enumerate() {
            let at = (li + i) as f32;
            let now = area(at + 1.0) - area(at);
            *v += d * (now - before);
            before = now;
        }
    }
}
/// Lit un tracé SVG (`M L H V C S A Z`, absolus ou relatifs) en lignes brisées.
pub fn svg(d: &str) -> Vec<Vec<Point>> {
    let mut t = Tokens(d.as_bytes());
    let mut out: Vec<Vec<Point>> = Vec::new();
    let (mut p, mut start, mut control) = ((0.0, 0.0), (0.0, 0.0), None);
    let mut cmd = b' ';
    while let Some(c) = t.command(cmd) {
        cmd = c;
        let rel = if c.is_ascii_lowercase() {
            p
        } else {
            (0.0, 0.0)
        };
        let mut pair = || Some((t.number()? + rel.0, t.number()? + rel.1));
        let mut bend = None;
        match c.to_ascii_uppercase() {
            b'M' => {
                let Some(to) = pair() else { break };
                (p, start) = (to, to);
                out.push(vec![p]);
                cmd = if c == b'M' { b'L' } else { b'l' };
            }
            b'Z' => {
                p = start;
                push(&mut out, p);
                cmd = b' ';
            }
            b'L' => {
                let Some(to) = pair() else { break };
                p = to;
                push(&mut out, p);
            }
            b'H' | b'V' => {
                let Some(v) = t.number() else { break };
                if c.eq_ignore_ascii_case(&b'H') {
                    p.0 = v + rel.0;
                } else {
                    p.1 = v + rel.1;
                }
                push(&mut out, p);
            }
            k @ (b'C' | b'S') => {
                let first = if k == b'C' {
                    pair()
                } else {
                    Some(control.map_or(p, |q: Point| (2.0 * p.0 - q.0, 2.0 * p.1 - q.1)))
                };
                let (Some(a), Some(b), Some(to)) = (first, pair(), pair()) else {
                    break;
                };
                for i in 1..=12 {
                    let s = i as f32 / 12.0;
                    let r = 1.0 - s;
                    let f = |p: f32, a: f32, b: f32, q: f32| {
                        r * r * r * p + 3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s * q
                    };
                    push(&mut out, (f(p.0, a.0, b.0, to.0), f(p.1, a.1, b.1, to.1)));
                }
                bend = Some(b);
                p = to;
            }
            b'A' => {
                let v: Option<Vec<f32>> = (0..3).map(|_| t.number()).collect();
                let (Some(v), Some(large), Some(sweep)) = (v, t.flag(), t.flag()) else {
                    break;
                };
                let (Some(x), Some(y)) = (t.number(), t.number()) else {
                    break;
                };
                let to = (x + rel.0, y + rel.1);
                arc(&mut out, p, to, (v[0], v[1]), large, sweep);
                p = to;
            }
            _ => break,
        }
        control = bend;
    }
    out
}

fn push(out: &mut [Vec<Point>], p: Point) {
    if let Some(l) = out.last_mut() {
        l.push(p);
    }
}

/// Arc sans inclinaison, le seul cas utilisé par nos dessins.
fn arc(out: &mut [Vec<Point>], a: Point, b: Point, (rx, ry): Point, large: bool, sweep: bool) {
    let (dx, dy) = ((a.0 - b.0) / 2.0 / rx, (a.1 - b.1) / 2.0 / ry);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 || !len.is_finite() {
        return push(out, b);
    }
    let grow = len.max(1.0);
    let (rx, ry, dx, dy) = (rx * grow, ry * grow, dx / grow, dy / grow);
    let len = len / grow;
    let k = (1.0 / (len * len) - 1.0).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * dy, -k * dx);
    let from = (dy - cy).atan2(dx - cx);
    let mut turn = (-dy - cy).atan2(-dx - cx) - from;
    if sweep && turn < 0.0 {
        turn += TAU;
    } else if !sweep && turn > 0.0 {
        turn -= TAU;
    }
    let center = (cx * rx + (a.0 + b.0) / 2.0, cy * ry + (a.1 + b.1) / 2.0);
    let n = ((turn.abs() * 8.0) as usize).max(3);
    for i in 1..=n {
        let t = from + turn * i as f32 / n as f32;
        push(out, (center.0 + t.cos() * rx, center.1 + t.sin() * ry));
    }
}

struct Tokens<'a>(&'a [u8]);

impl Tokens<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\n', rest @ ..] = self.0 {
            self.0 = rest;
        }
    }

    /// Prochaine commande ; sans lettre, la précédente se répète.
    fn command(&mut self, last: u8) -> Option<u8> {
        self.skip();
        match self.0 {
            [c, rest @ ..] if c.is_ascii_alphabetic() => {
                self.0 = rest;
                Some(*c)
            }
            [_, ..] if last != b' ' => Some(last),
            _ => None,
        }
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let (c, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*c == b'1')
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let mut dot = false;
        let n = self
            .0
            .iter()
            .enumerate()
            .take_while(|(i, c)| match c {
                b'-' => *i == 0,
                b'.' => !std::mem::replace(&mut dot, true),
                c => c.is_ascii_digit(),
            })
            .count();
        let (text, rest) = self.0.split_at(n);
        self.0 = rest;
        std::str::from_utf8(text).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Image;

    fn covered(s: &Shape) -> f32 {
        let mut m = Image::new(40, 40);
        m.canvas().ink(s, 0xFFFF_FFFF);
        m.px.iter().map(|p| (p >> 24) as f32 / 255.0).sum()
    }

    #[test]
    fn surfaces_exactes() {
        let tri = Shape::new().polygon(vec![(5.0, 5.0), (35.0, 5.0), (5.0, 35.0)]);
        assert!((covered(&tri) - 450.0).abs() < 2.0, "{}", covered(&tri));
        let flat = Shape::new().polygon(vec![(3.0, 10.0), (37.0, 11.0), (37.0, 21.0), (3.0, 20.0)]);
        assert!((covered(&flat) - 340.0).abs() < 2.0, "{}", covered(&flat));
        let disc = Shape::new().circle((20.0, 20.0), 12.0);
        assert!((covered(&disc) - PI * 144.0).abs() < 8.0);
        // Deux formes superposées de sens contraires ne se percent pas.
        let twice = tri
            .clone()
            .polygon(vec![(5.0, 35.0), (35.0, 5.0), (5.0, 5.0)]);
        assert!((covered(&twice) - 450.0).abs() < 25.0);
        // Hors de l'image ou incomplet : rien, sans plantage.
        covered(&Shape::new().circle((-30.0, 90.0), 50.0));
        assert_eq!(
            covered(&Shape::new().polygon(vec![(1.0, f32::NAN); 4])),
            0.0
        );
    }

    #[test]
    fn traces_svg() {
        let l = svg("M7 6l-4 4l4 4M13 6l4 4l-4 4");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], [(7.0, 6.0), (3.0, 10.0), (7.0, 14.0)]);
        let round = svg("M10 3a7 7 0 1 0 0 14a7 7 0 0 0 0-14z");
        assert!(
            round[0]
                .iter()
                .all(|p| ((p.0 - 10.0).hypot(p.1 - 10.0) - 7.0).abs() < 0.02)
        );
        assert_eq!(svg("M7.500.5h.01")[0], [(7.5, 0.5), (7.51, 0.5)]);
        assert!(svg("L??").is_empty());
    }
}
