//! Menu contextuel, dans le style du dock. Le dock continue de vivre pendant qu'il est ouvert.

use crate::draw::{self, Glass, Sizes, Theme};
use core_portable::paint::{Canvas, Image, Mask, Rect, color};
use core_portable::vector::Shape;
use sys_windows::Result;
use sys_windows::apps::Com;
use sys_windows::popup::{Input, Key, Layer, Popup};
use sys_windows::screen::Screen;
use sys_windows::text;
use sys_windows::window::Surface;

pub enum Entry<T> {
    Title(String),
    Action(String, T),
    Switch(String, bool, T),
    /// Icône, nom, précision à droite, puis une croix avec sa propre action.
    App(Image, String, String, T, T),
    Separator,
}

struct Row<T> {
    top: f32,
    height: f32,
    text: Option<Mask>,
    /// Interrupteur affiché à droite.
    switch: Option<bool>,
    choice: Option<T>,
    icon: Option<Image>,
    note: Option<Mask>,
    /// Action de la croix, à droite.
    cross: Option<T>,
}

pub enum Reply<T> {
    Nothing,
    Close,
    Choose(T),
}

pub struct Menu<T> {
    pub popup: Popup,
    surface: Surface,
    glass: Image,
    rows: Vec<Row<T>>,
    at: (i32, i32),
    hover: Option<usize>,
    fade: f32,
    dirty: bool,
    k: f32,
    /// Bord vide autour des lignes, ombre comprise.
    edge: f32,
    /// La souris est du côté des croix.
    crossed: bool,
}

const TEXT_MAX: f32 = 300.0;

impl<T: Clone> Menu<T> {
    /// `(x, bottom)` : point à l'écran au-dessus duquel le menu se pose, centré.
    pub fn new(
        com: &Com,
        screen: &Screen,
        s: &Sizes,
        t: &Theme,
        entries: Vec<Entry<T>>,
        (x, bottom): (i32, i32),
    ) -> Result<Self> {
        let k = s.k;
        let edge = s.shadow + 6.0 * k;
        let mut top = s.shadow + 7.0 * k;
        let label = |t: &str, px: f32, bold| {
            text::mask_within(t, (px * k).round() as i32, bold, (TEXT_MAX * k) as usize)
        };
        let mut rows = Vec::new();
        for e in entries {
            let (mut icon, mut note, mut cross) = (None, None, None);
            let (height, text, switch, choice) = match e {
                Entry::App(m, n, more, c, x) => {
                    let side = (20.0 * k).round() as usize;
                    icon = Some(m.shrink(side, side));
                    note = Some(label(&more, 12.0, false));
                    cross = Some(x);
                    (34.0, Some(label(&n, 13.0, false)), None, Some(c))
                }
                Entry::Title(n) => (28.0, Some(label(&n, 12.0, true)), None, None),
                Entry::Action(n, c) => (30.0, Some(label(&n, 13.0, false)), None, Some(c)),
                Entry::Switch(n, on, c) => (30.0, Some(label(&n, 13.0, false)), Some(on), Some(c)),
                Entry::Separator => (11.0, None, None, None),
            };
            let height = (height * k).round();
            rows.push(Row {
                top,
                height,
                text,
                switch,
                choice,
                icon,
                note,
                cross,
            });
            top += height;
        }
        let widest = rows.iter().map(|r| {
            let switch = if r.switch.is_some() { 54.0 * k } else { 0.0 };
            let note = r.note.as_ref().map_or(0.0, |m| m.w as f32 + 92.0 * k);
            r.text.as_ref().map_or(0.0, |m| m.w as f32) + switch + note
        });
        let inner = widest.fold(170.0 * k, f32::max) + 24.0 * k;
        let w = (inner + 2.0 * edge).ceil() as usize;
        let h = (top + 7.0 * k + s.shadow).ceil() as usize;
        let work = screen.work;
        let m = s.shadow as i32;
        let left = (x - w as i32 / 2).clamp(work[0] - m, (work[2] + m - w as i32).max(work[0] - m));
        let at = (left, (bottom + m - h as i32).max(work[1] - m));
        let inside = (at.0 + m, at.1 + m, w - 2 * m as usize, h - 2 * m as usize);
        Ok(Self {
            popup: Popup::new(Layer::Focus)?,
            surface: Surface::new(w, h)?,
            glass: draw::glass(com, screen, inside, t, Glass::Panel),
            rows,
            at,
            hover: None,
            fade: 0.0,
            dirty: true,
            k,
            edge,
            crossed: false,
        })
    }

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x - self.at.0, (y - self.at.1) as f32);
        if x < 0 || x >= self.surface.w as i32 {
            return None;
        }
        let inside = |r: &Row<T>| r.choice.is_some() && y >= r.top && y < r.top + r.height;
        self.rows.iter().position(inside)
    }

    /// La souris est sur la croix, au bout de la ligne.
    fn on_cross(&self, x: i32) -> bool {
        let end = self.at.0 + self.surface.w as i32 - self.edge as i32;
        x >= end - (32.0 * self.k) as i32
    }

    pub fn input(&mut self, input: Input) -> Reply<T> {
        let before = self.hover;
        match input {
            Input::Move(x, y) => {
                self.hover = self.row_at(x, y);
                let on = self.on_cross(x);
                self.dirty |= on != self.crossed;
                self.crossed = on;
            }
            Input::Leave => self.hover = None,
            Input::Release(x, y) => {
                if let Some(r) = self.row_at(x, y).map(|i| &self.rows[i]) {
                    let cross = r.cross.clone().filter(|_| self.on_cross(x));
                    if let Some(c) = cross.or_else(|| r.choice.clone()) {
                        return Reply::Choose(c);
                    }
                }
            }
            Input::Key(Key::Enter) => {
                if let Some(c) = self.hover.and_then(|i| self.rows[i].choice.clone()) {
                    return Reply::Choose(c);
                }
            }
            Input::Key(Key::Down) => self.hover = self.next(1),
            Input::Key(Key::Up) => self.hover = self.next(self.rows.len().saturating_sub(1)),
            Input::Key(Key::Escape) | Input::Blur => return Reply::Close,
            _ => {}
        }
        self.dirty |= before != self.hover;
        Reply::Nothing
    }

    /// Ligne suivante qu'on peut choisir, en tournant par pas de `step`.
    fn next(&self, step: usize) -> Option<usize> {
        let n = self.rows.len();
        let start = self.hover.unwrap_or(if step == 1 { n - 1 } else { 0 });
        (1..=n)
            .map(|i| (start + i * step) % n)
            .find(|i| self.rows[*i].choice.is_some())
    }

    pub fn moving(&self) -> bool {
        self.dirty || self.fade < 1.0
    }

    pub fn frame(&mut self, elapsed: f32, animate: bool, s: &Sizes, t: &Theme) {
        if !self.moving() {
            return;
        }
        self.fade = if animate {
            (self.fade + elapsed * 9.0).min(1.0)
        } else {
            1.0
        };
        if self.dirty {
            self.draw(s, t);
            self.dirty = false;
        }
        let drop = ((1.0 - self.fade) * 8.0 * s.k) as i32;
        self.popup
            .present(&self.surface, (self.at.0, self.at.1 + drop), self.fade);
    }

    fn draw(&mut self, s: &Sizes, t: &Theme) {
        let k = s.k;
        let (w, h) = (self.surface.w, self.surface.h);
        let px = self.surface.pixels();
        px.fill(0);
        let mut c = Canvas { w, h, px };
        let m = s.shadow;
        let body = Rect {
            x: m,
            y: m,
            w: w as f32 - 2.0 * m,
            h: h as f32 - 2.0 * m,
        };
        draw::pane(
            &mut c,
            body,
            10.0 * k,
            s,
            &self.glass,
            (m as usize, m as usize),
            t,
        );
        let left = m + 6.0 * k;
        let width = body.w - 12.0 * k;
        for (i, r) in self.rows.iter().enumerate() {
            let area = Rect {
                x: left,
                y: r.top,
                w: width,
                h: r.height,
            };
            let Some(text) = &r.text else {
                let line = Rect {
                    y: (r.top + r.height / 2.0).round(),
                    h: k.max(1.0).round(),
                    ..area
                };
                c.fill(line, 0.0, |_, _| color(t.text, 0.1));
                continue;
            };
            if self.hover == Some(i) {
                c.fill(area, 6.0 * k, |_, _| color(t.text, 0.1));
            }
            let y = r.top + (r.height - text.h as f32) / 2.0;
            let alpha = if r.choice.is_some() { 1.0 } else { 0.6 };
            let mut at = left + 10.0 * k;
            if let Some(m) = &r.icon {
                let top = r.top + (r.height - m.h as f32) / 2.0;
                c.image(m, at.round(), top.round(), m.w as f32, 255);
                at += m.w as f32 + 10.0 * k;
            }
            c.mask(text, at as i32, y as i32, t.text, alpha);
            if let Some(note) = &r.note {
                let x = left + width - 38.0 * k - note.w as f32;
                let y = r.top + (r.height - note.h as f32) / 2.0;
                c.mask(note, x as i32, y as i32, t.text, 0.6);
                let on = self.hover == Some(i) && self.crossed;
                let (cx, cy, d) = (left + width - 17.0 * k, r.top + r.height / 2.0, 4.0 * k);
                let cross = Shape::new()
                    .stroke(&[(cx - d, cy - d), (cx + d, cy + d)], 1.4 * k)
                    .stroke(&[(cx + d, cy - d), (cx - d, cy + d)], 1.4 * k);
                c.ink(&cross, color(t.text, if on { 1.0 } else { 0.45 }));
            }
            if let Some(on) = r.switch {
                let (sw, sh) = (30.0 * k, 16.0 * k);
                let track = Rect {
                    x: left + width - sw - 10.0 * k,
                    y: r.top + (r.height - sh) / 2.0,
                    w: sw,
                    h: sh,
                };
                let ink = if on {
                    color(t.text, 0.92)
                } else {
                    color(t.text, 0.18)
                };
                c.fill(track, sh / 2.0, |_, _| ink);
                let knob = sh - 6.0 * k;
                let x = track.x + 3.0 * k + if on { sw - sh } else { 0.0 };
                let dot = Rect {
                    x,
                    y: track.y + 3.0 * k,
                    w: knob,
                    h: knob,
                };
                c.fill(dot, knob / 2.0, |_, _| {
                    if on {
                        color(t.reverse(), 1.0)
                    } else {
                        color(t.text, 0.7)
                    }
                });
            }
        }
    }

    #[cfg(feature = "snapshot")]
    pub fn picture(&mut self) -> (&mut Surface, (i32, i32)) {
        (&mut self.surface, self.at)
    }
}
