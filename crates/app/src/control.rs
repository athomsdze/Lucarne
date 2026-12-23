//! Centre de contrôle.

use crate::draw::Glass;
use crate::ui::{Act, Ctx, Panel, Ui, edit, font};
use core_portable::glyphs::Glyph;
use core_portable::paint::color;
use core_portable::settings::Mode;
use sys_windows::Result;
use sys_windows::popup::Layer;

const WIDE: f32 = 356.0;

pub struct Control {
    pub panel: Panel,
    top: i32,
    height: f32,
}

fn height(x: Ctx) -> f32 {
    let mut h = 14.0 + 82.0 * 2.0 + 90.0;
    if x.world.brightness.is_some() {
        h += 90.0;
    }
    if x.world.track.is_some() {
        h += 82.0;
    }
    h + 2.0
}

impl Control {
    pub fn new(x: Ctx, top: i32) -> Result<Self> {
        let (k, tall) = (x.sizes.k, height(x));
        let mut panel = Panel::new(Layer::Focus, (WIDE, tall), k, 18.0)?;
        let right = x.screen.full[2] - (12.0 * k) as i32;
        panel.place(right - (WIDE * k) as i32, top + (8.0 * k) as i32);
        panel.frost(x, Glass::Panel);
        Ok(Self {
            panel,
            top,
            height: tall,
        })
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        // Une musique ou un curseur apparaît : le panneau s'agrandit.
        if self.height != height(x)
            && let Ok(mut new) = Self::new(x, self.top)
        {
            new.panel.fade = self.panel.fade;
            *self = new;
        }
        if !self.panel.moving() {
            return;
        }
        if self.panel.dirty {
            self.panel.paint_glass(x, 14.0, None, body);
        }
        self.panel.show(elapsed, x.animate, -10.0);
    }
}

fn tile(
    ui: &mut Ui,
    (x, y, w): (f32, f32, f32),
    g: Glyph,
    on: bool,
    words: (&str, &str),
    act: Act,
) {
    let hot = ui.zone(x, y, w, 70.0, act);
    let (ink, back) = (ui.ink, ui.x.theme.reverse());
    let alpha = match (on, hot) {
        (true, true) => 1.0,
        (true, false) => 0.92,
        (false, true) => 0.11,
        (false, false) => 0.06,
    };
    ui.fill(x, y, w, 70.0, 9.0, ink, alpha);
    let ink = if on { back } else { ink };
    if words.1.is_empty() {
        // Petite tuile : pictogramme au-dessus de son nom.
        ui.glyph_in(g, x + w / 2.0, y + 26.0, 18.0, color(ink, 1.0));
        let f = font(11.5).center().ink(ink).max(w - 8.0);
        ui.text(words.0, x + w / 2.0, y + 50.0, f);
        return;
    }
    ui.glyph_in(g, x + 24.0, y + 35.0, 18.0, color(ink, 1.0));
    let f = font(13.0).bold().ink(ink).max(w - 54.0);
    ui.text(words.0, x + 46.0, y + 27.0, f);
    let f = font(11.5).alpha(0.65).ink(ink).max(w - 54.0);
    ui.text(words.1, x + 46.0, y + 44.0, f);
}

fn body(ui: &mut Ui) {
    let (w, s) = (ui.x.world, ui.x.settings);
    let half = (WIDE - 40.0) / 2.0;
    let right = 14.0 + half + 12.0;
    let quarter = (half - 12.0) / 2.0;
    let net = if w.online { "Connecté" } else { "Hors ligne" };
    let g = if w.online {
        Glyph::Network
    } else {
        Glyph::Offline
    };
    tile(
        ui,
        (14.0, 14.0, half),
        g,
        w.online,
        ("Réseau", net),
        Act::Link("ms-settings:network"),
    );
    let link = Act::Link("ms-settings:bluetooth");
    tile(
        ui,
        (right, 14.0, half),
        Glyph::Bluetooth,
        false,
        ("Bluetooth", "Ouvrir"),
        link,
    );
    let link = Act::Link("ms-settings:quiethours");
    tile(
        ui,
        (14.0, 96.0, half),
        Glyph::Moon,
        false,
        ("Alertes", "Ouvrir"),
        link,
    );
    let light = ui.x.theme.light;
    let next = if light { Mode::Sombre } else { Mode::Clair };
    tile(
        ui,
        (right, 96.0, quarter),
        Glyph::Sun,
        light,
        ("Clair", ""),
        edit(move |s| s.look.mode = next),
    );
    let visual = s.visual;
    let turn = edit(move |s| s.visual = !visual);
    tile(
        ui,
        (right + quarter + 12.0, 96.0, quarter),
        Glyph::Wave,
        visual,
        ("Visuel", ""),
        turn,
    );

    let mut y = 178.0;
    let ink = ui.ink;
    let wide = WIDE - 28.0;
    ui.fill(14.0, y, wide, 78.0, 9.0, ink, 0.06);
    let (level, mute) = w.level.unwrap_or((0.0, true));
    let word = match (w.level.is_some(), mute) {
        (false, _) => "Aucune sortie audio".to_owned(),
        (_, true) => "Muet".to_owned(),
        _ => format!("{:.0} %", level * 100.0),
    };
    ui.text("Son", 28.0, y + 20.0, font(13.0).bold());
    ui.text(
        &word,
        14.0 + wide - 50.0,
        y + 20.0,
        font(12.0).right().dim(),
    );
    let g = if mute { Glyph::Muted } else { Glyph::Volume };
    ui.round(g, 14.0 + wide - 26.0, y + 20.0, 30.0, Act::Mute);
    ui.slider((28.0, y + 52.0, wide - 28.0), level, 14.0, Act::Volume);
    y += 90.0;
    if let Some(v) = w.brightness {
        ui.fill(14.0, y, wide, 78.0, 9.0, ink, 0.06);
        ui.text("Luminosité", 28.0, y + 20.0, font(13.0).bold());
        ui.text(
            &format!("{:.0} %", v * 100.0),
            14.0 + wide - 16.0,
            y + 20.0,
            font(12.0).right().dim(),
        );
        ui.slider((28.0, y + 52.0, wide - 28.0), v, 14.0, Act::Brightness);
        y += 90.0;
    }
    if let Some(t) = w.track.clone() {
        ui.fill(14.0, y, wide, 70.0, 9.0, ink, 0.06);
        ui.cover(26.0, y + 12.0, 46.0);
        ui.text(&t.title, 84.0, y + 27.0, font(13.0).bold().max(118.0));
        ui.text(&t.artist, 84.0, y + 45.0, font(12.0).dim().max(118.0));
        ui.transport(WIDE - 82.0, y + 35.0, t.playing);
    }
}
