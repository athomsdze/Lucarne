//! Réglages de l'application, dans un fichier lisible par l'utilisateur.

use crate::clean;
use crate::dock::Pins;
use crate::files::{read_limited, write_atomic};
use crate::scenes::{ACCENT_PALETTE, COVER_PALETTE, Style, TIDE};
use crate::spectrum::EQ;
use crate::theme::{AMBER, Rgb};
use crate::weather::City;
use crate::widgets::{GAP, Kind, Placed, Size, default_layout, free_spot};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 4;
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_ITEMS: usize = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Animations {
    /// Suit le réglage de Windows.
    Windows,
    #[default]
    On,
    Off,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlassStyle {
    Cristal,
    #[default]
    Fume,
    Halo,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Windows,
    Sombre,
    Clair,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Windows,
    /// Couleur dominante du fond d'écran.
    Fond,
    Choisi(Rgb),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reduction {
    #[default]
    Genie,
    Aspiration,
    Echelle,
    Aucune,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glow {
    Etain,
    Echo,
    #[default]
    Pochette,
    Boreale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub text: String,
    /// Minutes locales depuis 1970.
    pub at: Option<i64>,
    #[serde(default)]
    pub done: bool,
    /// La notification est déjà partie.
    #[serde(default)]
    pub told: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    pub name: String,
    /// Jours depuis 1970.
    pub day: i64,
    #[serde(default)]
    pub told: bool,
}

/// Aspect visuel : c'est lui qu'un profil enregistre.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub glass: GlassStyle,
    pub mode: Mode,
    pub accent: Accent,
    pub icon: u32,
    pub zoom: f32,
    pub reduction: Reduction,
    pub glow: Glow,
    pub bar_glass: bool,
    pub scene: Style,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            glass: GlassStyle::Fume,
            mode: Mode::Windows,
            accent: Accent::Choisi(AMBER),
            icon: 40,
            zoom: 1.2,
            reduction: Reduction::Genie,
            glow: Glow::Pochette,
            bar_glass: false,
            scene: Style::default(),
        }
    }
}

/// Quatre profils d'exemple originaux.
pub fn profiles() -> [(&'static str, Look); 4] {
    let scene = |scene, palette| Style {
        scene,
        palette,
        ..Style::default()
    };
    let base = Look::default();
    [
        ("Atelier", base),
        (
            "Veillée",
            Look {
                glass: GlassStyle::Fume,
                mode: Mode::Sombre,
                accent: Accent::Choisi([217, 119, 74]),
                glow: Glow::Boreale,
                scene: scene(9, 0),
                ..base
            },
        ),
        (
            "Matinée",
            Look {
                mode: Mode::Clair,
                accent: Accent::Choisi([46, 139, 122]),
                glow: Glow::Etain,
                bar_glass: true,
                scene: scene(5, 1),
                ..base
            },
        ),
        (
            "Escale",
            Look {
                glass: GlassStyle::Halo,
                mode: Mode::Sombre,
                accent: Accent::Choisi([128, 156, 204]),
                glow: Glow::Echo,
                zoom: 1.4,
                scene: scene(8, 5),
                ..base
            },
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub pins: Vec<String>,
    /// Le dock reprend les applications épinglées à la barre de Windows.
    pub follow_pins: bool,
    /// Dernière liste vue dans Windows.
    pub seen_pins: Vec<String>,
    pub animations: Animations,
    /// Le dock s'efface quand une fenêtre le touche.
    pub dodge: bool,
    pub previews: bool,
    /// Demande explicite de l'utilisateur : la barre de Windows se masque.
    pub hide_taskbar: bool,
    pub profile: String,
    pub look: Look,
    pub bar: bool,
    pub privacy: bool,
    pub island: bool,
    pub island_idle: bool,
    /// Décalage de l'île par rapport au milieu, en pixels à 100 %.
    pub island_x: i32,
    pub widgets_on: bool,
    pub widgets: Vec<Placed>,
    pub locked: bool,
    pub snap: bool,
    pub visual: bool,
    /// La scène se pose sur le fond d'écran au lieu de le remplacer.
    pub visual_over: bool,
    pub fps: u32,
    pub gain: f32,
    pub smooth: f32,
    pub eq: [f32; EQ],
    pub finder_key: bool,
    /// Écrire sur le bureau vide ouvre la recherche.
    pub desk_type: bool,
    /// Ce que le widget de nettoyage a le droit de vider.
    pub clean: [bool; clean::COUNT],
    pub online: bool,
    /// Miniature d'une vidéo YouTube : lit l'historique du lecteur et demande l'image à YouTube.
    pub video_covers: bool,
    /// Installe seul les nouvelles versions déposées sur ce PC.
    pub auto_update: bool,
    /// Prévient quand un mail arrive, si le widget Mails est sur le bureau.
    pub mail_alerts: bool,
    pub city: Option<City>,
    pub reminders: Vec<Reminder>,
    pub countdowns: Vec<Countdown>,
    /// Fuseaux de Windows suivis par le widget, avec le nom affiché.
    pub zones: Vec<(String, String)>,
    pub focus_minutes: u32,
    pub photos: Option<PathBuf>,
    pub calendar: Option<PathBuf>,
    /// Fond d'écran d'origine, avant d'en choisir un des nôtres.
    pub wallpaper_before: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            pins: vec![],
            follow_pins: true,
            seen_pins: vec![],
            animations: Animations::On,
            dodge: true,
            previews: true,
            hide_taskbar: false,
            profile: "Atelier".into(),
            look: Look::default(),
            bar: true,
            privacy: true,
            island: true,
            island_idle: false,
            island_x: 0,
            widgets_on: true,
            widgets: default_layout(),
            locked: false,
            snap: true,
            visual: false,
            visual_over: true,
            fps: 30,
            gain: 1.0,
            smooth: 0.6,
            eq: [1.0; EQ],
            finder_key: true,
            desk_type: true,
            // La corbeille contient des fichiers personnels : seulement sur demande.
            clean: [true, true, true, true, true, false],
            online: true,
            video_covers: false,
            auto_update: true,
            mail_alerts: true,
            city: None,
            reminders: vec![],
            countdowns: vec![],
            zones: [
                ("Montréal", "Eastern Standard Time"),
                ("Tokyo", "Tokyo Standard Time"),
                ("Dakar", "Greenwich Standard Time"),
                ("Lima", "SA Pacific Standard Time"),
                ("Sydney", "AUS Eastern Standard Time"),
                ("Le Caire", "Egypt Standard Time"),
            ]
            .map(|(a, b)| (a.into(), b.into()))
            .into(),
            focus_minutes: 25,
            photos: None,
            calendar: None,
            wallpaper_before: None,
        }
    }
}

impl Settings {
    /// `None` au tout premier lancement. Un fichier illisible est mis de côté, jamais effacé.
    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match read_limited(path, MAX_BYTES) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            other => other,
        };
        let parsed = bytes
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|s| (1..=SCHEMA_VERSION).contains(&s.schema_version));
        if let Some(mut s) = parsed {
            // Version 1 : le dock seul. Les nouveaux réglages prennent leur valeur de départ.
            if s.schema_version < 3 {
                s.sober();
            }
            if s.schema_version < 4 {
                s.livelier();
            }
            s.schema_version = SCHEMA_VERSION;
            s.tidy();
            return Ok(Some(s));
        }
        std::fs::rename(path, path.with_extension("illisible"))?;
        Ok(None)
    }

    /// Version 3 : style plus sobre. Les tailles choisies par l'utilisateur sont gardées.
    fn sober(&mut self) {
        self.look.glass = GlassStyle::Fume;
        if self.look.accent == Accent::Windows {
            self.look.accent = Accent::Choisi(AMBER);
        }
        // Le minuteur prend la place de la boule à neige quand ils étaient voisins.
        let step = Size::S.px().0 + GAP;
        if let Some(i) = self.widgets.iter().position(|w| w.kind == Kind::Neige) {
            let snow = self.widgets.remove(i);
            let beside = |w: &&mut Placed| {
                w.kind == Kind::Focus
                    && w.size == Size::S
                    && (w.top, w.right) == (snow.top, snow.right + step)
            };
            if let Some(w) = self.widgets.iter_mut().find(beside) {
                (w.size, w.right) = (Size::M, snow.right);
            }
        }
    }

    /// Version 4 : nouvelle scène pour qui avait gardé celle de départ, et widget de nettoyage.
    fn livelier(&mut self) {
        let scene = &mut self.look.scene;
        if (scene.scene, scene.palette) == (0, ACCENT_PALETTE) {
            (scene.scene, scene.palette) = (TIDE, COVER_PALETTE);
        }
        if self.widgets.iter().all(|w| w.kind != Kind::Nettoyage) {
            let spot = free_spot(&self.widgets, Kind::Nettoyage, Size::M, (1920, 1030));
            self.widgets.push(spot);
        }
    }

    /// Ramène chaque valeur dans ses limites, même si le fichier a été modifié à la main.
    pub fn tidy(&mut self) {
        let fix = |v: f32, a: f32, b: f32, or: f32| if v.is_finite() { v.clamp(a, b) } else { or };
        self.pins = Pins::new(std::mem::take(&mut self.pins)).ids().to_vec();
        self.look.icon = self.look.icon.clamp(36, 72);
        self.look.zoom = fix(self.look.zoom, 1.0, 2.0, 1.2);
        self.look.scene.form = fix(self.look.scene.form, 0.0, 1.0, 0.5);
        self.gain = fix(self.gain, 0.3, 1.8, 1.0);
        self.smooth = fix(self.smooth, 0.0, 1.0, 0.6);
        self.eq = self.eq.map(|v| fix(v, 0.0, 2.0, 1.0));
        self.fps = self.fps.clamp(15, 60);
        self.island_x = self.island_x.clamp(-4000, 4000);
        self.focus_minutes = self.focus_minutes.clamp(1, 600);
        self.widgets.truncate(24);
        self.zones.truncate(6);
        self.reminders.truncate(MAX_ITEMS);
        self.countdowns.truncate(MAX_ITEMS);
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::temp_dir;

    #[test]
    fn passage_au_style_sobre() {
        let place = |kind, right| Placed {
            kind,
            size: Size::S,
            right,
            top: 576,
        };
        let mut s = Settings {
            widgets: vec![place(Kind::Focus, 214), place(Kind::Neige, 30)],
            ..Default::default()
        };
        (s.look.glass, s.look.accent) = (GlassStyle::Halo, Accent::Windows);
        (s.look.icon, s.look.zoom) = (36, 1.0);
        s.sober();
        assert_eq!(s.look.accent, Accent::Choisi(AMBER));
        assert_eq!(
            (s.look.glass, s.look.icon, s.look.zoom),
            (GlassStyle::Fume, 36, 1.0)
        );
        assert_eq!(s.widgets.len(), 1);
        assert_eq!((s.widgets[0].size, s.widgets[0].right), (Size::M, 30));
    }

    #[test]
    fn aller_retour_et_fichier_abime() {
        let dir = temp_dir("settings");
        let path = dir.join("dock.json");
        assert_eq!(Settings::load(&path).unwrap(), None);
        for (name, look) in profiles() {
            let s = Settings {
                pins: vec!["a".into(), "b".into()],
                profile: name.into(),
                look,
                ..Default::default()
            };
            s.save(&path).unwrap();
            assert_eq!(Settings::load(&path).unwrap(), Some(s));
        }
        std::fs::write(&path, b"{\"pins\":3}").unwrap();
        assert_eq!(Settings::load(&path).unwrap(), None);
        assert!(dir.join("dock.illisible").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ancien_fichier_et_valeurs_hors_limites() {
        let dir = temp_dir("settings-1");
        let path = dir.join("dock.json");
        let old = r#"{"schema_version":1,"pins":["x"],"animations":"on","dodge":false}"#;
        std::fs::write(&path, old).unwrap();
        let s = Settings::load(&path).unwrap().unwrap();
        assert!(s.pins == ["x"] && !s.dodge && !s.hide_taskbar && s.widgets.len() == 7);
        std::fs::write(
            &path,
            r#"{"schema_version":2,"fps":9000,"look":{"icon":5000,"zoom":-3}}"#,
        )
        .unwrap();
        let s = Settings::load(&path).unwrap().unwrap();
        assert_eq!((s.fps, s.look.icon, s.look.zoom), (60, 72, 1.0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
