//! Boîte à outils commune : panneaux, texte, boutons, curseurs.
//!
//! Les mesures données aux fonctions de `Ui` sont en pixels à 100 % ; l'échelle est appliquée ici.

use crate::draw::{self, Glass, Sizes, Theme};
use crate::google::Ask;
use crate::world::World;
use core_portable::art::Art;
use core_portable::bridge::Target;
use core_portable::command::Command;
use core_portable::footage;
use core_portable::glyphs::Glyph;
use core_portable::paint::{Canvas, Image, Mask, Rect, color};
use core_portable::settings::Settings;
use core_portable::theme::Rgb;
use core_portable::weather::{City, Sky};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use sys_windows::Result;
use sys_windows::apps::Com;
use sys_windows::media::Order;
use sys_windows::popup::{Input, Layer, Popup};
use sys_windows::screen::Screen;
use sys_windows::text;
use sys_windows::window::Surface;

/// Tout ce qu'un module lit pour se dessiner.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub com: &'a Com,
    pub screen: &'a Screen,
    pub sizes: &'a Sizes,
    pub theme: &'a Theme,
    pub settings: &'a Settings,
    pub world: &'a World,
    pub animate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Grid,
    Finder,
    /// Recherche limitée aux villes, pour la météo.
    City,
    Control,
    Options,
}

#[derive(Clone)]
pub enum Act {
    Media(Order),
    Volume(f32),
    /// Son de l'application qui joue.
    AppVolume(f32),
    AppMute,
    Mute,
    Brightness(f32),
    Open(String),
    Link(&'static str),
    File(PathBuf),
    /// Modifie les réglages ; tout s'adapte et s'enregistre ensuite.
    Edit(Rc<dyn Fn(&mut Settings)>),
    Show(View),
    Command(Command),
    /// Lance, met en pause ou reprend le minuteur.
    Focus,
    FocusReset,
    /// Ajoute ou retire des minutes.
    FocusAdd(i32),
    /// Visualiseur en plein écran.
    Stage,
    Wallpaper(Option<Art>),
    PickPhotos,
    PickCalendar,
    Startup(bool),
    Pin(String),
    Section(usize),
    Shake,
    IslandOpen(bool),
    City(City),
    Clean(Clean),
    Google(Ask),
    /// Grande fenêtre Mails, ou Drive (`true`).
    Page(bool, Target),
    /// Page « Comptes » des réglages.
    Accounts,
    /// Page web.
    Browse(String),
    Quit,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clean {
    Measure,
    Ask,
    Cancel,
    Go,
}

pub fn edit(f: impl Fn(&mut Settings) + 'static) -> Act {
    Act::Edit(Rc::new(f))
}

#[derive(Clone)]
enum Hit {
    Click(Act),
    Slide(Rc<dyn Fn(f32) -> Act>),
    Seek(Rc<dyn Fn(f32) -> Act>),
}

struct Zone {
    r: Rect,
    hit: Hit,
}

fn inside(r: &Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Texte, taille, gras et largeur maximale.
type Written = HashMap<(String, i32, bool, usize), Rc<Mask>>;

thread_local! {
    static TEXTS: RefCell<Written> = RefCell::new(HashMap::new());
}

/// Texte déjà dessiné, gardé pour les images suivantes.
fn written(t: &str, px: i32, bold: bool, max: usize) -> Rc<Mask> {
    TEXTS.with_borrow_mut(|all| {
        if all.len() > 260 {
            all.clear();
        }
        all.entry((t.to_owned(), px, bold, max))
            .or_insert_with(|| Rc::new(text::mask_within(t, px, bold, max)))
            .clone()
    })
}

#[derive(Clone, Copy)]
pub struct Font {
    px: f32,
    bold: bool,
    alpha: f32,
    /// 0 à gauche, 0,5 au centre, 1 à droite.
    align: f32,
    max: f32,
    ink: Option<Rgb>,
}

pub const fn font(px: f32) -> Font {
    Font {
        px,
        bold: false,
        alpha: 1.0,
        align: 0.0,
        max: 900.0,
        ink: None,
    }
}

impl Font {
    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub const fn dim(mut self) -> Self {
        self.alpha = 0.6;
        self
    }
    pub const fn alpha(mut self, a: f32) -> Self {
        self.alpha = a;
        self
    }
    pub const fn center(mut self) -> Self {
        self.align = 0.5;
        self
    }
    pub const fn right(mut self) -> Self {
        self.align = 1.0;
        self
    }
    pub const fn max(mut self, w: f32) -> Self {
        self.max = w;
        self
    }
    pub const fn ink(mut self, c: Rgb) -> Self {
        self.ink = Some(c);
        self
    }
}

pub struct Ui<'a> {
    pub c: Canvas<'a>,
    pub x: Ctx<'a>,
    /// Coin du contenu, en pixels réels.
    pub origin: (f32, f32),
    pub k: f32,
    /// Couleur du texte et des traits.
    pub ink: Rgb,
    pointer: Option<(f32, f32)>,
    zones: &'a mut Vec<Zone>,
}

impl Ui<'_> {
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let k = self.k;
        Rect {
            x: self.origin.0 + x * k,
            y: self.origin.1 + y * k,
            w: w * k,
            h: h * k,
        }
    }

    pub fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.origin.0 + x * self.k, self.origin.1 + y * self.k)
    }

    /// `y` : milieu de la ligne. Rend la largeur écrite.
    pub fn text(&mut self, t: &str, x: f32, y: f32, f: Font) -> f32 {
        let k = self.k;
        let m = written(t, (f.px * k).round() as i32, f.bold, (f.max * k) as usize);
        let (px, py) = self.point(x, y);
        let left = (px - m.w as f32 * f.align).round() as i32;
        let top = (py - m.h as f32 / 2.0).round() as i32;
        self.c
            .mask(&m, left, top, f.ink.unwrap_or(self.ink), f.alpha);
        m.w as f32 / k
    }

    #[allow(clippy::too_many_arguments)] // rectangle, rayon, couleur : l'ordre est toujours le même
    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, ink: Rgb, alpha: f32) {
        let (r, ink) = (self.rect(x, y, w, h), color(ink, alpha));
        self.c.fill(r, radius * self.k, |_, _| ink);
    }

    pub fn glyph(&mut self, g: Glyph, x: f32, y: f32, size: f32, alpha: f32) {
        let ink = color(self.ink, alpha);
        self.glyph_in(g, x, y, size, ink);
    }

    /// `(x, y)` : centre du pictogramme.
    pub fn glyph_in(&mut self, g: Glyph, x: f32, y: f32, size: f32, ink: u32) {
        let (px, py) = self.point(x - size / 2.0, y - size / 2.0);
        g.draw(&mut self.c, px, py, size * self.k, ink);
    }

    /// Zone cliquable. Rend `true` si le curseur est dessus.
    pub fn zone(&mut self, x: f32, y: f32, w: f32, h: f32, act: Act) -> bool {
        let r = self.rect(x, y, w, h);
        self.zones.push(Zone {
            r,
            hit: Hit::Click(act),
        });
        self.pointer.is_some_and(|p| inside(&r, p))
    }

    /// Bouton rond avec pictogramme, centré en `(x, y)`.
    pub fn round(&mut self, g: Glyph, x: f32, y: f32, d: f32, act: Act) {
        let hot = self.zone(x - d / 2.0, y - d / 2.0, d, d, act);
        if hot {
            let ink = self.ink;
            self.fill(x - d / 2.0, y - d / 2.0, d, d, 7.0, ink, 0.1);
        }
        self.glyph(g, x, y, d * 0.5, 0.92);
    }

    /// Précédent, lecture ou pause, suivant ; `x` au centre.
    pub fn transport(&mut self, x: f32, y: f32, playing: bool) {
        let middle = if playing { Glyph::Pause } else { Glyph::Play };
        self.round(
            Glyph::Previous,
            x - 40.0,
            y,
            34.0,
            Act::Media(Order::Previous),
        );
        self.round(middle, x, y, 38.0, Act::Media(Order::Toggle));
        self.round(Glyph::Next, x + 40.0, y, 34.0, Act::Media(Order::Next));
    }

    /// Bouton plein avec texte.
    pub fn button(&mut self, t: &str, x: f32, y: f32, w: f32, on: bool, act: Act) {
        let hot = self.zone(x, y, w, 34.0, act);
        let th = self.x.theme;
        if on {
            self.fill(x, y, w, 34.0, 7.0, self.ink, if hot { 1.0 } else { 0.92 });
        } else {
            self.fill(x, y, w, 34.0, 7.0, self.ink, if hot { 0.13 } else { 0.07 });
        }
        let ink = if on { th.reverse() } else { self.ink };
        let f = font(13.0).center().bold().ink(ink).max(w - 12.0);
        self.text(t, x + w / 2.0, y + 16.5, f);
    }

    pub fn switch(&mut self, x: f32, y: f32, on: bool, act: Act) {
        self.zone(x - 4.0, y - 6.0, 48.0, 34.0, act);
        let (ink, back) = (self.ink, self.x.theme.reverse());
        let (x, y) = (x + 6.0, y + 2.0);
        self.fill(x, y, 34.0, 18.0, 9.0, ink, if on { 0.92 } else { 0.16 });
        let dx = if on { 19.0 } else { 3.0 };
        let (knob, alpha) = if on { (back, 1.0) } else { (ink, 0.7) };
        self.fill(x + dx, y + 3.0, 12.0, 12.0, 6.0, knob, alpha);
    }

    /// Curseur horizontal ; `make` reçoit une valeur de 0 à 1.
    pub fn slider(
        &mut self,
        (x, y, w): (f32, f32, f32),
        value: f32,
        thick: f32,
        make: impl Fn(f32) -> Act + 'static,
    ) {
        let (ink, half) = (self.ink, thick / 2.0);
        let at = (w - thick) * value.clamp(0.0, 1.0);
        self.fill(x, y - 1.5, w, 3.0, 1.5, ink, 0.16);
        self.fill(x, y - 1.5, at + half, 3.0, 1.5, ink, 0.9);
        self.fill(x + at, y - half, thick, thick, half, ink, 1.0);
        // Le centre du bouton suit exactement le curseur.
        let r = self.rect(x + half, y - half - 6.0, w - thick, thick + 12.0);
        self.zones.push(Zone {
            r,
            hit: Hit::Slide(Rc::new(make)),
        });
    }

    /// Zone invisible qui rend une valeur de 0 à 1 au clic, sans suivre le glissement.
    pub fn seek(
        &mut self,
        (x, y, w, h): (f32, f32, f32, f32),
        make: impl Fn(f32) -> Act + 'static,
    ) {
        let r = self.rect(x, y, w, h);
        self.zones.push(Zone {
            r,
            hit: Hit::Seek(Rc::new(make)),
        });
    }

    /// Choix parmi plusieurs, côte à côte.
    pub fn choices(&mut self, x: f32, y: f32, w: f32, all: Vec<(&str, bool, Act)>) {
        let n = all.len().max(1) as f32;
        let ink = self.ink;
        self.fill(x, y, w, 34.0, 8.0, ink, 0.06);
        let each = (w - 6.0) / n;
        for (i, (name, on, act)) in all.into_iter().enumerate() {
            let left = x + 3.0 + i as f32 * each;
            let hot = self.zone(left, y, each, 34.0, act);
            if on {
                self.fill(left, y + 3.0, each, 28.0, 6.0, ink, 0.15);
            } else if hot {
                self.fill(left, y + 3.0, each, 28.0, 6.0, ink, 0.06);
            }
            let f = font(13.0).center().max(each - 6.0);
            let f = if on { f.bold() } else { f.alpha(0.7) };
            self.text(name, left + each / 2.0, y + 16.5, f);
        }
    }

    /// Image carrée ou non, découpée en coins ronds.
    pub fn picture(&mut self, m: &Image, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        let r = self.rect(x, y, w, h);
        let (sx, sy) = (m.w as f32 / r.w, m.h as f32 / r.h);
        let (right, low) = (m.w as f32 - 1.01, m.h as f32 - 1.01);
        self.c.fill(r, radius * self.k, |px, py| {
            let (u, v) = (
                (px as f32 + 0.5 - r.x) * sx - 0.5,
                (py as f32 + 0.5 - r.y) * sy - 0.5,
            );
            // Un demi-pas de retrait : la moyenne ne déborde pas de l'image.
            let edge = (sx.max(sy) / 2.0 - 0.5).max(0.0);
            m.soft(
                u.clamp(edge, (right - edge).max(edge)),
                v.clamp(edge, (low - edge).max(edge)),
                sx.max(sy),
            )
        });
    }

    /// Pochette carrée, ou disque sobre quand l'application n'en fournit pas.
    pub fn cover(&mut self, x: f32, y: f32, side: f32) {
        self.cover_in(x, y, side, side);
    }

    /// Largeur qui montre la pochette entière à cette hauteur, au plus `most`.
    pub fn cover_width(&self, tall: f32, most: f32) -> f32 {
        let track = self.x.world.track.as_ref();
        let shape = track
            .and_then(|t| t.cover.as_ref())
            .map_or(1.0, |m| m.w as f32 / m.h.max(1) as f32);
        // Presque carrée : gardée carrée.
        if shape < 1.15 {
            tall
        } else {
            (tall * shape).min(most)
        }
    }

    /// Pochette centrée dans ce cadre, rognée sans être déformée.
    pub fn cover_in(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let track = self.x.world.track.clone();
        match track.as_ref().and_then(|t| t.cover.as_ref()) {
            Some(m) => {
                let (mw, mh) = (m.w as f32, m.h as f32);
                let s = (mw / w).min(mh / h);
                let (cw, ch) = ((w * s) as usize, (h * s) as usize);
                let (cx, cy) = ((m.w - cw.min(m.w)) / 2, (m.h - ch.min(m.h)) / 2);
                if cx == 0 && cy == 0 {
                    self.picture(m, x, y, w, h, h * 0.07);
                } else {
                    let part = footage::cut(m, [cx, cy, cx + cw, cy + ch]);
                    self.picture(&part, x, y, w, h, h * 0.07);
                }
            }
            None => {
                let ink = self.ink;
                self.fill(x, y, w, h, h * 0.07, ink, 0.08);
                let ink = color(ink, 0.55);
                self.glyph_in(Glyph::Music, x + w / 2.0, y + h / 2.0, h * 0.42, ink);
            }
        }
    }
    pub fn progress(&mut self, x: f32, y: f32, w: f32, value: f32, ink: Rgb) {
        let base = self.ink;
        self.fill(x, y, w, 2.0, 1.0, base, 0.16);
        let w = (w * value.clamp(0.0, 1.0)).max(2.0);
        self.fill(x, y, w, 2.0, 1.0, ink, 0.95);
    }

    /// Temps qu'il fait, au trait, dans la couleur du texte.
    pub fn weather(&mut self, sky: Sky, night: bool, x: f32, y: f32, size: f32) {
        let g = match sky {
            Sky::Clear if night => Glyph::Moon,
            Sky::Clear => Glyph::Sun,
            Sky::Partly if night => Glyph::Cloud,
            Sky::Partly => Glyph::CloudSun,
            Sky::Fog => Glyph::Fog,
            Sky::Rain => Glyph::Rain,
            Sky::Snow => Glyph::Snow,
            Sky::Storm => Glyph::Storm,
            Sky::Cloudy => Glyph::Cloud,
        };
        self.glyph(g, x + size / 2.0, y + size / 2.0, size, 0.9);
    }
}

/// Dessine dans une image simple, sans zone cliquable.
pub fn sketch(x: Ctx, w: f32, h: f32, body: impl FnOnce(&mut Ui)) -> Image {
    let k = x.sizes.k;
    let mut out = Image::new((w * k).round() as usize, (h * k).round() as usize);
    let mut ui = Ui {
        c: out.canvas(),
        x,
        origin: (0.0, 0.0),
        k,
        ink: x.theme.text,
        pointer: None,
        zones: &mut vec![],
    };
    body(&mut ui);
    out
}

/// Fenêtre dessinée par nous, avec ses zones cliquables.
pub struct Panel {
    pub popup: Popup,
    surface: Surface,
    /// Coin de la surface à l'écran.
    pub at: (i32, i32),
    /// Marge transparente autour du contenu, pour l'ombre, en pixels réels.
    pub edge: i32,
    glass: Option<Image>,
    zones: Vec<Zone>,
    pointer: Option<(f32, f32)>,
    pressed: Option<usize>,
    pub dirty: bool,
    pub fade: f32,
    pub k: f32,
}

impl Panel {
    /// Taille du contenu en pixels à 100 %.
    pub fn new(layer: Layer, (w, h): (f32, f32), k: f32, edge: f32) -> Result<Self> {
        let e = (edge * k).round() as i32;
        let side = |v: f32| (v * k).round() as usize + 2 * e as usize;
        Ok(Self {
            popup: Popup::new(layer)?,
            surface: Surface::new(side(w), side(h))?,
            at: (0, 0),
            edge: e,
            glass: None,
            zones: vec![],
            // Image de contrôle : souris posée au même endroit de chaque panneau.
            #[cfg(feature = "snapshot")]
            pointer: std::env::var_os("LUCARNE_SURVOL").map(|_| (250.0, 98.0)),
            #[cfg(not(feature = "snapshot"))]
            pointer: None,
            pressed: None,
            dirty: true,
            fade: 0.0,
            k,
        })
    }

    /// Place le coin du contenu à l'écran.
    pub fn place(&mut self, x: i32, y: i32) {
        self.at = (x - self.edge, y - self.edge);
    }

    /// Calcule le verre pour l'emplacement en cours.
    pub fn frost(&mut self, x: Ctx, kind: Glass) {
        let e = self.edge;
        let (w, h) = (
            self.surface.w - 2 * e as usize,
            self.surface.h - 2 * e as usize,
        );
        let place = (self.at.0 + e, self.at.1 + e, w, h);
        self.glass = Some(draw::glass(x.com, x.screen, place, x.theme, kind));
        self.dirty = true;
    }

    fn local(&self, x: i32, y: i32) -> (f32, f32) {
        ((x - self.at.0) as f32, (y - self.at.1) as f32)
    }

    fn zone_at(&self, p: (f32, f32)) -> Option<usize> {
        // La dernière zone dessinée est devant.
        self.zones.iter().rposition(|z| inside(&z.r, p))
    }

    pub fn over_zone(&self, x: i32, y: i32) -> bool {
        self.zone_at(self.local(x, y)).is_some()
    }

    /// Ce que ferait un clic à cet endroit.
    pub fn act_at(&self, x: i32, y: i32) -> Option<Act> {
        match &self.zones[self.zone_at(self.local(x, y))?].hit {
            Hit::Click(a) => Some(a.clone()),
            _ => None,
        }
    }

    fn slide(&self) -> Option<Act> {
        let z = self.zones.get(self.pressed?)?;
        let Hit::Slide(make) = &z.hit else {
            return None;
        };
        let v = (self.pointer?.0 - z.r.x) / z.r.w;
        Some(make(v.clamp(0.0, 1.0)))
    }

    pub fn input(&mut self, input: Input) -> Option<Act> {
        match input {
            Input::Move(x, y) => {
                let p = self.local(x, y);
                let before = self.pointer.and_then(|q| self.zone_at(q));
                self.pointer = Some(p);
                self.dirty |= before != self.zone_at(p);
                self.slide()
            }
            Input::Leave => {
                self.dirty |= self.pointer.take().is_some();
                None
            }
            Input::Press(x, y) => {
                self.pointer = Some(self.local(x, y));
                self.pressed = self.zone_at(self.local(x, y));
                self.slide()
            }
            Input::Release(x, y) => {
                let p = self.local(x, y);
                self.pointer = Some(p);
                let i = self.pressed.take()?;
                match &self.zones.get(i)?.hit {
                    Hit::Click(a) if self.zone_at(p) == Some(i) => Some(a.clone()),
                    Hit::Seek(make) => {
                        let r = &self.zones[i].r;
                        Some(make(((p.0 - r.x) / r.w).clamp(0.0, 1.0)))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn paint(&mut self, x: Ctx, body: impl FnOnce(&mut Ui)) {
        let (w, h) = (self.surface.w, self.surface.h);
        let px = self.surface.pixels();
        px.fill(0);
        self.zones.clear();
        let e = self.edge as f32;
        let mut ui = Ui {
            c: Canvas { w, h, px },
            x,
            origin: (e, e),
            k: self.k,
            ink: x.theme.text,
            pointer: self.pointer,
            zones: &mut self.zones,
        };
        body(&mut ui);
        self.dirty = false;
    }

    /// Plaque de verre sur `height` pixels à 100 %, ou toute la hauteur.
    pub fn paint_glass(
        &mut self,
        x: Ctx,
        radius: f32,
        height: Option<f32>,
        body: impl FnOnce(&mut Ui),
    ) {
        let glass = self.glass.take();
        let (e, w, h) = (self.edge, self.surface.w, self.surface.h);
        self.paint(x, |ui| {
            let e = e as f32;
            let r = Rect {
                x: e,
                y: e,
                w: w as f32 - 2.0 * e,
                h: height.map_or(h as f32 - 2.0 * e, |v| (v * ui.k).round()),
            };
            if let Some(g) = &glass {
                draw::pane(
                    &mut ui.c,
                    r,
                    radius * ui.k,
                    x.sizes,
                    g,
                    (e as usize, e as usize),
                    x.theme,
                );
            }
            body(ui);
        });
        self.glass = glass;
    }

    /// Verre sans coins ni bord, sur toute la surface.
    pub fn paint_flat(&mut self, x: Ctx, body: impl FnOnce(&mut Ui)) {
        let glass = self.glass.take();
        self.paint(x, |ui| {
            if let Some(g) = &glass {
                ui.c.px.copy_from_slice(&g.px);
            }
            body(ui);
        });
        self.glass = glass;
    }

    /// Montre l'image. Rend `true` tant que l'apparition n'est pas finie.
    pub fn show(&mut self, elapsed: f32, animate: bool, rise: f32) {
        self.fade = if animate {
            (self.fade + elapsed * 8.0).min(1.0)
        } else {
            1.0
        };
        if cfg!(feature = "snapshot") && std::env::var_os("LUCARNE_VIVANT").is_none() {
            // Les images de contrôle ne doivent rien montrer à l'écran.
            return;
        }
        let drop = ((1.0 - self.fade) * rise * self.k) as i32;
        self.popup
            .present(&self.surface, (self.at.0, self.at.1 + drop), self.fade);
    }

    pub fn moving(&self) -> bool {
        self.dirty || self.fade < 1.0
    }

    #[cfg(feature = "snapshot")]
    pub fn picture(&mut self) -> (&mut Surface, (i32, i32)) {
        (&mut self.surface, self.at)
    }
}
