//! Grille de toutes les applications installées, avec recherche.

use crate::draw::{self, Glass, Sizes, Theme};
use core_portable::grid::{Grid as Layout, Step};
use core_portable::paint::{Canvas, Image, Mask, Rect, color};
use core_portable::search::{best, sort_key};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use sys_windows::Result;
use sys_windows::apps::Com;
use sys_windows::popup::{Input, Key, Layer, Popup};
use sys_windows::screen::Screen;
use sys_windows::text;
use sys_windows::window::Surface;

const COLUMNS: usize = 7;
const MAX_RESULTS: usize = 70;
const MAX_QUERY: usize = 60;
/// Au-delà, les icônes hors de vue sont oubliées.
const MAX_ICONS: usize = 140;
/// Temps de lecture d'icônes accordé à chaque image, pour rester fluide.
const LOAD_SECONDS: f32 = 0.006;

pub enum Reply {
    Nothing,
    Close,
    Open(String),
    Menu(String),
}

struct App {
    id: String,
    name: String,
}

pub struct Grid {
    pub popup: Popup,
    surface: Surface,
    /// Fond flouté, à demi-taille.
    back: Image,
    at: (i32, i32),
    apps: Vec<App>,
    /// Applications affichées, dans l'ordre.
    shown: Vec<usize>,
    layout: Layout,
    /// Coin haut gauche de la grille dans la surface.
    start: (f32, f32),
    query: String,
    icons: HashMap<String, Image>,
    names: HashMap<String, Mask>,
    selected: Option<usize>,
    pressed: Option<usize>,
    scroll: f32,
    target: f32,
    fade: f32,
    loading: bool,
    dirty: bool,
}

impl Grid {
    pub fn new<'a>(
        com: &Com,
        screen: &Screen,
        s: &Sizes,
        t: &Theme,
        apps: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self> {
        let work = screen.work;
        let (w, h) = ((work[2] - work[0]) as usize, (work[3] - work[1]) as usize);
        let k = s.k;
        let wide = (w as f32 - 2.0 * (260.0 * k).min(w as f32 * 0.135)).max(COLUMNS as f32);
        let cell = ((wide / COLUMNS as f32).floor(), (158.0 * k).round());
        let top = (150.0 * k).round();
        let bottom = s.margin + s.bar + 24.0 * k;
        let start = ((w as f32 - cell.0 * COLUMNS as f32) / 2.0, top);
        let mut grid = Self {
            popup: Popup::new(Layer::Focus)?,
            surface: Surface::new(w, h)?,
            back: draw::glass(com, screen, (work[0], work[1], w, h), t, Glass::Full),
            at: (work[0], work[1]),
            apps: vec![],
            shown: vec![],
            layout: Layout {
                columns: COLUMNS,
                cell,
                count: 0,
                view: (h as f32 - top - bottom).max(cell.1).round(),
            },
            start: (start.0.floor(), start.1),
            query: String::new(),
            icons: HashMap::new(),
            names: HashMap::new(),
            selected: None,
            pressed: None,
            scroll: 0.0,
            target: 0.0,
            fade: 0.0,
            loading: true,
            dirty: true,
        };
        grid.set_apps(apps);
        Ok(grid)
    }

    /// Remplace la liste, par exemple après une installation.
    pub fn set_apps<'a>(&mut self, apps: impl Iterator<Item = (&'a str, &'a str)>) {
        self.apps = apps
            .map(|(id, name)| App {
                id: id.into(),
                name: name.into(),
            })
            .collect();
        self.apps.sort_by_cached_key(|a| sort_key(&a.name));
        self.names.clear();
        self.search();
    }

    fn search(&mut self) {
        self.shown.clear();
        if self.query.trim().is_empty() {
            self.shown.extend(0..self.apps.len());
            self.selected = None;
        } else {
            let all = self.apps.iter().map(|a| (a.id.as_str(), a.name.as_str()));
            for id in best(&self.query, all, MAX_RESULTS) {
                self.shown.extend(self.apps.iter().position(|a| a.id == id));
            }
            self.selected = (!self.shown.is_empty()).then_some(0);
        }
        self.layout.count = self.shown.len();
        (self.scroll, self.target) = (0.0, 0.0);
        self.pressed = None;
        self.dirty = true;
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let x = (x - self.at.0) as f32 - self.start.0;
        let y = (y - self.at.1) as f32 - self.start.1;
        self.layout.hit(x, y, self.scroll)
    }

    fn id(&self, i: usize) -> String {
        self.apps[self.shown[i]].id.clone()
    }

    pub fn input(&mut self, input: Input) -> Reply {
        let before = self.selected;
        match input {
            Input::Move(x, y) => {
                if let Some(i) = self.hit(x, y) {
                    self.selected = Some(i);
                }
            }
            Input::Press(x, y) => self.pressed = self.hit(x, y),
            Input::Release(x, y) => match (self.pressed.take(), self.hit(x, y)) {
                (Some(a), Some(b)) if a == b => return Reply::Open(self.id(a)),
                (None, None) if (y - self.at.1) as f32 > self.start.1 => return Reply::Close,
                _ => {}
            },
            Input::Menu(x, y) => {
                if let Some(i) = self.hit(x, y) {
                    return Reply::Menu(self.id(i));
                }
            }
            Input::Wheel(delta) => {
                let step = delta as f32 / 120.0 * self.layout.cell.1;
                self.target = (self.target - step).clamp(0.0, self.layout.max_scroll());
            }
            Input::Key(Key::Escape) if self.query.is_empty() => return Reply::Close,
            Input::Key(Key::Escape) => {
                self.query.clear();
                self.search();
            }
            Input::Key(Key::Backspace) => {
                self.query.pop();
                self.search();
            }
            Input::Key(Key::Enter) => {
                if let Some(i) = self.selected {
                    return Reply::Open(self.id(i));
                }
            }
            Input::Key(key) => {
                let step = match key {
                    Key::Left => Step::Left,
                    Key::Right => Step::Right,
                    Key::Up => Step::Up,
                    _ => Step::Down,
                };
                self.selected = self.layout.step(self.selected, step);
                if let Some(i) = self.selected {
                    self.target = self.layout.reveal(i, self.target);
                }
            }
            Input::Char(c) if self.query.chars().count() < MAX_QUERY => {
                self.query.push(c);
                self.search();
            }
            Input::Blur => return Reply::Close,
            _ => {}
        }
        self.dirty |= before != self.selected;
        Reply::Nothing
    }

    pub fn moving(&self) -> bool {
        self.dirty || self.loading || self.fade < 1.0 || self.scroll != self.target
    }

    pub fn frame(&mut self, com: &Com, elapsed: f32, animate: bool, s: &Sizes, t: &Theme) {
        if !self.moving() {
            return;
        }
        self.fade = if animate {
            (self.fade + elapsed * 6.0).min(1.0)
        } else {
            1.0
        };
        let next = self.scroll + (self.target - self.scroll) * (1.0 - (-elapsed * 18.0).exp());
        let arrived = !animate || (next - self.target).abs() < 0.5;
        self.scroll = if arrived { self.target } else { next };
        self.load(com, s);
        self.draw(s, t);
        self.dirty = false;
        self.popup.present(&self.surface, self.at, self.fade);
    }

    /// Lit quelques icônes visibles ; les suivantes viendront aux prochaines images.
    fn load(&mut self, com: &Com, s: &Sizes) {
        let started = Instant::now();
        let visible = self.layout.visible(self.scroll);
        if self.icons.len() > MAX_ICONS {
            let near = visible
                .clone()
                .map(|i| self.apps[self.shown[i]].id.as_str());
            let near: HashSet<&str> = near.collect();
            self.icons.retain(|id, _| near.contains(id.as_str()));
        }
        self.loading = false;
        let side = (84.0 * s.k).round() as usize;
        let room = self.layout.cell.0 as usize - (16.0 * s.k) as usize;
        for i in visible {
            let app = &self.apps[self.shown[i]];
            if !self.names.contains_key(&app.id) {
                let m = text::mask_within(&app.name, (13.0 * s.k).round() as i32, false, room);
                self.names.insert(app.id.clone(), m);
            }
            if !self.icons.contains_key(&app.id) {
                if started.elapsed().as_secs_f32() > LOAD_SECONDS {
                    self.loading = true;
                    break;
                }
                let plain = draw::app_image(com, &app.id, &app.name, side);
                let margin = (side as f32 * 0.1).round() as usize;
                let icon = plain.with_shadow(margin, side / 24, 0.28);
                self.icons.insert(app.id.clone(), icon);
            }
        }
    }

    fn draw(&mut self, s: &Sizes, t: &Theme) {
        let k = s.k;
        let (w, h) = (self.surface.w, self.surface.h);
        let px = self.surface.pixels();
        for (y, line) in px.chunks_exact_mut(w).enumerate() {
            let row = &self.back.px[y / 2 * self.back.w..][..self.back.w];
            for (pair, p) in line.chunks_mut(2).zip(row) {
                pair.fill(*p);
            }
        }

        // Champ de recherche.
        let mut c = Canvas { w, h, px };
        let bw = (380.0 * k).round();
        let field = Rect {
            x: ((w as f32 - bw) / 2.0).round(),
            y: (72.0 * k).round(),
            w: bw,
            h: (44.0 * k).round(),
        };
        c.fill(field, 9.0 * k, |_, _| color(t.text, 0.07));
        c.rim(field, 9.0 * k, k.max(1.0), t.text, |_, _| 0.12);
        let lens = Rect {
            x: field.x + 17.0 * k,
            y: field.y + 14.0 * k,
            w: 13.0 * k,
            h: 13.0 * k,
        };
        c.rim(lens, 6.5 * k, 1.4 * k, t.text, |_, _| 0.7);
        for i in 0..5 {
            let d = (11.5 + i as f32 * 1.1) * k;
            let dot = Rect {
                x: lens.x + d,
                y: lens.y + d,
                w: 1.8 * k,
                h: 1.8 * k,
            };
            c.fill(dot, 0.9 * k, |_, _| color(t.text, 0.75));
        }
        let size = (14.0 * k).round() as i32;
        let room = (bw - 72.0 * k) as usize;
        let empty = self.query.is_empty();
        let hint = if empty {
            "Rechercher une application"
        } else {
            self.query.as_str()
        };
        let line = text::mask_within(hint, size, false, room);
        let x = field.x + 46.0 * k;
        let y = (field.y + (field.h - line.h as f32) / 2.0) as i32;
        c.mask(&line, x as i32, y, t.text, if empty { 0.72 } else { 1.0 });
        let caret = x + if empty {
            -3.0 * k
        } else {
            line.w as f32 + 2.0 * k
        };
        let bar = Rect {
            x: caret.round(),
            y: field.y + 12.0 * k,
            w: (1.5 * k).max(1.0).round(),
            h: 20.0 * k,
        };
        c.fill(bar, 0.0, |_, _| color(t.accent, 1.0));

        if self.shown.is_empty() {
            let m = text::mask(
                "Aucune application trouvée",
                (18.0 * k).round() as i32,
                false,
            );
            c.mask(
                &m,
                (w as i32 - m.w as i32) / 2,
                self.start.1 as i32 + 40,
                t.text,
                0.8,
            );
            return;
        }

        // La grille est dessinée dans sa propre bande : rien ne déborde au défilement.
        let top = self.start.1 as usize;
        let band = self.layout.view as usize;
        let mut c = Canvas {
            w,
            h: band,
            px: &mut px[top * w..(top + band) * w],
        };
        let scroll = self.scroll.round();
        let (cw, ch) = self.layout.cell;
        for i in self.layout.visible(scroll) {
            let app = &self.apps[self.shown[i]];
            let (x, y) = self.layout.place(i, scroll);
            let x = x + self.start.0;
            if self.selected == Some(i) {
                let r = Rect {
                    x: x + 4.0 * k,
                    y: y + 3.0 * k,
                    w: cw - 8.0 * k,
                    h: ch - 14.0 * k,
                };
                c.fill(r, 10.0 * k, |_, _| color(t.text, 0.08));
            }
            if let Some(icon) = self.icons.get(&app.id) {
                let side = icon.w as f32;
                let edge = (side - (84.0 * k).round()) / 2.0;
                let left = (x + (cw - side) / 2.0).round();
                c.image(icon, left, (y + 14.0 * k - edge).round(), side, 255);
            }
            if let Some(m) = self.names.get(&app.id) {
                let left = x + (cw - m.w as f32) / 2.0;
                c.mask(m, left as i32, (y + 108.0 * k) as i32, t.text, 1.0);
            }
        }
        // Barre de défilement discrète.
        let max = self.layout.max_scroll();
        if max > 0.0 {
            let view = self.layout.view;
            let long = (view * view / (view + max)).max(40.0 * k);
            let r = Rect {
                x: self.start.0 + cw * COLUMNS as f32 + 14.0 * k,
                y: (view - long) * self.scroll / max,
                w: 5.0 * k,
                h: long,
            };
            c.fill(r, 2.5 * k, |_, _| color(t.text, 0.3));
        }
    }

    #[cfg(feature = "snapshot")]
    pub fn picture(&mut self) -> (&mut Surface, (i32, i32)) {
        (&mut self.surface, self.at)
    }
}
