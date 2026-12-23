//! Rassemble tout ce qui n'est pas le dock : barre, île, widgets, visualiseur, panneaux.

use crate::bar::{self, Bar};
use crate::control::Control;
use crate::finder::Finder;
use crate::island::Island;
use crate::options::Options;
use crate::toast::{Message, Toast};
use crate::ui::{Act, Ctx, View};
use crate::visual::{Config, Visual};
use crate::widgets::{self, Widgets};
use core_portable::catalog::Catalog;
use core_portable::widgets::Kind;
use std::time::{Duration, Instant};
use sys_windows::Result;
use sys_windows::popup::Input;

#[derive(Default)]
pub struct Desk {
    pub bar: Option<Bar>,
    pub island: Option<Island>,
    pub widgets: Widgets,
    pub visual: Option<Visual>,
    pub stage: Option<Visual>,
    pub finder: Option<Finder>,
    pub control: Option<Control>,
    pub options: Option<Options>,
    pub toast: Option<Toast>,
    /// Une application occupe tout l'écran : la barre et l'île se retirent.
    pub covered: bool,
    /// Le bureau est entièrement caché : widgets et visualiseur se reposent.
    pub buried: bool,
    closed: Option<(View, Instant)>,
    options_at: Option<(i32, i32)>,
}

pub enum Reply {
    /// Cette fenêtre n'est pas à nous.
    Unknown,
    Nothing,
    Act(Act),
    WidgetMenu(usize, (i32, i32)),
}

impl Desk {
    /// Crée, retire ou refait chaque partie selon les réglages.
    pub fn sync(&mut self, x: Ctx, fresh: bool) -> Result<()> {
        let s = x.settings;
        if !s.bar
            || self
                .bar
                .as_ref()
                .is_some_and(|b| !b.fits(x) || b.panel.k != x.sizes.k)
        {
            self.bar = None;
        }
        if s.bar && self.bar.is_none() {
            self.bar = Some(Bar::new(x)?);
            // L'île reste devant la barre.
            self.island = None;
        }
        if let Some(v) = self.visual.as_ref().filter(|_| fresh) {
            v.new_wall();
        }
        if let Some(b) = &mut self.bar {
            b.panel.dirty = true;
        }
        if !s.island || self.island.as_ref().is_some_and(|i| i.panel.k != x.sizes.k) {
            self.island = None;
        }
        match &mut self.island {
            Some(i) => i.place(x, s.island_x),
            None if s.island => self.island = Some(Island::new(x)?),
            None => {}
        }
        self.widgets.sync(x, fresh)?;
        if fresh {
            if let Some(o) = &mut self.options {
                o.panel.frost(x, crate::draw::Glass::Panel);
            }
            if let Some(c) = &mut self.control {
                c.panel.frost(x, crate::draw::Glass::Panel);
            }
        }
        self.touch_panels();
        self.widgets.touch_all();
        self.sync_visual(x);
        Ok(())
    }

    pub fn touch_panels(&mut self) {
        if let Some(o) = &mut self.options {
            o.panel.dirty = true;
        }
        if let Some(c) = &mut self.control {
            c.panel.dirty = true;
        }
        if let Some(i) = &mut self.island {
            i.panel.dirty = true;
        }
    }

    pub fn touch_bar(&mut self) {
        if let Some(b) = &mut self.bar {
            b.panel.dirty = true;
        }
    }

    pub fn track_changed(&mut self, x: Ctx) {
        if let Some(i) = &mut self.island {
            i.track_changed(x);
        }
        self.sync_visual(x);
        self.widgets.touch(&[Kind::Lecture]);
    }

    pub fn sync_visual(&mut self, x: Ctx) {
        let accent = x.theme.accent;
        if self.stage.as_ref().is_some_and(Visual::ended) {
            self.stage = None;
        }
        let cover = x.world.palette();
        let free = !self.covered && self.stage.is_none();
        let config = Config {
            draw: x.settings.visual && free && !self.buried,
            listen: x.settings.island && free && x.world.playing(),
            ..Config::new(x.settings, accent, cover)
        };
        let wanted = config.draw || config.listen;
        if !x.settings.visual && !wanted {
            self.visual = None;
        }
        match &self.visual {
            Some(v) => v.configure(config),
            // Sans bureau disponible, le reste du logiciel continue.
            None if wanted => {
                self.visual = Visual::start(x.screen.full, false, config).ok();
            }
            None => {}
        }
        if let Some(v) = &self.stage {
            v.configure(Config {
                draw: true,
                ..Config::new(x.settings, accent, cover)
            });
        }
    }

    pub fn show_stage(&mut self, x: Ctx) {
        let cover = x.world.palette();
        let config = Config {
            draw: true,
            ..Config::new(x.settings, x.theme.accent, cover)
        };
        self.stage = Visual::start(x.screen.full, true, config).ok();
        self.sync_visual(x);
    }

    /// Un panneau à la fois. Le clic qui vient de le fermer ne le rouvre pas.
    pub fn show(&mut self, x: Ctx, view: View) -> Result<()> {
        let again = self
            .closed
            .is_some_and(|(v, t)| v == view && t.elapsed() < Duration::from_millis(350));
        let had = match view {
            View::Finder => self.finder.as_ref().is_some_and(|f| !f.cities),
            View::City => self.finder.as_ref().is_some_and(|f| f.cities),
            View::Control => self.control.is_some(),
            View::Options => self.options.is_some(),
            View::Grid => false,
        };
        self.close();
        if again || had {
            return Ok(());
        }
        let top = match &self.bar {
            Some(_) => x.screen.full[1] + (bar::HEIGHT * x.sizes.k) as i32,
            None => x.screen.work[1],
        };
        match view {
            View::Finder | View::City => {
                self.finder = Some(Finder::new(x, view == View::City)?);
            }
            View::Control => {
                self.control = Some(Control::new(x, top)?);
                x.world.read_brightness();
            }
            View::Options => self.options = Some(Options::new(x, 0, self.options_at)?),
            View::Grid => {}
        }
        Ok(())
    }

    pub fn close(&mut self) {
        let view = match (&self.finder, &self.control, &self.options) {
            (Some(f), ..) if f.cities => View::City,
            (Some(_), ..) => View::Finder,
            (_, Some(_), _) => View::Control,
            (.., Some(_)) => View::Options,
            _ => return,
        };
        self.closed = Some((view, Instant::now()));
        if let Some(o) = &self.options {
            self.options_at = o.spot;
        }
        (self.finder, self.control, self.options) = (None, None, None);
    }

    pub fn notify(&mut self, x: Ctx, m: Message, bottom: i32) -> Result<()> {
        self.toast = Some(Toast::new(x, m, bottom)?);
        Ok(())
    }

    pub fn popup(&mut self, x: Ctx, catalog: &Catalog, id: u32, input: Input) -> Reply {
        let give = |a: Option<Act>| a.map_or(Reply::Nothing, Reply::Act);
        let key = matches!(input, Input::Key(sys_windows::popup::Key::Escape));
        if let Some(b) = self.bar.as_mut().filter(|b| b.panel.popup.id() == id) {
            return give(b.panel.input(input));
        }
        if let Some(i) = self.island.as_mut().filter(|i| i.panel.popup.id() == id) {
            return give(i.input(x, input));
        }
        if let Some(f) = self.finder.as_mut().filter(|f| f.panel.popup.id() == id) {
            return give(f.input(catalog, x.world.now, input));
        }
        if let Some(c) = self.control.as_mut().filter(|c| c.panel.popup.id() == id) {
            if key || input == Input::Blur {
                return Reply::Act(Act::Close);
            }
            return give(c.panel.input(input));
        }
        if let Some(o) = self.options.as_mut().filter(|o| o.panel.popup.id() == id) {
            if key {
                return Reply::Act(Act::Close);
            }
            return give(o.input(x, input));
        }
        if let Some(t) = self.toast.as_mut().filter(|t| t.panel.popup.id() == id) {
            let act = t.panel.input(input);
            if act.is_some() {
                self.toast = None;
            }
            return give(act);
        }
        if let Some(i) = self.widgets.find(id) {
            return match self.widgets.input(x, i, input) {
                widgets::Reply::Nothing => Reply::Nothing,
                widgets::Reply::Act(a) => Reply::Act(a),
                widgets::Reply::Menu(i, at) => Reply::WidgetMenu(i, at),
            };
        }
        Reply::Unknown
    }

    pub fn moving(&self, x: Ctx) -> bool {
        !self.covered
            && (self.bar.as_ref().is_some_and(|b| b.panel.dirty)
                || self.island.as_ref().is_some_and(|i| i.moving(x)))
            || !self.buried && self.widgets.moving()
            || self.finder.as_ref().is_some_and(|f| f.panel.moving())
            || self.control.as_ref().is_some_and(|c| c.panel.moving())
            || self.options.as_ref().is_some_and(|o| o.panel.moving())
            || self.toast.as_ref().is_some_and(|t| t.panel.moving())
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        if self.covered {
            if let Some(b) = &mut self.bar {
                b.panel.popup.hide();
                b.panel.dirty = true;
            }
            if let Some(i) = &mut self.island {
                i.panel.popup.hide();
                i.panel.dirty = true;
            }
        } else {
            if let Some(b) = &mut self.bar {
                b.frame(x);
            }
            if let Some(i) = &mut self.island {
                i.frame(x, elapsed);
            }
        }
        if !self.buried {
            self.widgets.frame(x, elapsed);
        }
        if let Some(f) = &mut self.finder {
            f.frame(x, elapsed);
        }
        if let Some(c) = &mut self.control {
            c.frame(x, elapsed);
        }
        if let Some(o) = &mut self.options {
            o.frame(x, elapsed);
        }
        if let Some(t) = &mut self.toast {
            t.frame(x, elapsed);
        }
    }

    pub fn island_open(&self) -> bool {
        self.island.as_ref().is_some_and(|i| i.open)
    }
}
