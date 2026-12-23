//! Aperçus des fenêtres d'une application, au survol de son icône.

use crate::draw::{self, Glass, Sizes, Theme};
use core_portable::paint::{Canvas, Image, Mask, Rect, color};
use sys_windows::Result;
use sys_windows::apps::Com;
use sys_windows::popup::{Input, Layer, Popup, Thumbnail};
use sys_windows::screen::Screen;
use sys_windows::text;
use sys_windows::window::Surface;
use sys_windows::windows_list::Window;

const MAX_CARDS: usize = 6;

struct Card {
    window: Window,
    area: Rect,
    view: Rect,
    cross: Rect,
    title: Mask,
    /// Absente pour une fenêtre réduite : Windows n'en a plus d'image.
    live: bool,
}

pub enum Reply {
    Nothing,
    Leave,
    Show(Window),
    Close(Window),
}

pub struct Preview {
    pub popup: Popup,
    /// Application montrée.
    pub id: String,
    pub windows: Vec<Window>,
    surface: Surface,
    glass: Image,
    icon: Image,
    cards: Vec<Card>,
    thumbnails: Vec<Thumbnail>,
    at: (i32, i32),
    hover: Option<(usize, bool)>,
    pub inside: bool,
    fade: f32,
    dirty: bool,
}

fn inside(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

pub struct Source<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub windows: &'a [Window],
}

impl Preview {
    /// `(x, bottom)` : point à l'écran au-dessus duquel la bulle se pose, centrée.
    pub fn new(
        com: &Com,
        screen: &Screen,
        s: &Sizes,
        t: &Theme,
        app: &Source,
        (x, bottom): (i32, i32),
    ) -> Result<Self> {
        let k = s.k;
        let px = |v: f32| (v * k).round();
        let (gap, high, head) = (px(8.0), px(128.0), px(32.0));
        let mut left = s.shadow + gap;
        let top = s.shadow + gap;
        let mut cards = Vec::new();
        for w in app.windows.iter().take(MAX_CARDS) {
            let live = !w.minimized();
            let frame = w.frame().filter(|_| live);
            let ratio = frame.map_or(1.5, |f| (f[2] - f[0]) as f32 / (f[3] - f[1]).max(1) as f32);
            // L'image garde ses proportions dans une largeur raisonnable.
            let wide = (high * ratio).clamp(px(150.0), px(230.0)).round();
            let fit = (wide / ratio).min(high);
            let area = Rect {
                x: left,
                y: top,
                w: wide + 2.0 * gap,
                h: head + high + gap,
            };
            let (vw, vh) = ((fit * ratio).round(), fit.round());
            let view = Rect {
                x: (left + gap + (wide - vw) / 2.0).round(),
                y: (top + head + (high - vh) / 2.0).round(),
                w: vw,
                h: vh,
            };
            let side = px(22.0);
            let cross = Rect {
                x: left + area.w - side - px(6.0),
                y: top + px(5.0),
                w: side,
                h: side,
            };
            let room = (area.w - side - px(24.0)) as usize;
            let name = w.title();
            let name = if name.is_empty() { app.name } else { &name };
            let title = text::mask_within(name, px(12.0) as i32, false, room);
            cards.push(Card {
                window: *w,
                area,
                view,
                cross,
                title,
                live,
            });
            left += area.w + px(4.0);
        }
        let w = (left - px(4.0) + gap + s.shadow) as usize;
        let h = (top + head + high + 2.0 * gap + s.shadow) as usize;
        let m = s.shadow as i32;
        let work = screen.work;
        let from = (x - w as i32 / 2).clamp(work[0] - m, (work[2] + m - w as i32).max(work[0] - m));
        let at = (from, bottom + m - h as i32);
        let place = (at.0 + m, at.1 + m, w - 2 * m as usize, h - 2 * m as usize);
        Ok(Self {
            popup: Popup::new(Layer::Top)?,
            id: app.id.into(),
            windows: app.windows.to_vec(),
            surface: Surface::new(w, h)?,
            glass: draw::glass(com, screen, place, t, Glass::Panel),
            icon: draw::app_image(com, app.id, app.name, px(56.0) as usize),
            cards,
            thumbnails: vec![],
            at,
            hover: None,
            inside: false,
            fade: 0.0,
            dirty: true,
        })
    }

    fn hit(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        let (x, y) = ((x - self.at.0) as f32, (y - self.at.1) as f32);
        let i = self.cards.iter().position(|c| inside(&c.area, x, y))?;
        Some((i, inside(&self.cards[i].cross, x, y)))
    }

    pub fn input(&mut self, input: Input) -> Reply {
        let before = self.hover;
        match input {
            Input::Move(x, y) => {
                self.inside = true;
                self.hover = self.hit(x, y);
            }
            Input::Leave => {
                self.inside = false;
                self.hover = None;
                self.dirty |= before.is_some();
                return Reply::Leave;
            }
            Input::Release(x, y) => match self.hit(x, y) {
                Some((i, true)) => return Reply::Close(self.cards[i].window),
                Some((i, false)) => return Reply::Show(self.cards[i].window),
                None => {}
            },
            _ => {}
        }
        self.dirty |= before != self.hover;
        Reply::Nothing
    }

    pub fn moving(&self) -> bool {
        self.dirty || self.fade < 1.0
    }

    pub fn frame(&mut self, elapsed: f32, animate: bool, s: &Sizes, t: &Theme) {
        if !self.moving() {
            return;
        }
        self.fade = if animate {
            (self.fade + elapsed * 8.0).min(1.0)
        } else {
            1.0
        };
        if self.dirty {
            self.draw(s, t);
            self.dirty = false;
        }
        self.popup.present(&self.surface, self.at, self.fade);
        if self.thumbnails.is_empty() && self.fade >= 1.0 {
            for c in self.cards.iter().filter(|c| c.live) {
                let v = &c.view;
                let area = [v.x, v.y, v.x + v.w, v.y + v.h].map(|n| n as i32);
                self.thumbnails
                    .extend(Thumbnail::new(&self.popup, c.window, area));
            }
        }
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
            12.0 * k,
            s,
            &self.glass,
            (m as usize, m as usize),
            t,
        );
        for (i, card) in self.cards.iter().enumerate() {
            let hover = self.hover.filter(|(n, _)| *n == i);
            if hover.is_some() {
                c.fill(card.area, 7.0 * k, |_, _| color(t.text, 0.08));
            }
            let y = card.area.y + (32.0 * k - card.title.h as f32) / 2.0;
            c.mask(
                &card.title,
                (card.area.x + 10.0 * k) as i32,
                y as i32,
                t.text,
                1.0,
            );
            if let Some((_, on_cross)) = hover {
                let r = card.cross;
                if on_cross {
                    c.fill(r, r.w / 2.0, |_, _| color([200, 50, 45], 1.0));
                }
                let ink = if on_cross { [255; 3] } else { t.text };
                for n in 0..15 {
                    let d = (7.0 + n as f32 * 0.5) * k;
                    for x in [d, r.w - d - 1.5 * k] {
                        let dot = Rect {
                            x: r.x + x,
                            y: r.y + d,
                            w: 1.5 * k,
                            h: 1.5 * k,
                        };
                        c.fill(dot, 0.75 * k, |_, _| color(ink, 0.55));
                    }
                }
            }
            if !card.live {
                c.fill(card.view, 5.0 * k, |_, _| color(t.text, 0.07));
                let side = self.icon.w as f32;
                let x = card.view.x + (card.view.w - side) / 2.0;
                let y = card.view.y + (card.view.h - side) / 2.0;
                c.image(&self.icon, x.round(), y.round(), side, 210);
            }
        }
    }
}
