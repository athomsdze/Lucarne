//! Île musicale : noire, fondue dans le haut de l'écran, elle s'ouvre au clic.

use crate::ui::{Act, Ctx, Panel, Ui, font};
use core_portable::glyphs::Glyph;
use core_portable::paint::{Image, color, over, scale};
use core_portable::settings::Glow;
use core_portable::spectrum::BANDS;
use core_portable::theme::{Rgb, mix};
use core_portable::vector::Shape;
use std::f32::consts::{FRAC_PI_2, TAU};
use sys_windows::Result;
use sys_windows::media::{Order, Track};
use sys_windows::popup::{Input, Layer};

const SMALL: (f32, f32, f32) = (316.0, 34.0, 15.0);
/// Largeur prise quelques secondes quand un morceau commence.
const PEEK: f32 = 432.0;
const PEEK_SECONDS: f32 = 4.0;
const LARGE: (f32, f32, f32) = (440.0, 214.0, 24.0);
/// Traits de l'onde sous le titre.
const WAVE: usize = 80;
const EDGE: f32 = 26.0;
/// Part du volume pour un cran de molette.
const WHEEL: f32 = 0.04;
type Set = fn(f32) -> Act;

pub struct Island {
    pub panel: Panel,
    pub open: bool,
    /// De 0, fermée, à 1, ouverte.
    amount: f32,
    /// De 0, cachée, à 1, visible.
    present: f32,
    beat: f32,
    /// Élargissement en cours, de 0 à 1, et temps restant.
    peek: f32,
    peek_left: f32,
    /// Hauteurs du son, adoucies.
    levels: [f32; BANDS],
    title: String,
    /// Pochette réduite et floue, en fond de l'île ouverte.
    blur: Option<Image>,
    grab: Option<(i32, i32, bool)>,
}

/// Couleurs du reflet, claire puis profonde.
pub fn glow(x: Ctx) -> [Rgb; 2] {
    let a = x.theme.accent;
    match x.settings.look.glow {
        Glow::Etain => [[201, 206, 216], [126, 134, 149]],
        Glow::Echo => [a, mix(a, [255; 3], 0.4)],
        Glow::Pochette => x.world.track.as_ref().map_or([a, a], |t| t.colors),
        Glow::Boreale => [[31, 200, 165], [91, 108, 240]],
    }
}

impl Island {
    pub fn new(x: Ctx) -> Result<Self> {
        let k = x.sizes.k;
        let mut panel = Panel::new(Layer::Top, (LARGE.0, LARGE.1), k, EDGE)?;
        panel.fade = 1.0;
        let mut island = Self {
            panel,
            open: false,
            amount: 0.0,
            present: 0.0,
            beat: 0.0,
            peek: 0.0,
            peek_left: 0.0,
            levels: [0.0; BANDS],
            title: String::new(),
            blur: None,
            grab: None,
        };
        island.place(x, x.settings.island_x);
        island.track_changed(x);
        island.peek_left = 0.0;
        Ok(island)
    }

    pub fn track_changed(&mut self, x: Ctx) {
        self.panel.dirty = true;
        let track = x.world.track.as_ref();
        self.blur = track.and_then(|t| t.cover.as_ref()).map(|c| {
            let mut m = c.shrink(28, 28);
            m.blur(3);
            m
        });
        let title = track.map_or("", |t| &t.title);
        if title != self.title {
            self.title = title.to_owned();
            self.peek_left = PEEK_SECONDS;
        }
    }

    pub fn place(&mut self, x: Ctx, offset: i32) {
        let (f, k) = (x.screen.full, x.sizes.k);
        let half = LARGE.0 * k / 2.0;
        let middle = (f[0] + f[2]) as f32 / 2.0 + offset as f32 * k;
        let left = middle - half;
        let left = left.clamp(f[0] as f32, (f[2] as f32 - 2.0 * half).max(f[0] as f32));
        // Le contenu commence au ras de l'écran : la marge du haut est au-dessus.
        self.panel.place(left as i32, f[1]);
        self.panel.dirty = true;
    }

    /// Une lecture en pause depuis longtemps ne garde pas l'île, sauf si elle est ouverte.
    fn wanted(&self, x: Ctx) -> bool {
        let kept = x.world.track.is_some() && (self.open || x.world.lively());
        kept || x.settings.island_idle
    }

    pub fn input(&mut self, x: Ctx, input: Input) -> Option<Act> {
        match input {
            // La molette règle le son, île ouverte ou non.
            Input::Wheel(d) => {
                let (level, _) = x.world.level?;
                return Some(Act::Volume(level + d as f32 / 120.0 * WHEEL));
            }
            Input::Press(a, b) if !self.open => self.grab = Some((a, b, false)),
            Input::Move(a, _) => {
                if let Some((from, _, moved)) = &mut self.grab {
                    *moved |= (a - *from).abs() > 8;
                    if *moved {
                        let d = ((a - *from) as f32 / x.sizes.k) as i32 + x.settings.island_x;
                        self.place(x, if d.abs() < 24 { 0 } else { d });
                        return None;
                    }
                }
            }
            Input::Release(a, _) => {
                if let Some((from, _, true)) = self.grab.take() {
                    self.panel.input(input);
                    let d = ((a - from) as f32 / x.sizes.k) as i32 + x.settings.island_x;
                    let d = if d.abs() < 24 { 0 } else { d };
                    return Some(crate::ui::edit(move |s| s.island_x = d));
                }
            }
            _ => {}
        }
        self.panel.input(input)
    }

    pub fn moving(&self, x: Ctx) -> bool {
        self.panel.dirty
            || self.amount != f32::from(self.open)
            || self.present != f32::from(self.wanted(x))
            || self.peek != f32::from(self.peek_left > 0.0)
    }

    /// Le son bouge : à appeler quelques fois par seconde pendant la musique.
    /// `heard` : ce que le PC joue vraiment, quand l'écoute est disponible.
    pub fn tick(&mut self, seconds: f32, heard: Option<[f32; BANDS]>) {
        self.beat += seconds;
        self.peek_left = (self.peek_left - seconds).max(0.0);
        let t = self.beat;
        for (i, v) in self.levels.iter_mut().enumerate() {
            let f = i as f32;
            let to = heard.map_or_else(
                || 0.35 + 0.3 * (t * (3.1 + f % 5.0 * 0.7) + f * 1.7).sin(),
                |h| h[i],
            );
            let ease = if to > *v { 22.0 } else { 9.0 };
            *v += (to - *v) * (1.0 - (-seconds * ease).exp());
        }
        self.panel.dirty = true;
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        if !self.moving(x) {
            return;
        }
        let wanted = self.wanted(x);
        self.open &= wanted;
        let toward = |v: f32, to: f32, speed: f32| {
            let next = v + (to - v) * (1.0 - (-elapsed * speed).exp());
            if !x.animate || (next - to).abs() < 0.004 {
                to
            } else {
                next
            }
        };
        self.amount = toward(self.amount, f32::from(self.open), 13.0);
        self.present = toward(self.present, f32::from(wanted), 12.0);
        let peek = self.peek_left > 0.0 && x.world.track.is_some();
        if !peek {
            self.peek_left = 0.0;
        }
        self.peek = toward(self.peek, f32::from(peek), 9.0);
        if self.present == 0.0 {
            self.panel.popup.hide();
            self.panel.dirty = false;
            return;
        }
        let (a, peek) = (self.amount, self.peek);
        let playing = x.world.playing();
        let levels = self.levels.map(|v| if playing { v } else { 0.0 });
        let mix = |s: f32, l: f32| s + (l - s) * a;
        let (w, r) = (
            mix(SMALL.0 + (PEEK - SMALL.0) * peek, LARGE.0),
            mix(SMALL.2, LARGE.2),
        );
        let h = mix(SMALL.1, LARGE.1) * self.present;
        let colors = glow(x);
        let blur = self.blur.as_ref();
        self.panel.paint(x, |ui| {
            body(ui, (w, h, r), a, colors, blur);
            if a < 0.5 {
                small(ui, w, h, colors, 1.0 - a * 2.0, (peek, &levels));
            } else {
                large(ui, h, colors, a * 2.0 - 1.0, &levels);
            }
        });
        self.panel.show(1.0, false, 0.0);
    }
}

fn body(
    ui: &mut Ui,
    (w, h, r): (f32, f32, f32),
    open: f32,
    [c1, c2]: [Rgb; 2],
    blur: Option<&Image>,
) {
    let left = (LARGE.0 - w) / 2.0;
    // Dépasse vers le haut : seuls les coins du bas sont ronds.
    let area = ui.rect(left, -EDGE, w, h + EDGE);
    let k = ui.k;
    if open > 0.0 {
        ui.c.shadow(area, r * k, 22.0 * k, 0.5 * open);
    }
    let (gx, gy) = (ui.c.w as f32, area.y + area.h);
    ui.c.fill(area, r * k, |x, y| {
        let base = 0xFF00_0000;
        if open == 0.0 {
            return base;
        }
        if let Some(m) = blur {
            // La pochette floue éclaire le bas ; le haut reste noir, fondu dans l'écran.
            let u = (x as f32 - area.x) / area.w * (m.w as f32 - 1.0);
            let v = (y as f32 - area.y) / area.h;
            let s = m.stretch(u, (0.2 + v * 0.6) * (m.h as f32 - 1.0));
            let light = open * (0.06 + 0.36 * (v - 0.25).max(0.0));
            return over(base, scale(s, (light * 255.0) as u32));
        }
        // Deux lueurs venues du bas.
        let v = (gy - y as f32) / (170.0 * k);
        let u = x as f32 / gx;
        let spot = |cx: f32| (1.0 - ((u - cx) * 1.5).hypot(v)).clamp(0.0, 1.0);
        let one = over(base, color(c1, 0.13 * open * spot(0.2)));
        over(one, color(c2, 0.10 * open * spot(0.85)))
    });
    // Reflet coloré au bord bas.
    let line = r.min(h);
    ui.c.rim(area, r * k, k.max(1.0), [255; 3], |_, v| {
        let from = 1.0 - line / (h + EDGE);
        0.16 * ((v - from) / (1.0 - from)).clamp(0.0, 1.0)
    });
    // Raccords creux avec le bord de l'écran.
    if h > 14.0 {
        for side in [-1.0f32, 1.0] {
            let x = if side < 0.0 { left } else { left + w };
            let mut shape = vec![ui.point(x - side * 0.5, 0.0), ui.point(x + side * 8.0, 0.0)];
            for i in 0..=8 {
                let (s, c) = (i as f32 / 8.0 * FRAC_PI_2).sin_cos();
                shape.push(ui.point(x + side * 8.0 * (1.0 - s), 8.0 * (1.0 - c)));
            }
            shape.push(ui.point(x - side * 0.5, 8.0));
            ui.c.ink(&Shape::new().polygon(shape), 0xFF00_0000);
        }
    }
    ui.ink = [255; 3];
}

/// Teintes de la pochette, éclaircies : le fond est noir.
fn bright([c1, c2]: [Rgb; 2]) -> [Rgb; 2] {
    [mix(c1, [245; 3], 0.45), mix(c2, [245; 3], 0.6)]
}

/// Spectre serré, symétrique autour de sa ligne.
fn bars(ui: &mut Ui, x: f32, y: f32, levels: &[f32; BANDS], colors: [Rgb; 2], alpha: f32) {
    let [low, top] = bright(colors);
    for i in 0..7 {
        let v = levels[2 + i * 6].max(levels[4 + i * 6]);
        let h = 2.5 + 14.0 * v.clamp(0.0, 1.0);
        let ink = mix(low, top, i as f32 / 6.0);
        ui.fill(x + i as f32 * 4.0, y - h / 2.0, 2.2, h, 1.1, ink, alpha);
    }
}

fn small(
    ui: &mut Ui,
    w: f32,
    h: f32,
    colors: [Rgb; 2],
    alpha: f32,
    (peek, levels): (f32, &[f32; BANDS]),
) {
    let left = (LARGE.0 - w) / 2.0;
    let hot = ui.zone(left, 0.0, w, h, Act::IslandOpen(true));
    if h < 29.0 || alpha < 0.3 {
        return;
    }
    let y = h / 2.0 - 0.5;
    let Some(t) = ui.x.world.track.as_ref() else {
        ui.text(
            "Aucune musique",
            LARGE.0 / 2.0,
            y,
            font(13.0).center().alpha(0.7 * alpha),
        );
        return;
    };
    // Pochette ronde, entourée de l'avancement du morceau.
    let (cx, k) = (left + 19.0, ui.k);
    let c = ui.point(cx, y);
    match &t.cover {
        Some(m) => ui.picture(m, cx - 9.0, y - 9.0, 18.0, 18.0, 9.0),
        None => ui.glyph(Glyph::Music, cx, y, 13.0, 0.8 * alpha),
    }
    let ring = Shape::new().ring(c, 11.5 * k, 11.5 * k, 0.0, 1.4 * k);
    ui.c.ink(&ring, color([255; 3], 0.16 * alpha));
    if t.length > 1.0 {
        let done = (t.position() / t.length).clamp(0.0, 1.0) as f32;
        let arc = Shape::new().arc(c, 11.5 * k, 0.0, done.max(0.01) * TAU * 0.9999, 1.6 * k);
        ui.c.ink(&arc, color(bright(colors)[0], alpha));
    }
    let now = clock(t);
    let f = font(11.5).alpha(0.62 * alpha).right();
    let room = w - 104.0 - ui.text(&now, left + w - 52.0, y, f);
    let title = font(12.5).bold().alpha(alpha);
    let share = if t.artist.is_empty() || peek < 0.6 {
        room
    } else {
        room * 0.62
    };
    let used = ui.text(&t.title, left + 40.0, y, title.max(share));
    if peek > 0.6 && !t.artist.is_empty() && room - used > 50.0 {
        let f = font(12.5).alpha(0.55 * alpha * (peek - 0.6) / 0.4);
        ui.text(&t.artist, left + 48.0 + used, y, f.max(room - used - 8.0));
    }
    let right = left + w;
    if hot {
        // Au survol, le spectre laisse place à la pause.
        let g = if t.playing { Glyph::Pause } else { Glyph::Play };
        ui.round(g, right - 25.0, y, 26.0, Act::Media(Order::Toggle));
    } else {
        bars(ui, right - 40.0, y, levels, colors, alpha);
    }
}

/// « 1:34 / 3:42 », ou le seul temps écoulé quand la durée est inconnue.
pub fn clock(t: &Track) -> String {
    let now = time(t.position());
    if !t.timed {
        // Mieux vaut rien qu'un temps faux.
        String::new()
    } else if t.length > 1.0 {
        format!("{now} / {}", time(t.length))
    } else {
        now
    }
}

fn time(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Avancement du morceau : un filet et son repère.
pub fn line(ui: &mut Ui, (x, y, w): (f32, f32, f32), done: f32) {
    let (ink, accent) = (ui.ink, ui.x.theme.accent);
    ui.progress(x, y - 1.0, w, done, ink);
    let at = x + w * done.clamp(0.0, 1.0);
    ui.fill(at - 1.0, y - 4.0, 2.0, 8.0, 1.0, accent, 1.0);
}

fn large(ui: &mut Ui, h: f32, colors: [Rgb; 2], alpha: f32, levels: &[f32; BANDS]) {
    if h < 200.0 {
        return;
    }
    ui.zone(0.0, 0.0, LARGE.0, 118.0, Act::IslandOpen(false));
    let Some(t) = ui.x.world.track.clone() else {
        ui.text(
            "Aucune musique en cours",
            LARGE.0 / 2.0,
            100.0,
            font(13.0).center().alpha(alpha),
        );
        return;
    };
    let wide = ui.cover_width(92.0, 150.0);
    let (area, k) = (ui.rect(20.0, 18.0, wide, 92.0), ui.k);
    ui.c.shadow(area, 8.0 * k, 16.0 * k, 0.5 * alpha);
    ui.cover_in(20.0, 18.0, wide, 92.0);
    let left = 36.0 + wide;
    let title = font(18.0).bold().alpha(alpha).max(392.0 - left);
    ui.text(&t.title, left, 38.0, title);
    let artist = font(13.5).alpha(0.68 * alpha).max(392.0 - left);
    ui.text(&t.artist, left, 63.0, artist);
    // Application qui joue ; un clic passe à la suivante.
    let name = ui.x.world.source_name.clone();
    let act = Act::Media(Order::OtherSource);
    let hot = ui.zone(left, 84.0, 120.0, 24.0, act);
    let wide = ui.text(
        &name,
        left + 10.0,
        96.0,
        font(11.5).alpha(0.8 * alpha).max(150.0),
    );
    let back = if hot { 0.2 } else { 0.1 };
    ui.fill(left, 85.0, wide + 20.0, 22.0, 11.0, [255; 3], back * alpha);
    ui.round(Glyph::Close, 418.0, 24.0, 26.0, Act::IslandOpen(false));

    // Onde du morceau : claire jusqu'à l'instant présent, elle vit avec le son.
    let at = t.position();
    let long = t.length > 1.0;
    let done = if long { (at / t.length) as f32 } else { 1.0 };
    let [low, top] = bright(colors);
    let step = 400.0 / WAVE as f32;
    let seed = t
        .title
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    for i in 0..WAVE {
        let u = i as f32 / WAVE as f32;
        // Dessin propre à chaque titre, animé par les fréquences entendues.
        let n = (seed.wrapping_add(i as u32).wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0;
        let shape = 0.22 + 0.5 * n * (0.6 + 0.4 * (u * 19.0 + n).sin());
        let live = levels[(i * 7) % 52 + 2].clamp(0.0, 1.0);
        let tall = 3.0 + 25.0 * (shape * (0.45 + 0.4 * live) + 0.45 * live * live).min(1.0);
        let (ink, a) = if u <= done {
            (mix(low, top, u), 1.0)
        } else {
            ([255; 3], 0.2)
        };
        let x = 20.0 + i as f32 * step;
        ui.fill(x, 136.0 - tall / 2.0, 2.6, tall, 1.3, ink, a * alpha);
    }
    if long {
        let f = font(11.0).alpha(0.6 * alpha);
        ui.text(&time(at), 20.0, 162.0, f);
        ui.text(&time(t.length), 420.0, 162.0, f.right());
        if t.can_seek {
            let length = t.length;
            ui.seek((20.0, 120.0, 400.0, 32.0), move |v| {
                Act::Media(Order::Seek(f64::from(v) * length))
            });
        }
    } else {
        let f = font(11.0).alpha(0.6 * alpha);
        if t.timed {
            ui.text(&time(at), 20.0, 162.0, f);
        } else {
            ui.text("Lecture du temps…", 20.0, 162.0, f);
        }
    }
    let y = 184.0;
    ui.round(Glyph::Previous, 172.0, y, 34.0, Act::Media(Order::Previous));
    ui.round(Glyph::Next, 268.0, y, 34.0, Act::Media(Order::Next));
    let hot = ui.zone(200.0, y - 20.0, 40.0, 40.0, Act::Media(Order::Toggle));
    let d = if hot { 40.0 } else { 38.0 };
    let (x, top) = (220.0 - d / 2.0, y - d / 2.0);
    ui.fill(x, top, d, d, d / 2.0, [245; 3], alpha);
    let g = if t.playing { Glyph::Pause } else { Glyph::Play };
    ui.glyph_in(g, 220.0, y, 18.0, color([12, 12, 14], alpha));
    // À gauche l'application qui joue, à droite tout le PC.
    let w = ui.x.world;
    let app = (
        20.0,
        "Appli",
        w.app_level,
        Act::AppMute,
        Act::AppVolume as Set,
    );
    let pc = (310.0, "PC", w.level, Act::Mute, Act::Volume as Set);
    for (left, name, level, mute, set) in [app, pc] {
        let Some((level, muted)) = level else {
            continue;
        };
        let g = if muted { Glyph::Muted } else { Glyph::Volume };
        ui.round(g, left + 10.0, y, 26.0, mute);
        let shown = if muted { 0.0 } else { level };
        ui.slider((left + 28.0, y, 82.0), shown, 10.0, set);
        let word = if muted {
            format!("{name} · muet")
        } else {
            format!("{name} · {:.0} %", level * 100.0)
        };
        let f = font(10.5).center().alpha(0.6 * alpha);
        ui.text(&word, left + 69.0, y + 17.0, f);
    }
}
