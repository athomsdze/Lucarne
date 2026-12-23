//! Messages passagers : nouvelle application, rappel, fin du minuteur.

use crate::draw::Glass;
use crate::ui::{Act, Ctx, Panel, font};
use core_portable::glyphs::Glyph;
use core_portable::paint::Image;
use sys_windows::Result;
use sys_windows::popup::Layer;

const SIZE: (f32, f32) = (372.0, 116.0);

pub struct Message {
    pub title: String,
    pub text: String,
    /// Icône d'application, sinon un pictogramme.
    pub icon: Option<Image>,
    pub glyph: Glyph,
    pub button: Option<(&'static str, Act)>,
}

pub struct Toast {
    pub panel: Panel,
    message: Message,
}

impl Toast {
    /// `bottom` : bas disponible, au-dessus du dock.
    pub fn new(x: Ctx, message: Message, bottom: i32) -> Result<Self> {
        let k = x.sizes.k;
        let mut panel = Panel::new(Layer::Top, SIZE, k, 18.0)?;
        let left = x.screen.work[2] - ((SIZE.0 + 20.0) * k) as i32;
        panel.place(left, bottom - (SIZE.1 * k) as i32);
        panel.frost(x, Glass::Panel);
        Ok(Self { panel, message })
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        if !self.panel.moving() {
            return;
        }
        if self.panel.dirty {
            let m = &self.message;
            self.panel.paint_glass(x, 14.0, None, |ui| {
                match &m.icon {
                    Some(i) => ui.picture(i, 18.0, 20.0, 54.0, 54.0, 12.0),
                    None => {
                        let ink = ui.ink;
                        ui.fill(18.0, 20.0, 54.0, 54.0, 9.0, ink, 0.07);
                        ui.glyph(m.glyph, 45.0, 47.0, 24.0, 0.9);
                    }
                }
                ui.text(&m.title, 88.0, 30.0, font(13.5).bold().max(266.0));
                ui.text(&m.text, 88.0, 50.0, font(12.5).dim().max(266.0));
                let mut left = 88.0;
                if let Some((name, act)) = &m.button {
                    ui.button(name, left, 68.0, 150.0, true, act.clone());
                    left += 160.0;
                }
                ui.button("Fermer", left, 68.0, 96.0, false, Act::Close);
            });
        }
        self.panel.show(elapsed, x.animate, 14.0);
    }
}
