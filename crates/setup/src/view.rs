//! Fenêtre de l'installateur : une page, deux boutons.

use crate::steps::{self, Options, Outcome, Places, VERSION};
use core_portable::paint::{Canvas, Image, Rect, color};
use core_portable::theme::{Rgb, mix};
use core_portable::vector::Shape;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;
use sys_windows::popup::{Input, Key, Layer, Popup};
use sys_windows::window::{Event, Surface, pump, wait_frame};
use sys_windows::{screen, text};

const SIZE: (f32, f32) = (460.0, 392.0);
/// Marge transparente pour l'ombre.
const EDGE: f32 = 28.0;
const LEFT: f32 = 36.0;
const INK: Rgb = [236, 238, 242];
const TOP: Rgb = [40, 43, 51];
const BOTTOM: Rgb = [27, 29, 35];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Go,
    Close,
    Startup,
    Desktop,
    Erase,
}

enum Page {
    Ask,
    Working(Receiver<Outcome>, Instant),
    Done,
    Failed(String),
}

struct View {
    places: Places,
    remove: bool,
    update: bool,
    options: Options,
    erase: bool,
    page: Page,
    k: f32,
    zones: Vec<(Rect, Act)>,
    pointer: Option<(f32, f32)>,
    pressed: Option<Act>,
    logo: Image,
}

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

/// Montre la fenêtre jusqu'à sa fermeture.
pub fn run(places: Places, remove: bool) -> Fallible<()> {
    screen::use_real_pixels();
    let screen = screen::primary();
    let mut v = View::new(places, remove, screen.scale);
    let popup = Popup::new(Layer::Window)?;
    let mut surface = v.surface()?;
    let w = screen.work;
    let mut at = (
        (w[0] + w[2] - surface.w as i32) / 2,
        (w[1] + w[3] - surface.h as i32) / 2,
    );
    let mut grab: Option<(i32, i32)> = None;
    let mut dirty = true;
    loop {
        let working = matches!(v.page, Page::Working(..));
        if dirty || working {
            v.draw(&mut surface);
            popup.present(&surface, at, 1.0);
            dirty = false;
        }
        if working {
            wait_frame();
            v.check();
            dirty = true;
        }
        let Some(events) = pump(!working) else {
            return Ok(());
        };
        for e in events {
            let Event::Popup(id, input) = e else { continue };
            if id != popup.id() {
                continue;
            }
            dirty = true;
            let act = match input {
                Input::Move(x, y) => {
                    v.pointer = Some(((x - at.0) as f32, (y - at.1) as f32));
                    if let Some((gx, gy)) = grab {
                        at = (x - gx, y - gy);
                    }
                    None
                }
                Input::Leave => {
                    v.pointer = None;
                    None
                }
                Input::Press(x, y) => {
                    v.pointer = Some(((x - at.0) as f32, (y - at.1) as f32));
                    v.pressed = v.hover();
                    grab = v.pressed.is_none().then_some((x - at.0, y - at.1));
                    None
                }
                Input::Release(..) => {
                    grab = None;
                    v.pressed.take().filter(|a| v.hover() == Some(*a))
                }
                Input::Key(Key::Enter) => Some(match v.page {
                    Page::Ask => Act::Go,
                    _ => Act::Close,
                }),
                Input::Key(Key::Escape) => Some(Act::Close),
                _ => None,
            };
            if act.is_some_and(|a| v.act(a)) {
                return Ok(());
            }
        }
    }
}

/// Images de contrôle : fichier, puis `retrait`, `fini` ou `erreur`.
#[cfg(feature = "snapshot")]
pub fn snapshot(places: &Places, args: &[String]) -> Fallible<()> {
    let has = |n: &str| args.iter().any(|a| a == n);
    let same = Places {
        programs: places.programs.clone(),
        data: places.data.clone(),
    };
    let mut v = View::new(same, has("retrait"), 2.0);
    if has("fini") {
        v.page = Page::Done;
    } else if has("erreur") {
        v.page = Page::Failed("Lucarne est encore ouvert. Ferme-le, puis recommence.".into());
    } else if has("travail") {
        let (_, r) = channel();
        v.page = Page::Working(r, Instant::now() - std::time::Duration::from_millis(500));
    }
    let _com = sys_windows::apps::Com::new()?;
    let mut s = v.surface()?;
    v.draw(&mut s);
    let mut image = Image::new(s.w, s.h);
    for (o, p) in image.px.iter_mut().zip(s.pixels()) {
        *o = core_portable::paint::over(0xFF6A_7280, *p);
    }
    let path = args.first().ok_or("fichier manquant")?;
    sys_windows::wic::save_png(std::path::Path::new(path), &image)?;
    Ok(())
}

impl View {
    fn new(places: Places, remove: bool, k: f32) -> Self {
        Self {
            options: Options::current(&places),
            update: places.installed(),
            places,
            remove,
            erase: false,
            page: Page::Ask,
            k,
            zones: vec![],
            pointer: None,
            pressed: None,
            logo: core_portable::art::logo((60.0 * k).round() as usize),
        }
    }

    fn surface(&self) -> sys_windows::Result<Surface> {
        let side = |v: f32| ((v + 2.0 * EDGE) * self.k).round() as usize;
        Surface::new(side(SIZE.0), side(SIZE.1))
    }

    fn hover(&self) -> Option<Act> {
        let (x, y) = self.pointer?;
        let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        self.zones.iter().find(|z| inside(&z.0)).map(|z| z.1)
    }

    /// Rend `true` pour fermer la fenêtre.
    fn act(&mut self, a: Act) -> bool {
        // Interrompre une copie laisserait une installation incomplète.
        if matches!(self.page, Page::Working(..)) {
            return false;
        }
        match a {
            Act::Close => return true,
            Act::Startup => self.options.startup ^= true,
            Act::Desktop => self.options.desktop ^= true,
            Act::Erase => self.erase ^= true,
            Act::Go => self.start(),
        }
        false
    }

    fn start(&mut self) {
        let (send, receive) = channel();
        let places = Places {
            programs: self.places.programs.clone(),
            data: self.places.data.clone(),
        };
        let (remove, erase, options) = (self.remove, self.erase, self.options);
        std::thread::spawn(move || {
            let done = if remove {
                steps::uninstall(&places, erase)
            } else {
                steps::install(&places, options).inspect(|()| steps::launch(&places))
            };
            // La fenêtre attend toujours cette réponse.
            let _ = send.send(done);
        });
        self.page = Page::Working(receive, Instant::now());
    }

    fn check(&mut self) {
        let Page::Working(answer, _) = &self.page else {
            return;
        };
        self.page = match answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(())) => Page::Done,
            Ok(Err(e)) => Page::Failed(e),
            Err(TryRecvError::Disconnected) => Page::Failed("L'opération s'est arrêtée.".into()),
        };
    }

    fn draw(&mut self, s: &mut Surface) {
        let (w, h) = (s.w, s.h);
        let px = s.pixels();
        px.fill(0);
        let hover = self.hover();
        let mut p = Pen {
            c: Canvas { w, h, px },
            k: self.k,
            hover,
            zones: vec![],
        };
        p.window();
        let logo = &self.logo;
        let k = self.k;
        p.c.image(logo, (EDGE + LEFT) * k, (EDGE + 34.0) * k, 60.0 * k, 255);
        p.text("Lucarne", LEFT + 78.0, 32.0, 27.0, true, 1.0);
        let version = format!("Version {VERSION}");
        p.text(&version, LEFT + 78.0, 69.0, 13.0, false, 0.6);
        let (title, body) = self.words();
        p.text(title, LEFT, 126.0, 18.0, true, 1.0);
        for (i, line) in wrap(&body, 56).iter().enumerate() {
            p.text(line, LEFT, 156.0 + i as f32 * 21.0, 14.0, false, 0.72);
        }
        match &self.page {
            Page::Ask if self.remove => {
                p.check(222.0, "Effacer aussi mes réglages", self.erase, Act::Erase);
                p.button(0, "Désinstaller", Act::Go);
                p.button(1, "Annuler", Act::Close);
            }
            Page::Ask => {
                let o = self.options;
                p.check(
                    214.0,
                    "Lancer Lucarne avec Windows",
                    o.startup,
                    Act::Startup,
                );
                p.check(
                    250.0,
                    "Mettre un raccourci sur le bureau",
                    o.desktop,
                    Act::Desktop,
                );
                let go = if self.update {
                    "Mettre à jour"
                } else {
                    "Installer"
                };
                p.button(0, go, Act::Go);
                p.button(1, "Annuler", Act::Close);
            }
            Page::Working(_, since) => p.progress(since.elapsed().as_secs_f32()),
            Page::Done => p.button(0, "Terminer", Act::Close),
            Page::Failed(_) => {
                p.button(0, "Réessayer", Act::Go);
                p.button(1, "Fermer", Act::Close);
            }
        }
        self.zones = p.zones;
    }

    fn words(&self) -> (&'static str, String) {
        match &self.page {
            Page::Ask if self.remove => (
                "Désinstaller Lucarne ?",
                "La barre des tâches de Windows revient d'abord, puis Lucarne est retiré.".into(),
            ),
            Page::Ask if self.update => (
                "Mettre Lucarne à jour",
                "Tes réglages, tes widgets et tes épingles sont gardés.".into(),
            ),
            Page::Ask => (
                "Installer Lucarne",
                "Dock, barre du haut, île musicale et widgets. Sans droits administrateur.".into(),
            ),
            Page::Working(..) if self.remove => ("Désinstallation…", "Un instant.".into()),
            Page::Working(..) => ("Installation…", "Un instant.".into()),
            Page::Done if self.remove => (
                "Lucarne est retiré",
                "Windows est revenu comme avant.".into(),
            ),
            Page::Done => (
                "Lucarne est installé",
                "Il est déjà ouvert. Tu le retrouveras dans le menu Démarrer, et tu peux le \
                 retirer depuis Paramètres > Applications."
                    .into(),
            ),
            Page::Failed(e) => ("Ça n'a pas marché", e.clone()),
        }
    }
}

/// Coupe un texte en lignes d'au plus `max` caractères, entre deux mots.
fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("jamais vide");
        if line.is_empty() {
            line.push_str(word);
        } else if line.chars().count() + 1 + word.chars().count() <= max {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

struct Pen<'a> {
    c: Canvas<'a>,
    k: f32,
    hover: Option<Act>,
    zones: Vec<(Rect, Act)>,
}

impl Pen<'_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let k = self.k;
        Rect {
            x: ((EDGE + x) * k).round(),
            y: ((EDGE + y) * k).round(),
            w: (w * k).round(),
            h: (h * k).round(),
        }
    }

    fn window(&mut self) {
        let (r, k) = (self.rect(0.0, 0.0, SIZE.0, SIZE.1), self.k);
        let down = Rect {
            y: r.y + 6.0 * k,
            ..r
        };
        self.c.shadow(down, 18.0 * k, 21.0 * k, 0.42);
        self.c.fill(r, 18.0 * k, |_, y| {
            color(mix(TOP, BOTTOM, (y as f32 - r.y) / r.h), 1.0)
        });
        self.c
            .rim(r, 18.0 * k, k.max(1.0), [255; 3], |_, v| 0.16 - 0.09 * v);
    }

    fn text(&mut self, t: &str, x: f32, y: f32, px: f32, bold: bool, alpha: f32) {
        let m = text::mask(t, (px * self.k).round() as i32, bold);
        let r = self.rect(x, y, 0.0, 0.0);
        self.c.mask(&m, r.x as i32, r.y as i32, INK, alpha);
    }

    fn check(&mut self, y: f32, label: &str, on: bool, act: Act) {
        let k = self.k;
        let zone = self.rect(LEFT - 8.0, y - 6.0, SIZE.0 - 2.0 * LEFT + 16.0, 32.0);
        if self.hover == Some(act) {
            self.c.fill(zone, 9.0 * k, |_, _| color([255; 3], 0.05));
        }
        let b = self.rect(LEFT, y, 20.0, 20.0);
        let fill = if on {
            color(INK, 1.0)
        } else {
            color([255; 3], 0.08)
        };
        self.c.fill(b, 6.0 * k, |_, _| fill);
        if on {
            let at = |x: f32, y: f32| (b.x + x * k, b.y + y * k);
            let tick = [at(5.4, 10.4), at(8.7, 13.6), at(14.8, 6.8)];
            self.c
                .ink(&Shape::new().stroke(&tick, 1.9 * k), color(BOTTOM, 1.0));
        } else {
            self.c.rim(b, 6.0 * k, k.max(1.0), [255; 3], |_, _| 0.3);
        }
        self.text(label, LEFT + 32.0, y + 0.5, 14.0, false, 0.92);
        self.zones.push((zone, act));
    }

    /// `place` : 0 pour le bouton principal, à droite, puis 1 à sa gauche.
    fn button(&mut self, place: usize, label: &str, act: Act) {
        let k = self.k;
        let wide = 136.0;
        let x = SIZE.0 - LEFT - wide - place as f32 * (wide + 10.0);
        let r = self.rect(x, SIZE.1 - 72.0, wide, 38.0);
        let near = self.hover == Some(act);
        let (paper, ink) = match (place, near) {
            (0, true) => (color([255; 3], 1.0), BOTTOM),
            (0, false) => (color(INK, 0.94), BOTTOM),
            (_, true) => (color([255; 3], 0.14), INK),
            (_, false) => (color([255; 3], 0.08), INK),
        };
        self.c.fill(r, 11.0 * k, |_, _| paper);
        let m = text::mask(label, (14.0 * k).round() as i32, true);
        let at = (
            r.x + (r.w - m.w as f32) / 2.0,
            r.y + (r.h - m.h as f32) / 2.0,
        );
        self.c
            .mask(&m, at.0.round() as i32, at.1.round() as i32, ink, 1.0);
        self.zones.push((r, act));
    }

    /// Trait qui va et vient : la durée dépend de la fermeture de Lucarne.
    fn progress(&mut self, t: f32) {
        let k = self.k;
        let wide = SIZE.0 - 2.0 * LEFT;
        let r = self.rect(LEFT, 232.0, wide, 5.0);
        self.c.fill(r, 2.5 * k, |_, _| color([255; 3], 0.1));
        let x = LEFT + (wide - 120.0) * (0.5 - 0.5 * (t * 2.6).cos());
        let r = self.rect(x, 232.0, 120.0, 5.0);
        self.c.fill(r, 2.5 * k, |_, _| color(INK, 0.95));
    }
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn lignes() {
        assert_eq!(wrap("un deux trois", 7), ["un deux", "trois"]);
        assert_eq!(wrap("", 7), [""]);
        assert_eq!(wrap("interminable mot", 5), ["interminable", "mot"]);
    }
}
