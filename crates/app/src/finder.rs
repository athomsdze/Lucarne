//! Recherche universelle : applications, fichiers récents, calculs et phrases utiles.

use crate::draw::{self, Glass};
use crate::ui::{Act, Ctx, Panel, Ui, View, font};
use core_portable::calc;
use core_portable::catalog::Catalog;
use core_portable::command::{Command, parse};
use core_portable::date::{MONTHS, Moment};
use core_portable::glyphs::Glyph;
use core_portable::paint::{Image, color};
use core_portable::search::best;
use core_portable::weather::City;
use std::collections::HashMap;
use std::path::PathBuf;
use sys_windows::popup::{Input, Key, Layer};
use sys_windows::{Result, personal};

const WIDE: f32 = 680.0;
const TOP: f32 = 64.0;
const ROW: f32 = 46.0;
const ROWS: usize = 8;
const APPS: usize = 5;
const FILES: usize = 4;
const MAX_QUERY: usize = 90;

enum Icon {
    App(String),
    Glyph(Glyph),
}

struct Found {
    name: String,
    kind: String,
    icon: Icon,
    act: Act,
}

pub struct Finder {
    pub panel: Panel,
    /// Cherche des villes au lieu des applications.
    pub cities: bool,
    asked: String,
    /// La réponse pour `asked` est arrivée.
    answered: bool,
    query: String,
    files: Vec<(String, PathBuf)>,
    found: Vec<Found>,
    selected: usize,
    icons: HashMap<String, Image>,
}

/// Vues et actions du logiciel, trouvées par leur nom.
const PLACES: [(&str, &str, View); 4] = [
    ("meteo ville", "Choisir la ville de la météo", View::City),
    ("reglages", "Réglages de Lucarne", View::Options),
    ("applications", "Toutes les applications", View::Grid),
    ("controle", "Centre de contrôle", View::Control),
];

impl Finder {
    pub fn new(x: Ctx, cities: bool) -> Result<Self> {
        let k = x.sizes.k;
        let tall = TOP + ROWS as f32 * ROW + 16.0;
        let mut panel = Panel::new(Layer::Focus, (WIDE, tall), k, 18.0)?;
        let f = x.screen.full;
        let left = (f[0] + f[2]) / 2 - (WIDE * k / 2.0) as i32;
        panel.place(left, f[1] + (f[3] - f[1]) / 5);
        panel.frost(x, Glass::Panel);
        Ok(Self {
            panel,
            cities,
            asked: String::new(),
            answered: false,
            query: String::new(),
            files: if cities {
                vec![]
            } else {
                personal::recent_files()
            },
            found: vec![],
            selected: 0,
            icons: HashMap::new(),
        })
    }

    pub fn search(&mut self, catalog: &Catalog, now: Moment) {
        self.found.clear();
        self.selected = 0;
        self.panel.dirty = true;
        let q = self.query.trim();
        if q.is_empty() || self.cities {
            return;
        }
        if let Some(c) = parse(q, now) {
            let (name, kind, g) = describe(&c, now);
            self.found.push(Found {
                name,
                kind: kind.into(),
                icon: Icon::Glyph(g),
                act: Act::Command(c),
            });
        }
        if let Some(r) = calc::answer(q) {
            self.found.push(Found {
                name: r.clone(),
                kind: "Calcul".into(),
                icon: Icon::Glyph(Glyph::Plus),
                act: Act::Close,
            });
        }
        for id in best(q, catalog.iter(), APPS) {
            self.found.push(Found {
                name: catalog.name(id).unwrap_or(id).into(),
                kind: "Application".into(),
                icon: Icon::App(id.into()),
                act: Act::Open(id.into()),
            });
        }
        let names = self.files.iter().map(|f| (f.0.as_str(), f.0.as_str()));
        for name in best(q, names, FILES) {
            if let Some((_, path)) = self.files.iter().find(|f| f.0 == name) {
                self.found.push(Found {
                    name: name.into(),
                    kind: "Fichier récent".into(),
                    icon: Icon::Glyph(Glyph::Files),
                    act: Act::File(path.clone()),
                });
            }
        }
        let places = PLACES.iter().map(|p| (p.1, p.0));
        for name in best(q, places, 2) {
            if let Some(p) = PLACES.iter().find(|p| p.1 == name) {
                self.found.push(Found {
                    name: name.into(),
                    kind: "Lucarne".into(),
                    icon: Icon::Glyph(Glyph::Settings),
                    act: Act::Show(p.2),
                });
            }
        }
        self.found.truncate(ROWS);
    }

    /// Ville à demander, une seule fois par texte.
    pub fn city_wanted(&mut self) -> Option<String> {
        let q = self.query.trim();
        if !self.cities || q.chars().count() < 2 || q == self.asked {
            return None;
        }
        self.asked = q.to_owned();
        self.answered = false;
        Some(self.asked.clone())
    }

    /// Villes trouvées pour `query` ; ignorées si le texte a changé depuis.
    pub fn show_cities(&mut self, query: &str, all: Vec<(City, String)>) {
        if !self.cities || query != self.query.trim() {
            return;
        }
        self.selected = 0;
        self.answered = true;
        self.panel.dirty = true;
        self.found = all
            .into_iter()
            .map(|(city, place)| Found {
                name: city.name.clone(),
                kind: place,
                icon: Icon::Glyph(Glyph::Pin),
                act: Act::City(city),
            })
            .collect();
    }

    pub fn input(&mut self, catalog: &Catalog, now: Moment, input: Input) -> Option<Act> {
        let n = self.found.len();
        match input {
            Input::Blur => return Some(Act::Close),
            Input::Key(Key::Escape) if self.query.is_empty() => return Some(Act::Close),
            Input::Key(Key::Escape) => {
                self.query.clear();
                self.search(catalog, now);
            }
            Input::Key(Key::Backspace) => {
                self.query.pop();
                self.search(catalog, now);
            }
            Input::Char(c) if self.query.chars().count() < MAX_QUERY => {
                self.query.push(c);
                self.search(catalog, now);
            }
            Input::Key(Key::Down) if n > 0 => {
                self.selected = (self.selected + 1) % n;
                self.panel.dirty = true;
            }
            Input::Key(Key::Up) if n > 0 => {
                self.selected = (self.selected + n - 1) % n;
                self.panel.dirty = true;
            }
            Input::Key(Key::Enter) => return self.found.get(self.selected).map(|f| f.act.clone()),
            other => return self.panel.input(other),
        }
        None
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        if !self.panel.moving() {
            return;
        }
        if self.panel.dirty {
            for f in &self.found {
                if let Icon::App(id) = &f.icon
                    && !self.icons.contains_key(id)
                {
                    let side = (30.0 * x.sizes.k) as usize;
                    self.icons
                        .insert(id.clone(), draw::app_image(x.com, id, &f.name, side));
                }
            }
            let rows = self.found.len();
            let tall = match (rows, self.query.is_empty()) {
                (0, true) => TOP + 74.0,
                (0, false) => TOP + 46.0,
                (n, _) => TOP + n as f32 * ROW + 12.0,
            };
            let (query, found, icons, selected) =
                (&self.query, &self.found, &self.icons, self.selected);
            let q = self.query.trim();
            let empty = match (q.chars().count(), self.answered && q == self.asked) {
                _ if !self.cities => "Aucun résultat",
                (0 | 1, _) => "Encore une lettre",
                (_, false) => "Je cherche…",
                _ if !x.world.online => "Pas de connexion à Internet",
                _ => "Aucune ville trouvée",
            };
            let cities = self.cities;
            self.panel.paint_glass(x, 14.0, Some(tall), |ui| {
                body(ui, query, found, icons, selected, (cities, empty));
            });
        }
        self.panel.show(elapsed, x.animate, -8.0);
    }

    #[cfg(feature = "snapshot")]
    pub fn write(&mut self, text: &str, catalog: &Catalog, now: Moment) {
        self.query = text.into();
        self.search(catalog, now);
    }
}

fn describe(c: &Command, now: Moment) -> (String, &'static str, Glyph) {
    match c {
        Command::City(n) => (format!("Météo de {n}"), "Choisir cette ville", Glyph::Sun),
        Command::Timer(n) => (format!("Minuteur de {n} min"), "Démarrer", Glyph::Clock),
        Command::Countdown(n, d) => {
            let left = d - now.days();
            let t = match left {
                0 => "aujourd'hui".into(),
                1 => "demain".into(),
                n => format!("dans {n} jours"),
            };
            (
                format!("{n}, {t}"),
                "Ajouter le compte à rebours",
                Glyph::Calendar,
            )
        }
        Command::Reminder(t, at) => {
            let when = at.map(Moment::from_minutes).map_or(String::new(), |m| {
                let day = match m.days() - now.days() {
                    0 => "aujourd'hui".into(),
                    1 => "demain".into(),
                    _ => format!("{} {}", m.day, MONTHS[m.month as usize - 1]),
                };
                format!(", {day} à {:02}:{:02}", m.hour, m.minute)
            });
            (format!("{t}{when}"), "Ajouter le rappel", Glyph::Check)
        }
    }
}

fn body(
    ui: &mut Ui,
    query: &str,
    found: &[Found],
    icons: &HashMap<String, Image>,
    selected: usize,
    (cities, empty): (bool, &str),
) {
    let y = TOP / 2.0;
    let lead = if cities { Glyph::Pin } else { Glyph::Search };
    ui.glyph(lead, 35.0, y, 18.0, 0.7);
    let accent = ui.x.theme.accent;
    let caret = if query.is_empty() {
        ui.text(
            if cities { "Ta ville" } else { "Rechercher" },
            58.0,
            y,
            font(18.0).dim(),
        );
        55.0
    } else {
        // Un texte long montre sa fin, là où l'on tape.
        let n = query.chars().count();
        let end: String = query.chars().skip(n.saturating_sub(48)).collect();
        60.0 + ui.text(&end, 58.0, y, font(18.0).max(590.0))
    };
    ui.fill(caret, y - 11.0, 1.5, 22.0, 0.0, accent, 1.0);
    let ink = ui.ink;
    ui.fill(14.0, TOP - 4.0, WIDE - 28.0, 1.0, 0.0, ink, 0.1);
    if found.is_empty() {
        if cities && query.is_empty() {
            ui.text(
                "La météo de cette ville s'affichera dans le dock et le widget.",
                26.0,
                TOP + 20.0,
                font(13.5).dim(),
            );
            ui.text(
                "Le nom tapé part vers Open-Meteo, sans compte.",
                26.0,
                TOP + 44.0,
                font(13.5).dim(),
            );
        } else if query.is_empty() {
            ui.text(
                "Une appli, un fichier récent, 15 % de 240, 12 km en miles…",
                26.0,
                TOP + 20.0,
                font(13.5).dim(),
            );
            ui.text(
                "Aussi : rappel pain 18h30, minuteur 10, météo Brest",
                26.0,
                TOP + 44.0,
                font(13.5).dim(),
            );
        } else {
            ui.text(empty, 26.0, TOP + 20.0, font(14.0).dim());
        }
        return;
    }
    for (i, f) in found.iter().enumerate() {
        let top = TOP + 2.0 + i as f32 * ROW;
        let hot = ui.zone(10.0, top, WIDE - 20.0, ROW - 2.0, f.act.clone());
        if i == selected {
            ui.fill(10.0, top, WIDE - 20.0, ROW - 2.0, 7.0, ink, 0.1);
        } else if hot {
            ui.fill(10.0, top, WIDE - 20.0, ROW - 2.0, 7.0, ink, 0.05);
        }
        let mid = top + ROW / 2.0 - 1.0;
        match &f.icon {
            Icon::App(id) => {
                if let Some(m) = icons.get(id) {
                    ui.picture(m, 22.0, mid - 15.0, 30.0, 30.0, 0.0);
                }
            }
            Icon::Glyph(g) => {
                ui.fill(22.0, mid - 15.0, 30.0, 30.0, 6.0, ink, 0.07);
                ui.glyph_in(*g, 37.0, mid, 16.0, color(ink, 1.0));
            }
        }
        ui.text(&f.name, 66.0, mid, font(14.0).max(390.0));
        ui.text(&f.kind, WIDE - 26.0, mid, font(12.0).right().dim());
    }
}
