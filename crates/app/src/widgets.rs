//! Widgets posés sur le bureau, derrière les fenêtres.

use crate::draw::Glass;
use crate::google::{self, Ask};
use crate::island::{self, line};
use crate::ui::{Act, Clean, Ctx, Panel, Ui, View, edit, font};
use crate::world::{Stage, Timer};
use core_portable::clean::{BIN, GROUPS, size_text};
use core_portable::date::{DAYS, MONTHS, Moment};
use core_portable::glyphs::Glyph;
use core_portable::paint::color;
use core_portable::scenes::Snow;
use core_portable::settings::Settings;
use core_portable::vector::Shape;
use core_portable::weather::{Sky, sky};
use core_portable::widgets::{Kind, Placed, Size, free_spot, snap};
use std::f32::consts::TAU;
use sys_windows::Result;
use sys_windows::popup::{Input, Layer};
use sys_windows::windows_list::Window;

const RADIUS: f32 = 14.0;
const EDGE: f32 = 18.0;
const SNOW_SECONDS: f32 = 20.0;

struct Widget {
    panel: Panel,
    placed: Placed,
    snow: Option<(Snow, f32)>,
}

struct Drag {
    i: usize,
    from: (i32, i32),
    start: (i32, i32),
    moved: bool,
}

#[derive(Default)]
pub struct Widgets {
    all: Vec<Widget>,
    drag: Option<Drag>,
}

pub enum Reply {
    Nothing,
    Act(Act),
    /// Clic droit sur le widget de ce rang, à ce point.
    Menu(usize, (i32, i32)),
}

/// Zone disponible, en pixels à 100 %.
pub fn area(x: Ctx) -> (i32, i32) {
    let (w, k) = (x.screen.work, x.sizes.k);
    (
        ((w[2] - w[0]) as f32 / k) as i32,
        ((w[3] - w[1]) as f32 / k) as i32,
    )
}

pub fn add(x: Ctx, kind: Kind, size: Size) -> Act {
    let a = area(x);
    edit(move |s: &mut Settings| {
        let spot = free_spot(&s.widgets, kind, size, a);
        s.widgets.push(spot);
        s.widgets_on = true;
    })
}

impl Widgets {
    /// Refait les fenêtres selon les réglages ; garde celles qui n'ont pas changé.
    pub fn sync(&mut self, x: Ctx, fresh: bool) -> Result<()> {
        let wanted: &[Placed] = if x.settings.widgets_on {
            &x.settings.widgets
        } else {
            &[]
        };
        let mut old = std::mem::take(&mut self.all);
        old.retain(|w| w.panel.k == x.sizes.k);
        self.drag = None;
        for p in wanted {
            let same = old
                .iter()
                .position(|w| w.placed.kind == p.kind && w.placed.size == p.size);
            let mut w = match same {
                Some(i) => old.remove(i),
                None => {
                    let (a, b) = p.size.px();
                    // Essai à la souris : devant les fenêtres ouvertes, pour ne toucher à aucune.
                    let test =
                        cfg!(feature = "snapshot") && std::env::var_os("LUCARNE_VIVANT").is_some();
                    let layer = if test { Layer::Top } else { Layer::Desktop };
                    let panel = Panel::new(layer, (a as f32, b as f32), x.sizes.k, EDGE)?;
                    if p.kind == Kind::Drive {
                        panel.popup.accept_files();
                    }
                    let snow = (p.kind == Kind::Neige).then(|| (Snow::new(70), SNOW_SECONDS));
                    Widget {
                        panel,
                        placed: *p,
                        snow,
                    }
                }
            };
            let moved = same.is_none() || w.placed != *p || fresh;
            w.placed = *p;
            if moved {
                w.settle(x);
            }
            self.all.push(w);
        }
        Ok(())
    }

    pub fn find(&self, id: u32) -> Option<usize> {
        self.all.iter().position(|w| w.panel.popup.id() == id)
    }

    pub fn has(&self, kinds: &[Kind]) -> bool {
        self.all.iter().any(|w| kinds.contains(&w.placed.kind))
    }

    pub fn touch(&mut self, kinds: &[Kind]) {
        for w in self
            .all
            .iter_mut()
            .filter(|w| kinds.contains(&w.placed.kind))
        {
            w.panel.dirty = true;
        }
    }

    /// Suit le bureau quand il passe devant les applications, puis retourne derrière elles.
    pub fn over_desktop(&self, desktop: Option<Window>) {
        for w in &self.all {
            w.panel.popup.over_desktop(desktop);
        }
    }

    pub fn touch_all(&mut self) {
        self.all.iter_mut().for_each(|w| w.panel.dirty = true);
    }

    pub fn shake(&mut self) {
        for (s, left) in self.all.iter_mut().filter_map(|w| w.snow.as_mut()) {
            s.shake();
            *left = SNOW_SECONDS;
        }
    }

    /// La neige tombe encore.
    pub fn snowing(&self) -> bool {
        self.all
            .iter()
            .any(|w| w.snow.as_ref().is_some_and(|s| s.1 > 0.0))
    }

    pub fn snow_tick(&mut self, seconds: f32) {
        for w in &mut self.all {
            if let Some((_, left)) = w.snow.as_mut().filter(|s| s.1 > 0.0) {
                *left -= seconds;
                w.panel.dirty = true;
            }
        }
    }

    pub fn moving(&self) -> bool {
        self.all.iter().any(|w| w.panel.moving())
    }

    pub fn input(&mut self, x: Ctx, i: usize, input: Input) -> Reply {
        let locked = x.settings.locked;
        let w = &mut self.all[i];
        match input {
            Input::Menu(a, b) => return Reply::Menu(i, (a, b)),
            Input::Press(a, b) if !locked && !w.panel.over_zone(a, b) => {
                let start = (w.placed.right, w.placed.top);
                self.drag = Some(Drag {
                    i,
                    from: (a, b),
                    start,
                    moved: false,
                });
            }
            Input::Move(a, b) => {
                if let Some(d) = &mut self.drag {
                    let (dx, dy) = (a - d.from.0, b - d.from.1);
                    d.moved |= dx.abs().max(dy.abs()) > 5;
                    if d.moved {
                        let k = x.sizes.k;
                        let to = (
                            d.start.0 - (dx as f32 / k) as i32,
                            d.start.1 + (dy as f32 / k) as i32,
                        );
                        let i = d.i;
                        let placed: Vec<Placed> = self.all.iter().map(|w| w.placed).collect();
                        let free = area(x);
                        let to = if x.settings.snap {
                            snap(&placed, i, to, free)
                        } else {
                            (to.0.clamp(0, free.0 - 60), to.1.clamp(0, free.1 - 60))
                        };
                        let w = &mut self.all[i];
                        (w.placed.right, w.placed.top) = to;
                        w.locate(x);
                        w.panel.dirty = true;
                        return Reply::Nothing;
                    }
                }
            }
            Input::Release(..) => {
                if let Some(d) = self.drag.take().filter(|d| d.moved) {
                    let w = &mut self.all[d.i];
                    w.settle(x);
                    let p = w.placed;
                    return Reply::Act(edit(move |s| {
                        if let Some(o) = s.widgets.get_mut(d.i) {
                            *o = p;
                        }
                    }));
                }
            }
            Input::Wheel(v) => {
                let mail = w.placed.kind == Kind::Mails;
                if !mail && w.placed.kind != Kind::Drive {
                    return Reply::Nothing;
                }
                let room = x.world.google.room(mail, w.placed.size);
                let ask = Ask::Scroll(mail, -v.signum(), room);
                return Reply::Act(Act::Google(ask));
            }
            Input::Over(a, b) => {
                // Ces cases remplacent le contenu tant que les fichiers sont au-dessus.
                w.panel.input(Input::Move(a, b));
                let size = Some(w.placed.size);
                if x.world.google.over != size {
                    return Reply::Act(Act::Google(Ask::Over(size)));
                }
                return Reply::Nothing;
            }
            Input::Out => {
                w.panel.input(Input::Leave);
                return Reply::Act(Act::Google(Ask::Over(None)));
            }
            Input::Drop(a, b) => {
                let files = sys_windows::popup::dropped().into_iter();
                let files: Vec<String> = files
                    .filter_map(|p| p.into_os_string().into_string().ok())
                    .collect();
                // Lâché avant même que les cases soient dessinées : la fenêtre demandera où.
                let ready = x.world.google.over == Some(w.placed.size);
                let act = w.panel.act_at(a, b).filter(|_| ready);
                w.panel.input(Input::Leave);
                return Reply::Act(match act {
                    Some(Act::Google(Ask::Send(mut to))) => {
                        to.files = files;
                        Act::Google(Ask::Send(to))
                    }
                    _ => Act::Page(true, x.world.google.choose(files)),
                });
            }
            Input::Blur if x.world.google.typing(w.placed.kind == Kind::Mails) => {
                let mail = w.placed.kind == Kind::Mails;
                return Reply::Act(Act::Google(Ask::Typing(mail, false)));
            }
            Input::Char(_) | Input::Key(_)
                if matches!(w.placed.kind, Kind::Drive | Kind::Mails) =>
            {
                let mail = w.placed.kind == Kind::Mails;
                let act = x.world.google.key(mail, input);
                return act.map_or(Reply::Nothing, Reply::Act);
            }
            _ => {}
        }
        let w = &mut self.all[i];
        if let (Input::Move(..), Some((_, left))) = (input, &mut w.snow) {
            *left = left.max(6.0);
        }
        let act = w.panel.input(input);
        if matches!(act, Some(Act::Google(Ask::Typing(_, true)))) {
            w.panel.popup.focus();
        }
        act.map_or(Reply::Nothing, Reply::Act)
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        for w in &mut self.all {
            if w.panel.dirty {
                w.draw(x);
                w.panel.show(elapsed, x.animate, 10.0);
            } else if w.panel.fade < 1.0 {
                w.panel.show(elapsed, x.animate, 10.0);
            }
        }
    }

    #[cfg(feature = "snapshot")]
    pub fn panels(&mut self) -> impl Iterator<Item = &mut Panel> {
        self.all.iter_mut().map(|w| &mut w.panel)
    }
}

impl Widget {
    fn locate(&mut self, x: Ctx) {
        let (w, k) = (x.screen.work, x.sizes.k);
        let p = &self.placed;
        let (wide, _) = p.size.px();
        let left = w[2] - ((p.right + wide) as f32 * k).round() as i32;
        self.panel
            .place(left, w[1] + (p.top as f32 * k).round() as i32);
    }

    fn settle(&mut self, x: Ctx) {
        self.locate(x);
        self.panel.frost(x, Glass::Widget);
    }

    fn draw(&mut self, x: Ctx) {
        let p = self.placed;
        let (w, h) = p.size.px();
        let (w, h) = (w as f32, h as f32);
        let snow = &mut self.snow;
        self.panel.paint_glass(x, RADIUS, None, |ui| match p.kind {
            Kind::Horloge => clock(ui, w, h),
            Kind::Mondiales => zones(ui, p.size, w, h),
            Kind::Rebours => countdown(ui, p.size, w, h),
            Kind::Meteo => weather(ui, p.size, w, h),
            Kind::Calendrier => calendar(ui, p.size, w, h),
            Kind::Rappels => reminders(ui, p.size, w, h),
            Kind::Focus => focus(ui, p.size, w, h),
            Kind::Systeme => system(ui, p.size, w, h),
            Kind::Batteries => battery(ui, w, h),
            Kind::Lecture => playing(ui, p.size, w, h),
            Kind::Photos => photo(ui, w, h),
            Kind::Nettoyage => cleaner(ui, p.size, w, h),
            Kind::Mails => google::mails(ui, p.size, w, h),
            Kind::Drive => google::drive(ui, p.size, w, h),
            Kind::Neige => {
                if let Some((s, _)) = snow {
                    let r = ui.rect(8.0, 8.0, w - 16.0, h - 14.0);
                    s.draw(&mut ui.c, r, 1.0 / 20.0);
                }
                ui.zone(8.0, 8.0, w - 16.0, h - 16.0, Act::Shake);
            }
        });
    }
}

fn face(ui: &mut Ui, cx: f32, cy: f32, r: f32, m: Moment, seconds: bool) {
    let ink = ui.ink;
    let accent = ui.x.theme.accent;
    let k = ui.k;
    let big = r > 55.0;
    let mut ticks = [Shape::new(), Shape::new()];
    for i in 0..60 {
        let (s, c) = (i as f32 / 60.0 * TAU).sin_cos();
        let long = i % 5 == 0;
        let p = |d: f32| ui.point(cx + s * d, cy - c * d);
        let line = [p(r * if long { 0.9 } else { 0.94 }), p(r)];
        ticks[usize::from(long)].trace(&line, if long { 1.5 } else { 1.0 } * k);
    }
    ui.c.ink(&ticks[0], color(ink, 0.26));
    ui.c.ink(&ticks[1], color(ink, 0.85));
    if big {
        for (i, t) in ["12", "3", "6", "9"].into_iter().enumerate() {
            let (s, c) = (i as f32 / 4.0 * TAU).sin_cos();
            let f = font(12.0).center().alpha(0.7);
            ui.text(t, cx + s * r * 0.74, cy - c * r * 0.74, f);
        }
    }
    let hour = (m.hour % 12) as f32 + m.minute as f32 / 60.0;
    let minute = m.minute as f32 + m.second as f32 / 60.0;
    let mut hand = |turn: f32, long: f32, back: f32, wide: f32, ink: u32| {
        let (s, c) = (turn * TAU).sin_cos();
        let line = [
            ui.point(cx - s * back, cy + c * back),
            ui.point(cx + s * long, cy - c * long),
        ];
        ui.c.ink(&Shape::new().stroke(&line, wide * k), ink);
    };
    let wide = if big { 3.2 } else { 2.4 };
    hand(hour / 12.0, r * 0.5, 0.0, wide, color(ink, 1.0));
    hand(minute / 60.0, r * 0.82, 0.0, wide * 0.66, color(ink, 1.0));
    if seconds {
        let turn = m.second as f32 / 60.0;
        hand(turn, r * 0.9, r * 0.18, 1.1, color(accent, 1.0));
    }
    let c = ui.point(cx, cy);
    ui.c.ink(&Shape::new().circle(c, 2.6 * k), color(accent, 1.0));
}

fn clock(ui: &mut Ui, w: f32, h: f32) {
    let m = ui.x.world.now;
    if w == h {
        face(ui, w / 2.0, h / 2.0, w / 2.0 - 16.0, m, true);
    } else {
        face(ui, h / 2.0, h / 2.0, h / 2.0 - 16.0, m, true);
        let x = h + 6.0;
        ui.text(
            &format!("{:02}:{:02}", m.hour, m.minute),
            x,
            74.0,
            font(48.0),
        );
        let date = format!(
            "{} {} {}",
            DAYS[m.weekday()],
            m.day,
            MONTHS[m.month as usize - 1]
        );
        ui.text(&date, x + 2.0, 112.0, font(13.0).dim());
    }
}

pub fn header(ui: &mut Ui, t: &str) {
    ui.text(t, 16.0, 22.0, font(12.0).dim());
}

pub fn hint(ui: &mut Ui, w: f32, h: f32, lines: &[&str]) {
    let top = h / 2.0 - (lines.len() as f32 - 1.0) * 10.0 + 8.0;
    for (i, l) in lines.iter().enumerate() {
        ui.text(
            l,
            w / 2.0,
            top + i as f32 * 20.0,
            font(12.5).center().dim().max(w - 24.0),
        );
    }
}

fn zones(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let (columns, rows) = match size {
        Size::S => (1, 1),
        Size::M => (3, 1),
        Size::L => (3, 2),
    };
    let world = ui.x.world;
    let (cw, ch) = (w / columns as f32, h / rows as f32);
    for (i, (name, zone)) in world.zones.iter().take(columns * rows).enumerate() {
        let (x, y) = (
            (i % columns) as f32 * cw + cw / 2.0,
            (i / columns) as f32 * ch,
        );
        let r = if size == Size::S { 46.0 } else { 40.0 };
        let Some(z) = zone else {
            ui.text("Fuseau inconnu", x, y + ch / 2.0, font(12.0).center().dim());
            continue;
        };
        let m = z.now();
        face(ui, x, y + 16.0 + r, r, m, false);
        ui.text(
            name,
            x,
            y + 2.0 * r + 30.0,
            font(13.0).bold().center().max(cw - 8.0),
        );
        let gap = m.days() - world.now.days();
        let day = match gap {
            0 => "aujourd'hui",
            1 => "demain",
            _ => "hier",
        };
        let t = format!("{:02}:{:02}, {day}", m.hour, m.minute);
        ui.text(&t, x, y + 2.0 * r + 48.0, font(11.5).center().dim());
    }
}

fn countdown(ui: &mut Ui, size: Size, w: f32, h: f32) {
    header(ui, "Compte à rebours");
    let today = ui.x.world.now.days();
    let mut all: Vec<_> =
        ui.x.settings
            .countdowns
            .iter()
            .filter(|c| c.day >= today)
            .collect();
    all.sort_by_key(|c| c.day);
    if all.is_empty() {
        hint(
            ui,
            w,
            h,
            &["Dans la recherche, tape :", "rebours Vacances 12/07"],
        );
        return;
    }
    let left = |d: i64| match d - today {
        0 => "aujourd'hui".to_owned(),
        1 => "1 jour".to_owned(),
        n => format!("{n} jours"),
    };
    let lines = match size {
        Size::S => 0,
        Size::M => 3,
        Size::L => 8,
    };
    if lines == 0 {
        let c = all[0];
        let n = c.day - today;
        ui.text(&n.to_string(), 18.0, 80.0, font(52.0));
        ui.text(
            if n > 1 { "jours" } else { "jour" },
            18.0,
            115.0,
            font(13.0).dim(),
        );
        ui.text(&c.name, 18.0, 138.0, font(14.0).bold().max(w - 34.0));
        return;
    }
    for (i, c) in all.iter().take(lines).enumerate() {
        let y = 60.0 + i as f32 * 36.0;
        ui.text(&c.name, 18.0, y, font(15.0).max(w - 150.0));
        let a = ui.x.theme.accent;
        ui.text(&left(c.day), w - 18.0, y, font(15.0).bold().right().ink(a));
    }
}

fn weather(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let s = ui.x.settings;
    let (Some(city), Some(f)) = (&s.city, &ui.x.world.forecast) else {
        header(ui, "Météo");
        let lines: &[&str] = match (&s.city, s.online) {
            (_, false) => &["Accès à la météo", "coupé dans les réglages"],
            (None, _) => {
                ui.weather(Sky::Partly, false, w / 2.0 - 22.0, h / 2.0 - 40.0, 44.0);
                let wide = (w - 32.0).min(200.0);
                let x = (w - wide) / 2.0;
                ui.button(
                    "Choisir ma ville",
                    x,
                    h - 50.0,
                    wide,
                    true,
                    Act::Show(View::City),
                );
                return;
            }
            _ => &["Météo indisponible", "Nouvel essai plus tard"],
        };
        hint(ui, w, h, lines);
        return;
    };
    let night = !(7..21).contains(&ui.x.world.now.hour);
    let (kind, words) = sky(f.code);
    // Un clic sur le nom change de ville ; le reste du widget sert à le déplacer.
    let hot = ui.zone(8.0, 9.0, w - 60.0, 26.0, Act::Show(View::City));
    let look = font(12.0).max(w - 78.0);
    let look = if hot { look } else { look.dim() };
    let wide = ui.text(&city.name, 16.0, 22.0, look);
    ui.glyph(
        Glyph::Pin,
        25.0 + wide,
        22.0,
        12.0,
        if hot { 1.0 } else { 0.45 },
    );
    ui.weather(kind, night, w - 44.0, 12.0, 28.0);
    ui.text(&format!("{}°", f.now), 15.0, 72.0, font(48.0));
    if size == Size::S {
        ui.text(words, 16.0, 118.0, font(13.0).bold().max(w - 30.0));
        if let Some((_, _, a, b)) = f.days.first() {
            ui.text(
                &format!("Demain {a}° / {b}°"),
                16.0,
                140.0,
                font(12.0).dim(),
            );
        }
        return;
    }
    ui.text(words, 100.0, 80.0, font(13.0).bold());
    for (i, (hour, t)) in f.hours.iter().enumerate() {
        let x = 34.0 + i as f32 * 71.0;
        ui.text(&format!("{hour} h"), x, 121.0, font(11.5).center().dim());
        ui.text(&format!("{t}°"), x, 142.0, font(14.0).bold().center());
    }
    if size == Size::L {
        let ink = ui.ink;
        for (i, (day, k, a, b)) in f.days.iter().enumerate() {
            let y = 196.0 + i as f32 * 44.0;
            ui.fill(16.0, y - 22.0, w - 32.0, 1.0, 0.0, ink, 0.09);
            ui.text(DAYS[*day], 16.0, y, font(13.0));
            ui.weather(*k, false, 164.0, y - 11.0, 22.0);
            ui.text(&format!("{a}°"), w - 66.0, y, font(13.0).right().dim());
            ui.text(&format!("{b}°"), w - 16.0, y, font(13.0).bold().right());
        }
    }
}

fn calendar(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let now = ui.x.world.now;
    let accent = ui.x.theme.accent;
    let x = ui.x;
    let events: Vec<_> = x
        .world
        .events
        .iter()
        .filter(|e| e.start.days() >= now.days() && (e.all_day || e.start >= now))
        .collect();
    let line = |ui: &mut Ui, e: &core_portable::ics::Event, x: f32, y: f32, w: f32| {
        ui.fill(x, y - 13.0, 2.0, 28.0, 1.0, accent, 1.0);
        ui.text(&e.title, x + 11.0, y - 6.0, font(13.0).bold().max(w - 12.0));
        let d = e.start;
        let day = match d.days() - now.days() {
            0 => "Aujourd'hui".to_owned(),
            1 => "Demain".to_owned(),
            _ => format!("{} {}", d.day, MONTHS[d.month as usize - 1]),
        };
        let t = if e.all_day {
            day
        } else {
            format!("{day}, {:02}:{:02}", d.hour, d.minute)
        };
        ui.text(&t, x + 11.0, y + 9.0, font(11.5).dim().max(w - 12.0));
    };
    ui.text(DAYS[now.weekday()], 16.0, 22.0, font(12.0).dim());
    ui.text(&now.day.to_string(), 15.0, 62.0, font(48.0));
    if size == Size::S {
        match events.first() {
            Some(e) => line(ui, e, 18.0, 125.0, w - 34.0),
            None => {
                let m = format!("{} {}", MONTHS[now.month as usize - 1], now.year);
                ui.text(&m, 16.0, 104.0, font(13.0).bold());
                ui.text("Aucun événement", 16.0, 140.0, font(12.0).dim());
            }
        }
        return;
    }
    if size == Size::M {
        ui.text(
            MONTHS[now.month as usize - 1],
            16.0,
            104.0,
            font(13.0).bold(),
        );
        month(ui, now, (130.0, 14.0, w - 146.0, h - 26.0));
        return;
    }
    ui.text(MONTHS[now.month as usize - 1], 92.0, 62.0, font(18.0));
    month(ui, now, (14.0, 92.0, w - 28.0, 168.0));
    if events.is_empty() {
        ui.text("Aucun événement à venir", 18.0, 300.0, font(13.0).dim());
    }
    for (i, e) in events.iter().take(2).enumerate() {
        line(ui, e, 18.0 + i as f32 * 164.0, 300.0, 150.0);
    }
}

fn month(ui: &mut Ui, now: Moment, (x, y, w, h): (f32, f32, f32, f32)) {
    let first = Moment::date(now.year, now.month, 1).weekday();
    let days = now.month_length() as usize;
    let rows = (first + days).div_ceil(7);
    let (cw, ch) = (w / 7.0, h / (rows + 1) as f32);
    for (i, d) in DAYS.iter().enumerate() {
        let t: String = d.chars().take(1).collect::<String>().to_uppercase();
        ui.text(
            &t,
            x + (i as f32 + 0.5) * cw,
            y + ch / 2.0,
            font(11.0).center().dim(),
        );
    }
    let accent = ui.x.theme.accent;
    for d in 1..=days {
        let at = first + d - 1;
        let (cx, cy) = (
            x + ((at % 7) as f32 + 0.5) * cw,
            y + ((at / 7) as f32 + 1.5) * ch,
        );
        let mut f = font(12.5).center();
        if d == now.day as usize {
            let r = (ch * 0.5).min(cw * 0.48).min(12.0);
            ui.fill(cx - r, cy - r, r * 2.0, r * 2.0, 5.0, accent, 1.0);
            f = f.bold().ink(ui.x.theme.on);
        }
        ui.text(&d.to_string(), cx, cy, f);
    }
}

fn reminders(ui: &mut Ui, size: Size, w: f32, h: f32) {
    header(ui, "Rappels");
    let s = ui.x.settings;
    let now = ui.x.world.now;
    let mut all: Vec<(usize, _)> = s
        .reminders
        .iter()
        .enumerate()
        .filter(|r| !r.1.done)
        .collect();
    all.sort_by_key(|r| r.1.at.unwrap_or(i64::MAX));
    let left = all.len();
    if left == 0 {
        hint(
            ui,
            w,
            h,
            &["Dans la recherche, tape :", "rappel pain 18h30"],
        );
        return;
    }
    let a = ui.x.theme.accent;
    ui.text(&left.to_string(), w - 16.0, 22.0, font(12.0).bold().right());
    let lines = if size == Size::L { 8 } else { 3 };
    for (row, (i, r)) in all.into_iter().take(lines).enumerate() {
        let y = 62.0 + row as f32 * 36.0;
        let hot = ui.zone(
            12.0,
            y - 16.0,
            w - 24.0,
            32.0,
            edit(move |s| {
                if let Some(r) = s.reminders.get_mut(i) {
                    r.done = true;
                }
            }),
        );
        let c = ui.point(27.0, y);
        let k = ui.k;
        let ring = Shape::new().ring(c, 7.0 * k, 7.0 * k, 0.0, 1.2 * k);
        ui.c.ink(&ring, color(ui.ink, 0.45));
        if hot {
            ui.glyph_in(Glyph::Check, 27.0, y, 12.0, color(a, 1.0));
        }
        let when =
            r.at.map(Moment::from_minutes)
                .map(|m| match m.days() - now.days() {
                    0 => format!("{:02}:{:02}", m.hour, m.minute),
                    1 => format!("demain {:02}:{:02}", m.hour, m.minute),
                    _ => format!("{}/{}", m.day, m.month),
                });
        let mut room = w - 58.0;
        if let Some(t) = when.filter(|_| size != Size::S) {
            room -= ui.text(&t, w - 18.0, y, font(12.0).right().dim()) + 8.0;
        }
        ui.text(&r.text, 43.0, y, font(13.0).max(room));
    }
}

fn focus(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let world = ui.x.world;
    let total = ui.x.settings.focus_minutes as f32 * 60.0;
    let left = world.focus_left().map_or(total, |d| d.as_secs_f32().ceil());
    let running = matches!(world.focus, Some(Timer::Running(_)));
    let r = if size == Size::L { 118.0 } else { 62.0 };
    let (cx, cy) = (if size == Size::M { h / 2.0 } else { w / 2.0 }, h / 2.0);
    let k = ui.k;
    let c = ui.point(cx, cy);
    ui.c.ink(
        &Shape::new().ring(c, r * k, r * k, 0.0, 1.5 * k),
        color(ui.ink, 0.16),
    );
    let part = (left / total.max(left)).clamp(0.0, 1.0);
    let (ink, accent) = (ui.ink, ui.x.theme.accent);
    if part > 0.0 {
        let end = part * TAU * 0.9999;
        let arc = Shape::new().arc(c, r * k, 0.0, end, 2.0 * k);
        ui.c.ink(&arc, color(ink, 0.95));
        // Repère de l'instant présent.
        let head = (c.0 + end.sin() * r * k, c.1 - end.cos() * r * k);
        ui.c.ink(&Shape::new().circle(head, 3.5 * k), color(accent, 1.0));
    }
    let t = format!("{}:{:02}", left as u32 / 60, left as u32 % 60);
    ui.text(&t, cx, cy - r * 0.12, font(r * 0.52).center());
    let glyph = if running { Glyph::Pause } else { Glyph::Play };
    ui.round(glyph, cx, cy + r * 0.46, 28.0, Act::Focus);
    // Quatre pas pour régler n'importe quelle durée, même pendant le décompte.
    let steps = [("−5", -5), ("−1", -1), ("+1", 1), ("+5", 5)];
    if size != Size::M {
        let places = [
            (22.0, h - 20.0),
            (22.0, 20.0),
            (w - 22.0, 20.0),
            (w - 22.0, h - 20.0),
        ];
        for ((label, n), (x, y)) in steps.into_iter().zip(places) {
            let hot = ui.zone(x - 17.0, y - 14.0, 34.0, 28.0, Act::FocusAdd(n));
            if hot {
                ui.fill(x - 17.0, y - 14.0, 34.0, 28.0, 7.0, ink, 0.12);
            }
            ui.text(label, x, y, font(13.0).bold().center());
        }
    }
    if size == Size::M {
        let x = h + 12.0;
        let word = match world.focus {
            Some(Timer::Running(_)) => "En cours",
            Some(Timer::Paused(_)) => "En pause",
            None => "Prêt",
        };
        ui.text("Minuteur", x, 26.0, font(15.0).bold());
        ui.text(word, x, 46.0, font(12.0).dim());
        let each = (w - x - 16.0 - 18.0) / 4.0;
        for (i, (label, n)) in steps.into_iter().enumerate() {
            let x = x + i as f32 * (each + 6.0);
            ui.button(label, x, 108.0, each, false, Act::FocusAdd(n));
        }
        let all = [("15", 15u32), ("25", 25), ("50", 50)];
        let all = all.map(|(t, m)| {
            let on = ui.x.settings.focus_minutes == m;
            (t, on, edit(move |s| s.focus_minutes = m))
        });
        if world.focus.is_none() {
            ui.choices(x, 64.0, w - x - 16.0, all.into());
        } else {
            ui.button("Recommencer", x, 64.0, w - x - 16.0, false, Act::FocusReset);
        }
    }
}

pub fn bytes(v: u64) -> String {
    let g = v as f64 / 1_073_741_824.0;
    if g >= 1000.0 {
        format!("{:.1} To", g / 1024.0).replace('.', ",")
    } else if g < 100.0 {
        format!("{g:.1} Go").replace('.', ",")
    } else {
        format!("{g:.0} Go")
    }
}

fn system(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let l = ui.x.world.load;
    let accent = ui.x.theme.accent;
    let part = |(a, b): (u64, u64)| if b == 0 { 0.0 } else { a as f32 / b as f32 };
    let percent = |v: f32| format!("{:.0} %", v * 100.0);
    let mut lines: Vec<(&str, f32, String)> = vec![
        ("Processeur", l.cpu, percent(l.cpu)),
        ("Mémoire", part(l.memory), percent(part(l.memory))),
        ("Disque", part(l.disk), percent(part(l.disk))),
    ];
    if size != Size::S {
        lines[1].2 = format!("{} sur {}", bytes(l.memory.0), bytes(l.memory.1));
        lines[2].2 = format!("{} libres", bytes(l.disk.1 - l.disk.0));
    }
    let step = if size == Size::L { 50.0 } else { 45.0 };
    for (i, (name, v, t)) in lines.into_iter().enumerate() {
        let y = 28.0 + i as f32 * step;
        ui.text(name, 16.0, y, font(12.5).alpha(0.75));
        ui.text(&t, w - 16.0, y, font(13.0).bold().right());
        // La couleur ne sert qu'à signaler une charge élevée.
        let ink = if v > 0.85 { accent } else { ui.ink };
        ui.progress(16.0, y + 14.0, w - 32.0, v, ink);
    }
    if size == Size::L {
        let mega = l.network * 8.0 / 1_000_000.0;
        ui.text("Réseau", 16.0, 186.0, font(12.5).alpha(0.75));
        let t = format!("{mega:.1} Mbit/s").replace('.', ",");
        ui.text(&t, w - 16.0, 186.0, font(13.0).bold().right());
        let history = &ui.x.world.history;
        let (left, top, wide, tall) = (18.0, 208.0, w - 36.0, h - 230.0);
        if history.len() > 1 {
            let mut line: Vec<_> = history
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    ui.point(
                        left + wide * i as f32 / (history.len() - 1) as f32,
                        top + tall * (1.0 - v),
                    )
                })
                .collect();
            let edge = Shape::new().stroke(&line, 1.3 * ui.k);
            line.extend([
                ui.point(left + wide, top + tall),
                ui.point(left, top + tall),
            ]);
            ui.c.ink(&Shape::new().polygon(line), color(ui.ink, 0.06));
            ui.c.ink(&edge, color(ui.ink, 0.9));
        }
        ui.text("Processeur", 16.0, h - 12.0, font(11.0).dim());
    }
}

fn battery(ui: &mut Ui, w: f32, h: f32) {
    header(ui, "Batteries");
    let Some((level, charging)) = ui.x.world.battery else {
        hint(ui, w, h, &["Ce PC est branché", "au secteur"]);
        return;
    };
    let (k, c) = (ui.k, ui.point(w / 2.0, h / 2.0 + 8.0));
    let part = f32::from(level) / 100.0;
    let ink = if level <= 20 {
        ui.x.theme.accent
    } else {
        ui.ink
    };
    ui.c.ink(
        &Shape::new().ring(c, 46.0 * k, 46.0 * k, 0.0, 1.5 * k),
        color(ui.ink, 0.16),
    );
    let arc = Shape::new().arc(c, 46.0 * k, 0.0, part * TAU * 0.9999, 2.0 * k);
    ui.c.ink(&arc, color(ink, 1.0));
    ui.text(
        &format!("{level} %"),
        w / 2.0,
        h / 2.0 + 2.0,
        font(18.0).bold().center(),
    );
    let t = if charging { "En charge" } else { "Ce PC" };
    ui.text(t, w / 2.0, h / 2.0 + 22.0, font(11.0).center().dim());
}

fn playing(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let Some(t) = ui.x.world.track.clone() else {
        header(ui, "Lecture en cours");
        ui.glyph(Glyph::Music, w - 30.0, 28.0, 22.0, 0.5);
        hint(ui, w, h, &["Aucune musique"]);
        return;
    };
    let done = if t.length > 1.0 {
        (t.position() / t.length) as f32
    } else {
        0.0
    };
    match size {
        Size::S => {
            ui.cover(16.0, 16.0, 62.0);
            ui.text(&t.title, 16.0, 98.0, font(13.0).bold().max(w - 30.0));
            // Peu de place : le temps prend la ligne de l'artiste.
            ui.text(
                &island::clock(&t),
                16.0,
                116.0,
                font(12.0).dim().max(w - 30.0),
            );
            ui.transport(w / 2.0, 142.0, t.playing);
        }
        Size::M => {
            let wide = ui.cover_width(76.0, 135.0);
            ui.cover_in(16.0, 16.0, wide, 76.0);
            let (left, room) = (32.0 + wide, w - 48.0 - wide);
            ui.text(&t.title, left, 44.0, font(15.0).bold().max(room));
            ui.text(&t.artist, left, 65.0, font(12.5).dim().max(room));
            line(ui, (16.0, 120.0, 196.0), done);
            ui.text(&island::clock(&t), 16.0, 142.0, font(11.5).dim());
            ui.transport(w - 76.0, 124.0, t.playing);
        }
        Size::L => {
            let wide = ui.cover_width(168.0, w - 40.0);
            ui.cover_in((w - wide) / 2.0, 20.0, wide, 168.0);
            ui.text(
                &t.title,
                w / 2.0,
                212.0,
                font(16.0).bold().center().max(w - 40.0),
            );
            ui.text(
                &t.artist,
                w / 2.0,
                236.0,
                font(12.5).center().dim().max(w - 40.0),
            );
            line(ui, (24.0, 268.0, w - 48.0), done);
            ui.text(
                &island::clock(&t),
                w / 2.0,
                286.0,
                font(11.5).center().dim(),
            );
            ui.transport(w / 2.0, 316.0, t.playing);
        }
    }
}

fn photo(ui: &mut Ui, w: f32, h: f32) {
    let r = ui.rect(0.0, 0.0, w, h);
    ui.zone(0.0, 0.0, w, h, Act::PickPhotos);
    let Some(m) = &ui.x.world.photo else {
        header(ui, "Photos");
        hint(ui, w, h, &["Clique pour choisir", "un dossier d'images"]);
        return;
    };
    // Remplit le cadre sans déformer.
    let s = (m.w as f32 / r.w).min(m.h as f32 / r.h);
    let (ox, oy) = ((m.w as f32 - r.w * s) / 2.0, (m.h as f32 - r.h * s) / 2.0);
    ui.c.fill(r, RADIUS * ui.k, |x, y| {
        let edge = s.ceil() / 2.0;
        let u = ((x as f32 + 0.5 - r.x) * s + ox - 0.5).clamp(edge, m.w as f32 - 1.0 - edge);
        let v = ((y as f32 + 0.5 - r.y) * s + oy - 0.5).clamp(edge, m.h as f32 - 1.0 - edge);
        m.soft(u, v, s)
    });
    ui.c.rim(r, RADIUS * ui.k, ui.k, [255; 3], |_, _| 0.12);
}

/// Ce qui peut partir, puis un bouton en deux temps : mesurer, nettoyer, confirmer.
fn cleaner(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let on = ui.x.settings.clean;
    let c = &ui.x.world.cleaner;
    let (stage, sizes) = (c.stage, c.sizes);
    let known = !matches!(stage, Stage::Idle | Stage::Measuring);
    let total = size_text(c.total(&on));
    header(ui, "Nettoyage");
    let left = if size == Size::M { 150.0 } else { w - 32.0 };
    let (big, note) = match stage {
        Stage::Idle => ("PC".to_string(), "Rien ne part sans toi".to_string()),
        Stage::Measuring => ("…".into(), "Je cherche".into()),
        Stage::Ready => (total.clone(), "à libérer".into()),
        Stage::Asking => (total.clone(), "à supprimer, c'est définitif".into()),
        Stage::Cleaning => ("…".into(), "Je nettoie".into()),
        Stage::Done(r) => (size_text(r.bytes), "libérés".into()),
    };
    if stage == Stage::Idle {
        ui.glyph(Glyph::Broom, 36.0, 66.0, 40.0, 0.9);
    } else {
        ui.text(&big, 15.0, 62.0, font(32.0).max(left));
    }
    ui.text(&note, 16.0, 96.0, font(12.0).dim().max(left));
    let y = if size == Size::L { h - 50.0 } else { h - 48.0 };
    match stage {
        Stage::Idle => {
            ui.button("Analyser", 16.0, y, left, true, Act::Clean(Clean::Measure));
        }
        Stage::Ready => {
            let act = Act::Clean(Clean::Ask);
            ui.button("Nettoyer", 16.0, y, left, true, act);
        }
        Stage::Asking => {
            let half = (left - 8.0) / 2.0;
            ui.button("Oui", 16.0, y, half, true, Act::Clean(Clean::Go));
            let x = 24.0 + half;
            ui.button("Non", x, y, half, false, Act::Clean(Clean::Cancel));
        }
        Stage::Done(_) => {
            let act = Act::Clean(Clean::Measure);
            ui.button("Refaire", 16.0, y, left, false, act);
        }
        Stage::Measuring | Stage::Cleaning => {}
    }
    if size == Size::S {
        return;
    }
    // Chaque ligne se coche d'un clic ; la corbeille est décochée au départ.
    let busy = matches!(stage, Stage::Asking | Stage::Cleaning);
    let (x, top, step) = if size == Size::M {
        (182.0, 22.0, 22.0)
    } else {
        (16.0, 134.0, 26.0)
    };
    let (ink, accent) = (ui.ink, ui.x.theme.accent);
    for (i, (name, about)) in GROUPS.into_iter().enumerate() {
        let y = top + i as f32 * step;
        if !busy {
            let act = edit(move |s| s.clean[i] = !s.clean[i]);
            if ui.zone(x - 6.0, y - step / 2.0, w - x - 6.0, step, act) {
                ui.fill(x - 6.0, y - step / 2.0, w - x - 6.0, step, 5.0, ink, 0.06);
            }
        }
        let tint = if i == BIN { accent } else { ink };
        ui.fill(
            x,
            y - 5.0,
            10.0,
            10.0,
            3.0,
            tint,
            if on[i] { 0.92 } else { 0.32 },
        );
        let alpha = if on[i] { 0.9 } else { 0.5 };
        let room = w - x - 82.0;
        let used = ui.text(name, x + 18.0, y, font(12.0).alpha(alpha).max(room));
        if size == Size::L {
            let f = font(11.0).alpha(0.42).max(w - x - used - 100.0);
            ui.text(about, x + 26.0 + used, y, f);
        }
        if known && !matches!(stage, Stage::Done(_)) {
            let f = font(12.0).alpha(alpha).right();
            ui.text(&size_text(sizes[i]), w - 16.0, y, f);
        }
    }
    let open = &ui.x.world.cleaner.open;
    if known && !open.is_empty() {
        let start = if size == Size::M {
            "Ouverts"
        } else {
            "Laissés, car ouverts"
        };
        let list = format!("{start} : {}", open.join(", "));
        let (x, y) = if size == Size::M {
            (182.0, h - 14.0)
        } else {
            (16.0, h - 62.0)
        };
        ui.text(&list, x, y, font(11.0).alpha(0.5).max(w - x - 14.0));
    }
}
