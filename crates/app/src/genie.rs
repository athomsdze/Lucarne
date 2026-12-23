//! Fenêtre qui se réduit en coulant vers son icône, avec des bandes de miniature.

use core_portable::settings::Reduction;
use std::time::Instant;
use sys_windows::Result;
use sys_windows::popup::{Stage, Thumbnail};
use sys_windows::screen::Bounds;
use sys_windows::windows_list::Window;

const SECONDS: f32 = 0.36;
const STRIPS: usize = 150;

pub struct Genie {
    /// Détruites avant leur fenêtre : l'ordre des champs compte.
    strips: Vec<Thumbnail>,
    _stage: Stage,
    size: (i32, i32),
    /// Rectangle de la fenêtre, dans le repère de l'écran.
    from: [f32; 4],
    /// Icône d'arrivée : milieu et haut.
    to: (f32, f32),
    kind: Reduction,
    start: Instant,
}

fn smooth(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

impl Genie {
    pub fn new(
        w: Window,
        frame: Bounds,
        icon: (i32, i32),
        kind: Reduction,
        screen: Bounds,
    ) -> Result<Option<Self>> {
        let n = match kind {
            Reduction::Aucune => return Ok(None),
            Reduction::Genie => STRIPS,
            _ => 1,
        };
        let stage = Stage::new(screen)?;
        let strips: Vec<Thumbnail> = (0..n).filter_map(|_| stage.strip(w)).collect();
        let Some(size) = strips.first().and_then(Thumbnail::source_size) else {
            return Ok(None);
        };
        let local = |v: i32, axis: usize| (v - screen[axis]) as f32;
        let g = Self {
            strips,
            _stage: stage,
            size,
            from: [
                local(frame[0], 0),
                local(frame[1], 1),
                local(frame[2], 0),
                local(frame[3], 1),
            ],
            to: (local(icon.0, 0), local(icon.1, 1)),
            kind,
            start: Instant::now(),
        };
        g.place(0.0);
        Ok(Some(g))
    }

    /// Rend `false` à la fin.
    pub fn frame(&self) -> bool {
        let t = self.start.elapsed().as_secs_f32() / SECONDS;
        self.place(t.min(1.0));
        t < 1.0
    }

    fn place(&self, t: f32) {
        let [l, top, r, bottom] = self.from;
        let (cx, cy) = self.to;
        let (w, h) = self.size;
        let whole = [0, 0, w, h];
        if self.kind != Reduction::Genie {
            // Aspiration : jusqu'à l'icône. Échelle : léger retrait sur place.
            let e = t * t;
            let (scale, x, y) = if self.kind == Reduction::Aspiration {
                let to = |a: f32, b: f32| a + (b - a) * e;
                (
                    1.0 - 0.95 * e,
                    to((l + r) / 2.0, cx),
                    to((top + bottom) / 2.0, cy),
                )
            } else {
                (1.0 - 0.14 * e, (l + r) / 2.0, (top + bottom) / 2.0)
            };
            let (hw, hh) = ((r - l) * scale / 2.0, (bottom - top) * scale / 2.0);
            let to = [x - hw, y - hh, x + hw, y + hh].map(|v| v.round() as i32);
            self.strips.iter().for_each(|s| s.place(whole, to, 1.0 - e));
            return;
        }
        // Les bords se creusent d'abord, puis l'image glisse dans l'entonnoir.
        let bend = smooth(t / 0.45);
        let slide = smooth((t - 0.22) / 0.78);
        let n = self.strips.len() as f32;
        let tip = 14.0;
        let edge = |y: f32| {
            let v = smooth((y - top) / (cy - top).max(1.0)) * bend;
            (l + (cx - tip - l) * v, r + (cx + tip - r) * v)
        };
        let travel = (cy - top) * slide;
        for (i, s) in self.strips.iter().enumerate() {
            let at = |f: f32| top + (bottom - top) * f / n + travel;
            let (a, b) = (at(i as f32), at(i as f32 + 1.0).min(cy));
            let (x0, x1) = edge((a + b) / 2.0);
            let cut = |f: f32| (h as f32 * f / n).round() as i32;
            let from = [0, cut(i as f32), w, cut(i as f32 + 1.0)];
            let to = [
                x0.round() as i32,
                a.round() as i32,
                x1.round() as i32,
                b.round() as i32,
            ];
            s.place(from, to, 1.0);
        }
    }
}
