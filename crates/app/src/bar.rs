//! Barre du haut : application active, état du PC, date et heure.

use crate::draw::{self, Glass};
use crate::ui::{Act, Ctx, Panel, Ui, View, font};
use core_portable::date::{DAYS, MONTHS};
use core_portable::glyphs::Glyph;
use core_portable::paint::{color, over};
use sys_windows::Result;
use sys_windows::appbar::Strip;
use sys_windows::popup::Layer;
use sys_windows::screen::Bounds;

pub const HEIGHT: f32 = 30.0;

pub struct Bar {
    pub panel: Panel,
    /// Rend la place à Windows quand la barre disparaît.
    _strip: Option<Strip>,
    area: Bounds,
}

impl Bar {
    pub fn new(x: Ctx) -> Result<Self> {
        let (f, k) = (x.screen.full, x.sizes.k);
        let mut panel = Panel::new(Layer::Top, ((f[2] - f[0]) as f32 / k, HEIGHT), k, 0.0)?;
        // Les images de contrôle ne touchent pas à l'écran.
        let mut strip = (!cfg!(feature = "snapshot")).then(|| Strip::new(&panel.popup));
        let area = strip
            .as_mut()
            .map_or(f, |s| s.reserve(f, (HEIGHT * k).round() as i32));
        panel.place(area[0], area[1]);
        panel.fade = 1.0;
        if x.settings.look.bar_glass {
            panel.frost(x, Glass::Panel);
        }
        Ok(Self {
            panel,
            _strip: strip,
            area: f,
        })
    }

    pub fn fits(&self, x: Ctx) -> bool {
        self.area == x.screen.full
    }

    pub fn frame(&mut self, x: Ctx) {
        if !self.panel.dirty {
            return;
        }
        let glass = x.settings.look.bar_glass;
        if glass {
            self.panel.frost(x, Glass::Panel);
        }
        let wide = (self.area[2] - self.area[0]) as f32 / x.sizes.k;
        let draw = |ui: &mut Ui| {
            if !glass {
                // Voile qui s'éteint vers le bas : le texte reste lisible sur tout fond.
                // Toujours sombre à texte clair : le fond d'écran, lui, ne suit pas le mode.
                ui.ink = [255; 3];
                let h = ui.c.h as f32;
                let w = ui.c.w;
                for (y, line) in ui.c.px.chunks_exact_mut(w).enumerate() {
                    let v = 1.0 - y as f32 / h;
                    line.fill(over(color([0; 3], 0.55 * v), 0x0100_0000));
                }
            }
            contents(ui, wide);
        };
        if glass {
            self.panel.paint_flat(x, draw);
        } else {
            self.panel.paint(x, draw);
        }
        self.panel.show(1.0, false, 0.0);
    }
}

fn contents(ui: &mut Ui, wide: f32) {
    let w = ui.x.world;
    let mid = HEIGHT / 2.0 - 0.5;
    let f = font(12.5);

    // À gauche : logo et application active.
    let hot = ui.zone(8.0, 3.0, 34.0, 24.0, Act::Show(View::Options));
    if hot {
        let ink = ui.ink;
        ui.fill(8.0, 3.0, 34.0, 24.0, 5.0, ink, 0.1);
    }
    let logo = draw::logo((40.0 * ui.k) as usize);
    ui.picture(&logo, 17.0, 7.0, 16.0, 16.0, 3.5);
    let name = if w.active.is_empty() {
        "Bureau"
    } else {
        w.active.as_str()
    };
    ui.text(name, 48.0, mid, f.bold().max(320.0));

    // À droite, de droite à gauche.
    let n = w.now;
    let day = &DAYS[n.weekday()];
    let short: String = day.chars().take(3).collect();
    let month = MONTHS[n.month as usize - 1];
    let time = format!("{short}. {} {month}  {:02}:{:02}", n.day, n.hour, n.minute);
    let mut right = wide - 14.0;
    let long = ui.text(&time, right, mid, f.right());
    if ui.zone(
        right - long - 10.0,
        3.0,
        long + 18.0,
        24.0,
        Act::Link("ms-settings:dateandtime"),
    ) {
        let ink = ui.ink;
        ui.fill(right - long - 10.0, 3.0, long + 18.0, 24.0, 5.0, ink, 0.12);
    }
    right -= long + 20.0;

    let muted = w.level.is_none_or(|l| l.1 || l.0 < 0.005);
    let sound = if muted { Glyph::Muted } else { Glyph::Volume };
    let net = if w.online {
        Glyph::Network
    } else {
        Glyph::Offline
    };
    let hot = ui.zone(right - 62.0, 3.0, 62.0, 24.0, Act::Show(View::Control));
    if hot {
        let ink = ui.ink;
        ui.fill(right - 62.0, 3.0, 62.0, 24.0, 5.0, ink, 0.1);
    }
    ui.glyph(net, right - 45.0, mid, 15.0, 1.0);
    ui.glyph(sound, right - 17.0, mid, 15.0, 1.0);
    right -= 68.0;

    if let Some((level, charging)) = w.battery {
        let t = format!("{level} %{}", if charging { " en charge" } else { "" });
        right -= ui.text(&t, right, mid, f.right()) + 14.0;
    }
    if let Some(k) = w.keyboard {
        right -= ui.text(k, right, mid, f.bold().right()) + 12.0;
    }
    if ui.zone(right - 32.0, 3.0, 32.0, 24.0, Act::Show(View::Finder)) {
        let ink = ui.ink;
        ui.fill(right - 32.0, 3.0, 32.0, 24.0, 5.0, ink, 0.1);
    }
    ui.glyph(Glyph::Search, right - 16.0, mid, 14.5, 1.0);
    right -= 40.0;
    if let Some(left) = w.focus_left() {
        let m = left.as_secs().div_ceil(60);
        let t = format!("{m} min");
        let long = ui.text(&t, right, mid, f.right());
        let accent = color(ui.x.theme.accent, 1.0);
        ui.glyph_in(Glyph::Clock, right - long - 13.0, mid, 15.0, accent);
        right -= long + 32.0;
    }
    if ui.x.settings.privacy {
        // Orange : micro. Vert : caméra. Reconnaissables aussi par leur dessin.
        for (on, g, ink) in [
            (w.privacy.0, Glyph::Micro, [255, 159, 64]),
            (w.privacy.1, Glyph::Camera, [82, 214, 120]),
        ] {
            if on {
                ui.fill(right - 22.0, 5.0, 22.0, 20.0, 5.0, ink, 1.0);
                ui.glyph_in(g, right - 11.0, mid, 13.0, color([18, 20, 28], 1.0));
                right -= 27.0;
            }
        }
    }
}
