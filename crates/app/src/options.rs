//! Réglages de Lucarne. Chaque changement s'applique tout de suite.

use crate::draw::{self, Glass};
use crate::google::{Ask, tint};
use crate::ui::{Act, Ctx, Panel, Ui, View, edit, font};
use crate::widgets;
use core_portable::art::Art;
use core_portable::bridge::Target;
use core_portable::glyphs::Glyph;
use core_portable::paint::color;
use core_portable::scenes::{
    ACCENT_PALETTE, COVER_PALETTE, NAMES, PALETTES, cover_palette, palette,
};
use core_portable::settings::{
    Accent, Animations, GlassStyle, Glow, Mode, Reduction, Settings, profiles,
};
use core_portable::theme::AMBER;
use core_portable::widgets::{Kind, Size};
use sys_windows::Result;
use sys_windows::popup::{Input, Layer};

const SIZE: (f32, f32) = (820.0, 580.0);
const SIDE: f32 = 196.0;
const LEFT: f32 = SIDE + 26.0;
const WIDE: f32 = SIZE.0 - LEFT - 26.0;

/// Rang de la page « Comptes ».
pub const ACCOUNTS: usize = 8;
const SECTIONS: [(&str, Glyph); 9] = [
    ("Apparence", Glyph::Sun),
    ("Dock", Glyph::Layers),
    ("Barre et île", Glyph::Island),
    ("Widgets", Glyph::Plus),
    ("Visualiseur", Glyph::Wave),
    ("Fonds d'écran", Glyph::Photos),
    ("Vie privée", Glyph::Shield),
    ("Système", Glyph::Settings),
    ("Comptes", Glyph::Mail),
];

pub struct Options {
    pub panel: Panel,
    pub section: usize,
    drag: Option<Drag>,
    /// Emplacement choisi à la souris, repris à la prochaine ouverture.
    pub spot: Option<(i32, i32)>,
}

struct Drag {
    from: (i32, i32),
    start: (i32, i32),
    moved: bool,
}

/// Garde toujours de quoi rattraper la fenêtre à la souris.
fn reachable(at: (i32, i32), work: [i32; 4], k: f32) -> (i32, i32) {
    let px = |v: f32| (v * k) as i32;
    let left = work[0] - px(SIZE.0 - 160.0);
    (
        at.0.clamp(left, (work[2] - px(160.0)).max(left)),
        at.1.clamp(work[1], (work[3] - px(60.0)).max(work[1])),
    )
}

impl Options {
    pub fn new(x: Ctx, section: usize, spot: Option<(i32, i32)>) -> Result<Self> {
        let k = x.sizes.k;
        let mut panel = Panel::new(Layer::Focus, SIZE, k, 18.0)?;
        let w = x.screen.work;
        let middle = (
            (w[0] + w[2]) / 2 - (SIZE.0 * k / 2.0) as i32,
            ((w[1] + w[3]) / 2 - (SIZE.1 * k / 2.0) as i32 - (30.0 * k) as i32).max(w[1]),
        );
        let at = spot.map_or(middle, |s| reachable(s, w, k));
        panel.place(at.0, at.1);
        panel.frost(x, Glass::Panel);
        Ok(Self {
            panel,
            section,
            drag: None,
            spot,
        })
    }

    /// Toute zone sans bouton sert de poignée.
    pub fn input(&mut self, x: Ctx, input: Input) -> Option<Act> {
        match input {
            Input::Press(a, b) if !self.panel.over_zone(a, b) => {
                let e = self.panel.edge;
                self.drag = Some(Drag {
                    from: (a, b),
                    start: (self.panel.at.0 + e, self.panel.at.1 + e),
                    moved: false,
                });
            }
            Input::Move(a, b) => {
                if let Some(d) = &mut self.drag {
                    let (dx, dy) = (a - d.from.0, b - d.from.1);
                    d.moved |= dx.abs().max(dy.abs()) > 3;
                    if d.moved {
                        let to = (d.start.0 + dx, d.start.1 + dy);
                        let to = reachable(to, x.screen.work, x.sizes.k);
                        self.panel.place(to.0, to.1);
                        self.spot = Some(to);
                        // Même image, nouvel endroit : rien à redessiner.
                        self.panel.show(0.0, true, 12.0);
                    }
                    return None;
                }
            }
            Input::Release(..) | Input::Blur if self.drag.take().is_some_and(|d| d.moved) => {
                self.panel.frost(x, Glass::Panel);
            }
            _ => {}
        }
        self.panel.input(input)
    }

    pub fn frame(&mut self, x: Ctx, elapsed: f32) {
        if !self.panel.moving() {
            return;
        }
        if self.panel.dirty {
            let section = self.section.min(SECTIONS.len() - 1);
            self.panel
                .paint_glass(x, 14.0, None, |ui| body(ui, section));
        }
        self.panel.show(elapsed, x.animate, 12.0);
    }
}

fn body(ui: &mut Ui, section: usize) {
    let ink = ui.ink;
    let logo = draw::logo((68.0 * ui.k) as usize);
    ui.picture(&logo, 22.0, 24.0, 26.0, 26.0, 5.5);
    ui.text("Lucarne", 58.0, 37.0, font(15.0).bold());
    for (i, (name, g)) in SECTIONS.iter().enumerate() {
        let y = 74.0 + i as f32 * 37.0;
        let hot = ui.zone(12.0, y, SIDE - 14.0, 34.0, Act::Section(i));
        if i == section {
            ui.fill(12.0, y, SIDE - 14.0, 34.0, 7.0, ink, 0.1);
        } else if hot {
            ui.fill(12.0, y, SIDE - 14.0, 34.0, 7.0, ink, 0.05);
        }
        ui.glyph(
            *g,
            31.0,
            y + 17.0,
            16.0,
            if i == section { 1.0 } else { 0.65 },
        );
        ui.text(
            name,
            50.0,
            y + 16.5,
            font(13.0).alpha(if i == section { 1.0 } else { 0.75 }),
        );
    }
    ui.fill(SIDE + 6.0, 18.0, 1.0, SIZE.1 - 36.0, 0.0, ink, 0.09);
    ui.text(SECTIONS[section].0, LEFT, 38.0, font(18.0).bold());
    ui.round(Glyph::Close, SIZE.0 - 34.0, 36.0, 34.0, Act::Close);
    let mut rows = Rows { ui, y: 74.0 };
    match section {
        0 => look(&mut rows),
        1 => dock(&mut rows),
        2 => bar(&mut rows),
        3 => widget(&mut rows),
        4 => visual(&mut rows),
        5 => walls(&mut rows),
        6 => privacy(&mut rows),
        ACCOUNTS => accounts(&mut rows),
        _ => system(&mut rows),
    }
}

struct Rows<'a, 'b> {
    ui: &'a mut Ui<'b>,
    y: f32,
}

impl Rows<'_, '_> {
    fn title(&mut self, t: &str) {
        self.ui.text(t, LEFT, self.y + 10.0, font(12.5).dim());
        self.y += 27.0;
    }

    fn note(&mut self, t: &str) {
        self.ui
            .text(t, LEFT, self.y + 8.0, font(12.5).dim().max(WIDE));
        self.y += 24.0;
    }

    fn pick(&mut self, t: &str, all: Vec<(&str, bool, Act)>) {
        self.title(t);
        self.ui.choices(LEFT, self.y, WIDE, all);
        self.y += 48.0;
    }

    fn toggle(&mut self, t: &str, note: &str, on: bool, f: impl Fn(&mut Settings, bool) + 'static) {
        self.toggle_act(t, note, on, edit(move |s| f(s, !on)));
    }

    fn toggle_act(&mut self, t: &str, note: &str, on: bool, act: Act) {
        let mid = self.y + 20.0;
        let ink = self.ui.ink;
        self.ui.fill(LEFT, self.y, WIDE, 46.0, 8.0, ink, 0.045);
        if note.is_empty() {
            self.ui
                .text(t, LEFT + 16.0, mid + 3.0, font(13.0).max(WIDE - 90.0));
        } else {
            self.ui
                .text(t, LEFT + 16.0, mid - 5.0, font(13.0).max(WIDE - 90.0));
            self.ui.text(
                note,
                LEFT + 16.0,
                mid + 13.0,
                font(11.5).dim().max(WIDE - 90.0),
            );
        }
        self.ui.switch(LEFT + WIDE - 56.0, self.y + 12.0, on, act);
        self.y += 52.0;
    }

    fn slide(
        &mut self,
        t: &str,
        shown: &str,
        v: f32,
        f: impl Fn(&mut Settings, f32) + Clone + 'static,
    ) {
        let mid = self.y + 14.0;
        self.ui.text(t, LEFT, mid, font(13.0).max(180.0));
        self.ui
            .text(shown, LEFT + WIDE, mid, font(12.0).right().dim());
        self.ui
            .slider((LEFT + 200.0, mid, WIDE - 280.0), v, 14.0, move |v| {
                let f = f.clone();
                edit(move |s| f(s, v))
            });
        self.y += 34.0;
    }
}

/// Un choix de valeur fixe.
fn set<'a, T: PartialEq + Copy + 'static>(
    all: &[(&'a str, T)],
    now: T,
    f: impl Fn(&mut Settings, T) + Clone + 'static,
) -> Vec<(&'a str, bool, Act)> {
    all.iter()
        .map(|(name, v)| {
            let (v, f) = (*v, f.clone());
            (*name, v == now, edit(move |s| f(s, v)))
        })
        .collect()
}

fn look(r: &mut Rows) {
    let s = r.ui.x.settings;
    let now = s.profile.clone();
    let all = profiles().into_iter().map(|(name, look)| {
        let on = now == name && s.look == look;
        let act = edit(move |s| {
            s.look = look;
            s.profile = name.into();
        });
        (name, on, act)
    });
    r.pick("Profil", all.collect());
    let styles = [
        ("Cristal", GlassStyle::Cristal),
        ("Fumé", GlassStyle::Fume),
        ("Halo", GlassStyle::Halo),
    ];
    r.pick("Verre", set(&styles, s.look.glass, |s, v| s.look.glass = v));
    let modes = [
        ("Comme Windows", Mode::Windows),
        ("Sombre", Mode::Sombre),
        ("Clair", Mode::Clair),
    ];
    r.pick("Mode", set(&modes, s.look.mode, |s, v| s.look.mode = v));
    let accents = [
        ("Celui de Windows", Accent::Windows),
        ("Tiré du fond", Accent::Fond),
    ];
    r.pick(
        "Couleur d'accent",
        set(&accents, s.look.accent, |s, v| s.look.accent = v),
    );
    let tints: [[u8; 3]; 9] = [
        AMBER,
        [226, 226, 222],
        [128, 156, 204],
        [92, 164, 184],
        [104, 170, 140],
        [150, 168, 96],
        [217, 119, 74],
        [206, 92, 88],
        [160, 130, 190],
    ];
    for (i, c) in tints.into_iter().enumerate() {
        let x = LEFT + i as f32 * 36.0;
        r.ui.zone(
            x,
            r.y,
            28.0,
            28.0,
            edit(move |s| s.look.accent = Accent::Choisi(c)),
        );
        r.ui.fill(x, r.y, 24.0, 24.0, 12.0, c, 1.0);
        if s.look.accent == Accent::Choisi(c) {
            r.ui.glyph_in(
                Glyph::Check,
                x + 12.0,
                r.y + 12.0,
                14.0,
                color([20, 20, 22], 1.0),
            );
        }
    }
    r.y += 40.0;
    let motions = [
        ("Souples", Animations::On),
        ("Comme Windows", Animations::Windows),
        ("Aucune", Animations::Off),
    ];
    r.pick(
        "Animations",
        set(&motions, s.animations, |s, v| s.animations = v),
    );
}

fn dock(r: &mut Rows) {
    let s = r.ui.x.settings;
    let icon = s.look.icon;
    r.slide(
        "Taille des icônes",
        &format!("{icon} px"),
        (icon as f32 - 36.0) / 36.0,
        |s, v| {
            s.look.icon = 36 + (v * 18.0).round() as u32 * 2;
        },
    );
    let zoom = s.look.zoom;
    r.slide(
        "Grossissement",
        &format!("{:.0} %", zoom * 100.0),
        zoom - 1.0,
        |s, v| {
            s.look.zoom = 1.0 + (v * 20.0).round() / 20.0;
        },
    );
    r.y += 8.0;
    r.toggle(
        "S'effacer devant les fenêtres",
        "Il revient quand la souris touche le bas de l'écran",
        s.dodge,
        |s, v| s.dodge = v,
    );
    r.toggle(
        "Aperçus des fenêtres",
        "Au survol d'une appli ouverte",
        s.previews,
        |s, v| s.previews = v,
    );
    r.y += 6.0;
    let kinds = [
        ("Genie", Reduction::Genie),
        ("Aspiration", Reduction::Aspiration),
        ("Échelle", Reduction::Echelle),
        ("Aucun", Reduction::Aucune),
    ];
    r.pick(
        "Effet quand une fenêtre se réduit",
        set(&kinds, s.look.reduction, |s, v| s.look.reduction = v),
    );
    r.toggle(
        "Mêmes applis que la barre Windows",
        "Épingle une appli dans Windows, elle arrive dans le dock",
        s.follow_pins,
        |s, v| s.follow_pins = v,
    );
    r.toggle(
        "Masquer la barre des tâches Windows",
        "Elle revient à la fermeture, ou avec Ctrl+Alt+Q",
        s.hide_taskbar,
        |s, v| s.hide_taskbar = v,
    );
}

fn bar(r: &mut Rows) {
    let s = r.ui.x.settings;
    r.toggle("Barre du haut", "", s.bar, |s, v| s.bar = v);
    r.toggle(
        "Fond en verre",
        "Sinon la barre est transparente",
        s.look.bar_glass,
        |s, v| s.look.bar_glass = v,
    );
    r.toggle(
        "Témoins micro et caméra",
        "Un repère s'allume quand une appli s'en sert",
        s.privacy,
        |s, v| s.privacy = v,
    );
    r.toggle(
        "Île musicale",
        "Glisse-la de côté pour la déplacer",
        s.island,
        |s, v| s.island = v,
    );
    r.toggle("Garder l'île sans musique", "", s.island_idle, |s, v| {
        s.island_idle = v
    });
    r.y += 6.0;
    let glows = [
        ("Pochette", Glow::Pochette),
        ("Accent", Glow::Echo),
        ("Étain", Glow::Etain),
        ("Boréale", Glow::Boreale),
    ];
    r.pick(
        "Reflet de l'île",
        set(&glows, s.look.glow, |s, v| s.look.glow = v),
    );
    r.toggle("Recherche avec Alt+Espace", "", s.finder_key, |s, v| {
        s.finder_key = v
    });
    r.toggle(
        "Écrire sur le bureau pour chercher",
        "Seulement quand le bureau est actif, jamais dans une appli ou un jeu",
        s.desk_type,
        |s, v| s.desk_type = v,
    );
}

fn widget(r: &mut Rows) {
    let x = r.ui.x;
    let s = x.settings;
    r.toggle("Widgets sur le bureau", "", s.widgets_on, |s, v| {
        s.widgets_on = v
    });
    r.toggle("Verrouiller leur place", "", s.locked, |s, v| s.locked = v);
    r.toggle(
        "Aligner tout seul",
        "Les bords s'aimantent pendant le déplacement",
        s.snap,
        |s, v| s.snap = v,
    );
    r.title("Ajouter un widget");
    let each = (WIDE - 16.0) / 3.0;
    for (i, (kind, name)) in Kind::ALL.into_iter().enumerate() {
        let (cx, cy) = (
            LEFT + (i % 3) as f32 * (each + 8.0),
            r.y + (i / 3) as f32 * 40.0,
        );
        let size = if matches!(
            kind,
            Kind::Lecture | Kind::Mondiales | Kind::Rappels | Kind::Mails | Kind::Drive
        ) {
            Size::M
        } else {
            Size::S
        };
        r.ui.button(name, cx, cy, each, false, widgets::add(x, kind, size));
    }
    r.y += 212.0;
    r.note("Clic droit sur un widget pour changer sa taille ou le retirer.");
    let half = (WIDE - 10.0) / 2.0;
    r.ui.button(
        "Choisir un calendrier (.ics)",
        LEFT,
        r.y,
        half,
        false,
        Act::PickCalendar,
    );
    r.ui.button(
        "Choisir le dossier de photos",
        LEFT + half + 10.0,
        r.y,
        half,
        false,
        Act::PickPhotos,
    );
}

fn visual(r: &mut Rows) {
    let s = r.ui.x.settings;
    let accent = r.ui.x.theme.accent;
    r.toggle(
        "Sur le bureau, derrière les icônes",
        "Il s'arrête sans musique ou quand le bureau est caché",
        s.visual,
        |s, v| s.visual = v,
    );
    r.toggle(
        "Garder mon fond d'écran",
        "La scène se pose dessus au lieu de le remplacer",
        s.visual_over,
        |s, v| s.visual_over = v,
    );
    let style = s.look.scene;
    let each = (WIDE - 40.0) / 6.0;
    for (i, name) in NAMES.into_iter().enumerate() {
        let (x, y) = (
            LEFT + (i % 6) as f32 * (each + 8.0),
            r.y + (i / 6) as f32 * 40.0,
        );
        r.ui.button(
            name,
            x,
            y,
            each,
            style.scene == i,
            edit(move |s| s.look.scene.scene = i),
        );
    }
    r.y += 84.0;
    let cover = r.ui.x.world.palette();
    for i in 0..=COVER_PALETTE {
        let p = match cover {
            Some(c) if i == COVER_PALETTE => cover_palette(c),
            _ => palette(i, accent),
        };
        let x = LEFT + i as f32 * 57.0;
        r.ui.zone(x, r.y, 49.0, 34.0, edit(move |s| s.look.scene.palette = i));
        if style.palette == i {
            r.ui.fill(x - 3.0, r.y - 3.0, 55.0, 40.0, 8.0, [255; 3], 0.9);
        }
        r.ui.fill(x, r.y, 49.0, 34.0, 5.0, p[0], 1.0);
        for (j, c) in p[1..].iter().enumerate() {
            r.ui.fill(
                x + 6.0 + j as f32 * 13.0,
                r.y + 11.0,
                12.0,
                12.0,
                6.0,
                *c,
                1.0,
            );
        }
    }
    r.y += 40.0;
    let name = match style.palette {
        COVER_PALETTE => "Pochette du morceau",
        ACCENT_PALETTE => "Couleur d'accent",
        i => PALETTES.get(i).map_or("", |p| p.0),
    };
    let f = font(12.5).dim();
    r.ui.text(&format!("Palette : {name}"), LEFT, r.y + 17.0, f);
    let x = LEFT + WIDE - 180.0;
    r.ui.button("Voir en plein écran", x, r.y, 180.0, false, Act::Stage);
    r.y += 40.0;
    let percent = |v: f32| format!("{:.0} %", v * 100.0);
    r.slide("Forme", &percent(style.form), style.form, |s, v| {
        s.look.scene.form = v
    });
    r.slide(
        "Sensibilité",
        &percent(s.gain),
        (s.gain - 0.3) / 1.5,
        |s, v| s.gain = 0.3 + v * 1.5,
    );
    r.slide("Lissage", &percent(s.smooth), s.smooth, |s, v| s.smooth = v);
    for (i, name) in ["Graves", "Aigus"].into_iter().enumerate() {
        let at = if i == 0 { 0 } else { 4 };
        r.slide(name, &percent(s.eq[at]), s.eq[at] / 2.0, move |s, v| {
            // Le milieu suit en partie, pour une courbe régulière.
            s.eq[at] = v * 2.0;
            s.eq[if at == 0 { 1 } else { 3 }] = 1.0 + (v * 2.0 - 1.0) * 0.5;
        });
    }
    let (sym, fps) = (style.symmetry, s.fps);
    let half = (WIDE - 10.0) / 2.0;
    r.ui.choices(
        LEFT,
        r.y + 4.0,
        half,
        vec![
            ("Symétrique", sym, edit(|s| s.look.scene.symmetry = true)),
            (
                "De gauche à droite",
                !sym,
                edit(|s| s.look.scene.symmetry = false),
            ),
        ],
    );
    r.ui.choices(
        LEFT + half + 10.0,
        r.y + 4.0,
        half,
        vec![
            ("30 images/s", fps <= 30, edit(|s| s.fps = 30)),
            ("60 images/s", fps > 30, edit(|s| s.fps = 60)),
        ],
    );
}

fn walls(r: &mut Rows) {
    r.note("Trois fonds dessinés pour Lucarne. Ton fond actuel est gardé en mémoire.");
    r.y += 6.0;
    let each = (WIDE - 24.0) / 3.0;
    for (i, (art, name)) in Art::ALL.into_iter().enumerate() {
        let x = LEFT + i as f32 * (each + 12.0);
        let tall = each * 9.0 / 16.0;
        let m = preview(art, (each * r.ui.k) as usize, (tall * r.ui.k) as usize);
        r.ui.picture(&m, x, r.y, each, tall, 6.0);
        r.ui.button(
            name,
            x,
            r.y + tall + 10.0,
            each,
            false,
            Act::Wallpaper(Some(art)),
        );
    }
    r.y += each * 9.0 / 16.0 + 64.0;
    if r.ui.x.settings.wallpaper_before.is_some() {
        r.ui.button(
            "Remettre mon fond d'origine",
            LEFT,
            r.y,
            260.0,
            true,
            Act::Wallpaper(None),
        );
    }
}

/// Calculé trois fois plus grand puis réduit : les bords restent lisses.
fn preview(art: Art, w: usize, h: usize) -> core_portable::paint::Image {
    let small = (w, h);
    let (w, h) = (w * 3, h * 3);
    let mut m = core_portable::paint::Image::new(w, h);
    let mut rows = m.px.chunks_exact_mut(w);
    core_portable::art::rows(art, w, h, |line| {
        if let Some(out) = rows.next() {
            out.copy_from_slice(line);
        }
    });
    m.shrink(small.0, small.1)
}

fn privacy(r: &mut Rows) {
    let s = r.ui.x.settings;
    r.toggle(
        "Autoriser la météo",
        "Demandée à Open-Meteo, sans compte",
        s.online,
        |s, v| s.online = v,
    );
    r.toggle(
        "Miniatures de Stream Tube",
        "Lit son historique, puis charge l'image depuis YouTube",
        s.video_covers,
        |s, v| s.video_covers = v,
    );
    match &s.city {
        Some(c) => {
            r.note(&format!(
                "Ville : {}. Coordonnées arrondies à environ un kilomètre.",
                c.name
            ));
            r.ui.button(
                "Oublier ma ville",
                LEFT,
                r.y,
                180.0,
                false,
                edit(|s| s.city = None),
            );
            let change = Act::Show(View::City);
            r.ui.button("Changer de ville", LEFT + 190.0, r.y, 180.0, true, change);
            r.y += 48.0;
        }
        None => {
            let choose = Act::Show(View::City);
            r.ui.button("Choisir ma ville", LEFT, r.y, 180.0, true, choose);
            r.y += 48.0;
        }
    }
    r.title("Ce que Lucarne ne fait jamais");
    for t in [
        "Écouter le micro : le visualiseur n'écoute que le son joué par le PC.",
        "Enregistrer ce que tu tapes ou ce que tu cliques.",
        "Envoyer des statistiques ou imposer un compte.",
    ] {
        r.note(t);
    }
}

fn accounts(r: &mut Rows) {
    let g = &r.ui.x.world.google;
    let half = (WIDE - 10.0) / 2.0;
    if !g.client {
        for t in [
            "À faire une seule fois : Google demande d'inscrire Lucarne à ton nom.",
            "1. Sur la page de Google, crée un projet, puis active Gmail API et Drive API.",
            "2. Écran d'accord : type Externe, puis « Publier l'application ».",
            "3. Crée un client OAuth de type « Application de bureau ».",
            "4. Télécharge son fichier JSON, puis choisis-le ici.",
        ] {
            r.note(t);
        }
        r.y += 8.0;
        let page = Act::Browse("https://console.cloud.google.com/apis/credentials".into());
        r.ui.button("Ouvrir la page de Google", LEFT, r.y, half, false, page);
        let pick = Act::Google(Ask::Import);
        let x = LEFT + half + 10.0;
        r.ui.button("Choisir le fichier JSON", x, r.y, half, true, pick);
        return;
    }
    r.title("Comptes Google, pour les widgets Mails et Drive");
    for (i, a) in g.accounts.iter().take(6).enumerate() {
        let ink = r.ui.ink;
        r.ui.fill(LEFT, r.y, WIDE, 46.0, 8.0, ink, 0.045);
        r.ui.fill(LEFT + 14.0, r.y + 18.0, 10.0, 10.0, 5.0, tint(i), 1.0);
        let f = font(13.0).max(WIDE - 230.0);
        r.ui.text(&a.email, LEFT + 34.0, r.y + 23.0, f);
        if a.expired {
            let f = font(12.0).right().ink(r.ui.x.theme.accent);
            r.ui.text("À reconnecter", LEFT + WIDE - 110.0, r.y + 23.0, f);
        }
        if a.narrow && !a.expired {
            let more = Act::Google(Ask::Connect(a.email.clone()));
            let x = LEFT + WIDE - 206.0;
            r.ui.button("Autoriser", x, r.y + 6.0, 102.0, true, more);
        }
        let out = Act::Google(Ask::Remove(a.email.clone()));
        r.ui.button("Retirer", LEFT + WIDE - 96.0, r.y + 6.0, 88.0, false, out);
        r.y += 52.0;
    }
    if g.accounts.is_empty() {
        r.note("Aucun compte pour l'instant.");
    }
    r.y += 6.0;
    let word = if g.connecting {
        "Termine dans ton navigateur…"
    } else {
        "Ajouter un compte"
    };
    let add = Act::Google(Ask::Connect(String::new()));
    r.ui.button(word, LEFT, r.y, half, !g.connecting, add);
    if !g.accounts.is_empty() {
        let (x, w) = (LEFT + half + 10.0, (half - 10.0) / 2.0);
        let page = |drive| Act::Page(drive, Target::default());
        r.ui.button("Ouvrir Mails", x, r.y, w, false, page(false));
        r.ui.button("Ouvrir Drive", x + w + 10.0, r.y, w, false, page(true));
    }
    r.y += 48.0;
    r.toggle(
        "Prévenir quand un mail arrive",
        "Si le widget Mails est sur le bureau",
        r.ui.x.settings.mail_alerts,
        |s, v| s.mail_alerts = v,
    );
    r.note("Un mail ou un fichier n'est lu en entier que si tu l'ouvres.");
    r.note("Supprimer met à la corbeille de Google : rien n'est effacé pour toujours.");
    r.note("Ton mot de passe reste chez Google. Les clés sont chiffrées sur ce PC.");
}

fn system(r: &mut Rows) {
    let x = r.ui.x;
    let on = x.world.startup;
    r.toggle_act("Lancer avec Windows", "", on, Act::Startup(!on));
    r.toggle(
        "Mises à jour automatiques",
        "Installe seul une nouvelle version signée, publiée sur GitHub",
        x.settings.auto_update,
        |s, v| s.auto_update = v,
    );
    r.y += 6.0;
    r.note("Ctrl+Alt+Q ferme Lucarne et remet Windows comme avant, à tout moment.");
    r.ui.button("Quitter Lucarne", LEFT, r.y + 6.0, 180.0, false, Act::Quit);
    r.y += 60.0;
    r.note(concat!(
        "Version ",
        env!("CARGO_PKG_VERSION"),
        ". Gratuit, sans compte ni publicité."
    ));
}
