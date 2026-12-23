//! Le dock : ce qu'il contient, comment il bouge et répond aux clics. Porte aussi la boucle
//! principale, qui confie le reste du bureau à `desk`.

use crate::desk::{self, Desk};
use crate::draw::{self, Clock, Glass, Icon, Sizes, Theme};
use crate::genie::Genie;
use crate::google::{self, Ask, News};
use crate::grid::{self, Grid};
use crate::menu::{self, Entry, Menu};
use crate::preview::{self, Preview};
use crate::toast::Message;
use crate::ui::{Act, Clean, Ctx, View, font, sketch};
use crate::world::{Job, Stage, Timer, World};
use core_portable::bridge::Target;
use core_portable::catalog::{Catalog, stem};
use core_portable::clean;
use core_portable::command::Command;
use core_portable::date::Moment;
use core_portable::dock::{Pins, Slot, Zoom, layout};
use core_portable::glyphs::Glyph;
use core_portable::google::Mail;
use core_portable::paint::{Canvas, Image, Mask, Rect};
use core_portable::pinned;
use core_portable::restore;
use core_portable::settings::{Animations, Countdown, Reminder, Settings};
use core_portable::weather::sky;
use core_portable::widgets::{Kind, Size};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sys_windows::apps::{Com, installed};
use sys_windows::background;
use sys_windows::google::{Action, Block};
use sys_windows::popup::Input;
use sys_windows::screen::{self, Bounds, Screen};
use sys_windows::shell::{self, Tool};
use sys_windows::taskbar::{self, WindowsDesktop};
use sys_windows::window::{
    DockWindow, Event, Hotkey, SingleInstance, Surface, TIMER_ANIM, TIMER_CITY, TIMER_CLOCK,
    TIMER_HIDE, TIMER_LATE, TIMER_PEEK, TIMER_PREVIEW, TIMER_PREVIEW_END, TIMER_SAVE, TIMER_TICK,
    TIMER_TOAST, Wake, pump, wait_frame,
};
use sys_windows::windows_list::{Window, active_desktop, foreground, open_windows};
use sys_windows::{capture, data_dir, launch, personal, system, text, typing, wallpaper};

type Outcome<T> = Result<T, Box<dyn Error>>;

/// Le grossissement ajoute au plus cette part d'icône à la longueur du dock.
const EXTRA_ICONS: f32 = 2.0;
const BOUNCE_SECONDS: f32 = 0.6;
const BOUNCE_LIMIT: f32 = 5.0;
const DRAG_PIXELS: i32 = 6;

struct App {
    /// Identité du catalogue, ou chemin du programme s'il y est inconnu.
    id: String,
    name: String,
    /// De la plus récente à la plus ancienne.
    windows: Vec<Window>,
    pinned: bool,
    launched: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// Bouton qui ouvre la grille.
    Grid,
    App(usize),
    Separator,
    Weather,
    Clock,
    /// Flèche : ce qui tourne sans fenêtre.
    Background,
    Trash,
    /// Veille, redémarrage et arrêt.
    Power,
}

#[derive(Clone)]
enum Choice {
    Open(String),
    Show(Window),
    CloseAll(String),
    Pin(String, bool),
    Reveal(String),
    Tool(Tool),
    Admin(String),
    /// Outils de Windows et arrêt du PC.
    Tools,
    /// Demande confirmation avant `Choice::Tool`.
    Sure(Tool),
    AskEnd(String),
    End(String),
    /// Programmes à arrêter, avec le nom de leur application.
    AskStop(String, Vec<u32>),
    Stop(Vec<u32>),
    /// Montre la barre de Windows un moment.
    Peek,
    Nothing,
    /// Action commune à tout le logiciel.
    Do(Act),
}

struct Press {
    id: String,
    /// Point d'appui, dans la surface.
    start: (i32, i32),
    dragging: bool,
}

struct Dock {
    com: Com,
    window: DockWindow,
    screen: Screen,
    sizes: Sizes,
    theme: Theme,
    settings: Settings,
    settings_path: PathBuf,
    catalog: Catalog,
    pins: Pins,
    apps: Vec<App>,
    icons: HashMap<String, Icon>,
    trash: Icon,
    grid_icon: Icon,
    clock: Clock,
    menu: Option<Menu<Choice>>,
    grid: Option<Box<Grid>>,
    preview: Option<Preview>,
    /// Le même clic ne doit pas fermer puis rouvrir la grille.
    grid_closed: bool,
    /// Fenêtre déjà reconnue : processus et identité, pour ne pas la réexaminer.
    known: HashMap<Window, (u32, String, String)>,
    active: Option<Window>,
    parts: Vec<Part>,
    slots: Vec<Slot>,
    places: Vec<(f32, f32)>,
    glass: Image,
    surface: Surface,
    label: Option<(Part, Mask)>,
    cursor: Option<(i32, i32)>,
    /// Dernière abscisse du curseur, le centre du dock étant 0.
    last_x: f32,
    press: Option<Press>,
    animate: bool,
    /// Avancement du grossissement et de l'effacement, de 0 à 1.
    zoom: f32,
    hidden: f32,
    /// Une fenêtre touche le dock ; une fenêtre couvre tout l'écran.
    touched: bool,
    /// Le contenu a changé sans que rien ne bouge : à redessiner une fois.
    stale: bool,
    /// Le relevé de la seconde est déjà prévu : le relancer le repousserait sans fin.
    ticking: bool,
    covered: bool,
    /// Windows a annoncé un plein écran.
    announced: bool,
    /// Vérifications encore prévues après un changement de fenêtre.
    checks: u32,
    last_front: Option<Window>,
    /// Le bureau, quand il est actif.
    desktop: Option<Window>,
    /// Fenêtres qui demandent l'attention.
    calls: HashSet<Window>,
    /// La barre de Windows est montrée pour un moment.
    peeking: bool,
    menu_at: (i32, i32),
    /// Garde le dock visible un moment après le départ du curseur.
    held: bool,
    quit: bool,
    world: World,
    desk: Desk,
    genie: Option<Genie>,
    /// Dernière place connue de chaque fenêtre visible, pour l'effet de réduction.
    frames: HashMap<Window, Bounds>,
    weather: Option<Image>,
    state_dir: PathBuf,
    /// Un gardien suit déjà ce programme : deux se gêneraient.
    guarded: bool,
    messages: Vec<Message>,
    /// Bande sensible au bas de l'écran, sur toute sa largeur.
    edge: Surface,
    /// Nouvelle version prête, en attente d'un bon moment.
    update: Option<sys_windows::update::Ready>,
}

pub fn run() -> Outcome<()> {
    let Some(_only) = SingleInstance::acquire() else {
        return Err("il est déjà ouvert".into());
    };
    let mut dock = Dock::new()?;
    dock.window.at_session_end(|| {
        if let Some(dir) = data_dir() {
            // Windows se ferme : aucun autre recours, et le gardien réessaiera.
            let _ = restore::restore(&WindowsDesktop, &dir.join("state"));
        }
    });
    dock.window.hotkey(Hotkey::Panic, true);
    dock.window.hotkey(Hotkey::Finder, dock.settings.finder_key);
    if dock.settings.hide_taskbar {
        dock.taskbar(true);
    }
    typing::enable(dock.settings.desk_type);
    dock.follow_pins()?;
    personal::watch_pins();
    dock.sync_desk(true)?;
    dock.world.weather(&dock.settings, true);
    dock.window.show();
    dock.held = true;
    dock.window.set_timer(TIMER_HIDE, 4000);
    dock.window.set_timer(TIMER_CLOCK, 1000);
    dock.draw();
    let version = env!("CARGO_PKG_VERSION");
    if sys_windows::update::just_updated(version) {
        dock.say("Lucarne est à jour", format!("Version {version}"));
    }
    let mut last = Instant::now();
    let mut had_grid = false;
    while !dock.quit {
        let moving = dock.moving() || dock.popups_moving();
        let Some(events) = pump(!moving) else { break };
        if !moving {
            last = Instant::now();
        }
        let mut redraw = dock.moving() || std::mem::take(&mut dock.stale);
        for e in events {
            redraw |= !matches!(
                e,
                Event::Popup(..)
                    | Event::Wake(_)
                    | Event::Timer(TIMER_ANIM | TIMER_TICK | TIMER_SAVE | TIMER_CITY)
            );
            dock.handle(e)?;
        }
        let elapsed = last.elapsed().as_secs_f32().min(1.0 / 30.0);
        last = Instant::now();
        if redraw {
            dock.step(elapsed);
            dock.draw();
        }
        let grid_open = dock.grid.is_some();
        if had_grid && !grid_open {
            sys_windows::memory::give_back();
        }
        had_grid = grid_open;
        dock.popups_frame(elapsed);
        if dock.moving() || dock.popups_moving() {
            wait_frame();
        }
    }
    dock.settings.save(&dock.settings_path)?;
    // Retire le marqueur : le gardien s'arrête alors de lui-même.
    restore::restore(&WindowsDesktop, &dock.state_dir)?;
    Ok(())
}

/// Dessine sur le fond d'écran, dans un fichier BMP, sans rien montrer.
/// `what` : position du curseur, `menu`, `grille` ou `grille:recherche`.
#[cfg(feature = "snapshot")]
pub fn snapshot(path: &str, what: &str) -> Outcome<()> {
    let mut dock = Dock::new()?;
    dock.touched = false;
    if let Some(kind) = what.strip_prefix("bureau") {
        return desk_picture(dock, path, kind.trim_start_matches(':'));
    }
    if let Ok(x) = what.parse::<i32>() {
        dock.cursor = Some((dock.surface.w as i32 / 2 + x, dock.surface.h as i32 - 50));
        dock.zoom = 1.0;
        dock.draw();
        dock.update_label();
    }
    dock.draw();
    let at = dock.origin();
    if what == "menu" || what == "fond" || what == "arret" {
        dock.cursor = Some((dock.surface.w as i32 / 2 - 350, dock.surface.h as i32 - 50));
        if what == "arret" {
            dock.open_menu(Dock::power_entries(), dock.above(Some(Part::Power)))?;
        } else if what == "fond" {
            dock.background_menu()?;
        } else {
            dock.dock_menu()?;
        }
        let (s, t) = (&dock.sizes, &dock.theme);
        if let Some(m) = &mut dock.menu {
            m.input(Input::Key(sys_windows::popup::Key::Down));
            m.frame(1.0, false, s, t);
            let (surface, at) = m.picture();
            return save_picture(&dock.com, &dock.screen, surface, at, path);
        }
    }
    if let Some(query) = what.strip_prefix("grille") {
        let start = Instant::now();
        dock.open_grid()?;
        let opened = start.elapsed();
        let (s, t) = (&dock.sizes, &dock.theme);
        if let Some(g) = &mut dock.grid {
            query.chars().skip(1).for_each(|c| {
                g.input(Input::Char(c));
            });
            g.frame(&dock.com, 1.0, false, s, t);
            let first = start.elapsed();
            while g.moving() {
                g.frame(&dock.com, 1.0, false, s, t);
            }
            let full = start.elapsed();
            g.input(Input::Wheel(-120));
            while g.moving() {
                g.frame(&dock.com, 1.0, false, s, t);
            }
            g.input(Input::Wheel(120));
            let scroll = Instant::now();
            g.frame(&dock.com, 1.0, false, s, t);
            println!(
                "création {opened:?}, première image {first:?}, icônes {full:?}, défilement {:?}",
                scroll.elapsed()
            );
            let (surface, at) = g.picture();
            return save_picture(&dock.com, &dock.screen, surface, at, path);
        }
    }
    save_picture(&dock.com, &dock.screen, &mut dock.surface, at, path)
}

/// Tout le bureau sur une image. `kind` : `ile`, `controle`, `reglages-N`, `recherche-texte`,
/// `message`, `profil-N` ou `scene-N`, séparés par des virgules.
#[cfg(feature = "snapshot")]
fn desk_picture(mut dock: Dock, path: &str, kind: &str) -> Outcome<()> {
    use core_portable::paint::over;
    // Jamais écrits : seuls le dock et les panneaux de cette image les voient.
    dock.settings.wallpaper_before = Some(String::new());
    dock.world.track = Some(sys_windows::media::Track::example());
    dock.world.source_name = "Brave".into();
    dock.world.active = "Brave".into();
    dock.world.forecast = Some(core_portable::weather::Forecast {
        now: 11,
        code: 2,
        hours: vec![(16, 12), (18, 10), (20, 9), (22, 8), (0, 7)],
        days: vec![
            (2, core_portable::weather::Sky::Rain, 7, 12),
            (3, core_portable::weather::Sky::Clear, 4, 10),
            (4, core_portable::weather::Sky::Snow, -1, 3),
        ],
    });
    dock.settings.city = Some(core_portable::weather::City {
        name: "Ville d'essai".into(),
        lat: 0,
        lon: 0,
    });
    dock.world.level = Some((0.62, false));
    dock.world.app_level = Some((0.85, false));
    let parts: Vec<&str> = kind.split(',').collect();
    let number = |name: &str| {
        let p = parts.iter().find_map(|p| p.strip_prefix(name))?;
        p.parse::<usize>().ok()
    };
    if let Some(i) = number("profil-") {
        dock.settings.look = core_portable::settings::profiles()[i].1;
    }
    if parts.contains(&"grands") || parts.contains(&"autres") {
        use core_portable::widgets::free_spot;
        let kinds: &[(Kind, Size)] = if parts.contains(&"grands") {
            &[
                (Kind::Meteo, Size::L),
                (Kind::Lecture, Size::L),
                (Kind::Calendrier, Size::L),
                (Kind::Systeme, Size::L),
                (Kind::Mondiales, Size::L),
                (Kind::Focus, Size::L),
                (Kind::Rappels, Size::L),
                (Kind::Photos, Size::L),
            ]
        } else {
            &[
                (Kind::Horloge, Size::M),
                (Kind::Mondiales, Size::M),
                (Kind::Rebours, Size::M),
                (Kind::Rappels, Size::M),
                (Kind::Focus, Size::M),
                (Kind::Batteries, Size::S),
                (Kind::Photos, Size::S),
                (Kind::Meteo, Size::M),
                (Kind::Calendrier, Size::M),
                (Kind::Systeme, Size::M),
                (Kind::Rebours, Size::S),
                (Kind::Lecture, Size::S),
            ]
        };
        dock.settings.widgets.clear();
        for (k, s) in kinds {
            let p = free_spot(&dock.settings.widgets, *k, *s, (1920, 1000));
            dock.settings.widgets.push(p);
        }
        let now = dock.world.now;
        dock.settings.reminders = vec![
            Reminder {
                text: "Appeler Lou".into(),
                at: Some(now.minutes() + 90),
                done: false,
                told: false,
            },
            Reminder {
                text: "Acheter du pain".into(),
                at: None,
                done: false,
                told: false,
            },
        ];
        dock.settings.countdowns = vec![Countdown {
            name: "Vacances".into(),
            day: now.days() + 24,
            told: false,
        }];
        dock.world.load_photo();
        if let Ok(Job::Photo(p)) = dock.world.jobs.recv_timeout(Duration::from_secs(5)) {
            dock.world.photo_read(p);
        }
        dock.world.focus = Some(Timer::Paused(Duration::from_secs(1112)));
    }
    if parts.contains(&"comptes") || parts.contains(&"comptes-vides") {
        dock.world.google = crate::google::Google::default();
        if parts.contains(&"comptes") {
            dock.world.google = crate::google::example(dock.world.now);
            for p in &parts {
                dock.world.google.pretend(p);
            }
        }
        dock.settings.widgets.clear();
        for kind in [Kind::Mails, Kind::Drive] {
            for size in [Size::S, Size::M, Size::L] {
                let all = &dock.settings.widgets;
                let p = core_portable::widgets::free_spot(all, kind, size, (1920, 1000));
                dock.settings.widgets.push(p);
            }
        }
    }
    dock.refresh_screen()?;
    dock.world.active = "Brave".into();
    let mut out = wallpaper::piece(&dock.com, dock.screen.full, dock.screen.full, 1);
    if let Some(i) = number("scene-") {
        let mut small = Image::new(out.w, out.h);
        let wall = sys_windows::wallpaper::whole(dock.screen.full);
        let over = !parts.contains(&"seule");
        let mut scenes = core_portable::scenes::Scenes::default();
        dock.settings.look.scene.scene = i;
        dock.settings.look.scene.palette = i % 10;
        let track = sys_windows::media::Track::example();
        let colors = match i % 10 {
            9 => core_portable::scenes::cover_palette(track.colors),
            p => core_portable::scenes::palette(p, dock.theme.accent),
        };
        let start = Instant::now();
        for t in 0..60 {
            let bands = std::array::from_fn(|b| {
                let b = b as f32;
                ((b * 0.35 + t as f32 * 0.21).sin() * 0.5 + 0.5) * (1.0 - b / 90.0) * 0.8
            });
            let beat = if t % 12 == 0 { 1.0 } else { 0.4 };
            let style = &dock.settings.look.scene;
            scenes.draw(
                &mut small.canvas(),
                style,
                colors,
                over.then_some(&wall),
                core_portable::scenes::Beat {
                    bands: &bands,
                    beat,
                    elapsed: 0.05,
                },
            );
        }
        println!("{:?} par image", start.elapsed() / 60);
        out.px.copy_from_slice(&small.px);
    }
    if parts.contains(&"menage") {
        dock.world.cleaner = crate::world::Cleaner {
            stage: if parts.contains(&"confirmer") {
                Stage::Asking
            } else {
                Stage::Ready
            },
            sizes: [
                812 << 20,
                2300 << 20,
                640 << 20,
                415 << 20,
                58 << 20,
                120 << 20,
            ],
            open: vec!["Brave", "Discord"],
        };
        for size in [Size::L, Size::S] {
            let p = core_portable::widgets::free_spot(
                &dock.settings.widgets,
                Kind::Nettoyage,
                size,
                (1920, 1000),
            );
            dock.settings.widgets.push(p);
        }
    }
    if parts.contains(&"sans-image")
        && let Some(t) = &mut dock.world.track
    {
        t.cover = None;
        let id = "com.squirrel.Discord.Discord";
        let m = draw::stand_in(&dock.com, id, "Discord");
        dock.world.stand_in(m);
        dock.world.dress();
    }
    // Fenêtre d'une lecture, relue depuis un fichier : rien ne s'affiche à l'écran.
    if let Some(file) = parts.iter().find_map(|p| p.strip_prefix("fenetre=")) {
        let title = std::fs::read_to_string(format!("{file}.txt")).unwrap_or_default();
        let title = title.trim();
        let shot = sys_windows::wic::from_file(Path::new(file), 1590, 926)?;
        println!("temps {:?}", capture::study(&shot, title, title.is_empty()));
        if let (Some(t), Some(m)) = (&mut dock.world.track, crate::world::video_cover(title)) {
            println!("miniature {} x {}", m.w, m.h);
            (t.title, t.artist, t.cover) = (title.into(), String::new(), None);
            dock.world.stand_in(m);
            dock.world.dress();
        }
    }
    if parts.contains(&"sans-ville") {
        dock.settings.city = None;
    }
    let bottom = dock.screen.work[3] - (dock.sizes.bar + dock.sizes.margin + 16.0) as i32;
    let icon = draw::app_image(&dock.com, "x", "Nouvelle appli", 54);
    let (desk, x) = dock.split();
    if parts.contains(&"message") {
        let m = Message {
            title: "Nouvelle appli".into(),
            text: "Nouvelle application installée".into(),
            icon: Some(icon),
            glyph: Glyph::Clock,
            button: Some(("Garder dans le dock", Act::Close)),
        };
        desk.notify(x, m, bottom)?;
    }
    if parts.contains(&"ile")
        && let Some(i) = &mut desk.island
    {
        i.open = true;
    }
    if parts.contains(&"controle") {
        desk.control = Some(crate::control::Control::new(x, x.screen.work[1])?);
    }
    if let Some(i) = number("reglages-") {
        desk.options = Some(crate::options::Options::new(x, i, None)?);
    }
    let text = parts.iter().find_map(|p| p.strip_prefix("recherche-"));
    if text.is_some() {
        desk.finder = Some(crate::finder::Finder::new(x, parts.contains(&"villes"))?);
    }
    if let (Some(f), Some(t)) = (&mut dock.desk.finder, text) {
        f.write(t, &dock.catalog, dock.world.now);
    }
    dock.animate = false;
    let start = Instant::now();
    let (desk, x) = dock.split();
    (desk.covered, desk.buried) = (false, false);
    desk.widgets.touch_all();
    desk.frame(x, 1.0);
    println!("dessin complet {:?}", start.elapsed());
    dock.touched = false;
    dock.hidden = 0.0;
    dock.draw();
    let at = dock.origin();
    let mut stamp = |s: &mut Surface, (left, top): (i32, i32)| {
        let (w, h) = (s.w, s.h);
        for (i, p) in s.pixels()[..w * h].iter().enumerate() {
            let (x, y) = (left + (i % w) as i32, top + (i / w) as i32);
            if x >= 0 && y >= 0 && (x as usize) < out.w && (y as usize) < out.h {
                let o = &mut out.px[y as usize * out.w + x as usize];
                *o = over(*o, *p);
            }
        }
    };
    if parts.contains(&"vivant") {
        // Les vrais panneaux, à manipuler pendant ce temps, sans toucher au Lucarne installé.
        let end = Instant::now() + Duration::from_secs(number("duree-").unwrap_or(20) as u64);
        dock.desk.widgets.touch_all();
        while Instant::now() < end {
            for e in pump(false).unwrap_or_default() {
                if let Event::Popup(id, i) = e {
                    if !matches!(i, Input::Move(..) | Input::Over(..)) {
                        println!("{i:?}");
                    }
                    dock.popup_input(id, i)?;
                }
                if let Event::Wake(w) = e {
                    dock.wake(w)?;
                }
            }
            let (desk, x) = dock.split();
            desk.widgets.frame(x, 0.016);
            wait_frame();
        }
        println!(
            "message affiché : {}, en attente : {:?}",
            dock.desk.toast.is_some(),
            dock.messages
                .iter()
                .map(|m| (&m.title, &m.text))
                .collect::<Vec<_>>()
        );
        return Ok(());
    }
    let desk = &mut dock.desk;
    for p in desk.widgets.panels() {
        let (s, at) = p.picture();
        stamp(s, at);
    }
    stamp(&mut dock.surface, at);
    let panels = [
        desk.bar.as_mut().map(|b| &mut b.panel),
        desk.island.as_mut().map(|b| &mut b.panel),
        desk.toast.as_mut().map(|b| &mut b.panel),
        desk.control.as_mut().map(|b| &mut b.panel),
        desk.options.as_mut().map(|b| &mut b.panel),
        desk.finder.as_mut().map(|b| &mut b.panel),
    ];
    for p in panels.into_iter().flatten() {
        let (s, at) = p.picture();
        stamp(s, at);
    }
    sys_windows::wic::save_png(Path::new(path), &out)?;
    Ok(())
}

#[cfg(feature = "snapshot")]
fn save_picture(
    com: &Com,
    screen: &Screen,
    s: &mut Surface,
    (x, y): (i32, i32),
    path: &str,
) -> Outcome<()> {
    let (w, h) = (s.w, s.h);
    let area = [x, y, x + w as i32, y + h as i32];
    let mut out = sys_windows::wallpaper::piece(com, screen.full, area, 1);
    for (o, p) in out.px.iter_mut().zip(s.pixels()) {
        *o = core_portable::paint::over(*o, *p);
    }
    let size = (w * h * 4) as u32;
    let header = [
        54 + size,
        0,
        54,
        40,
        w as u32,
        (-(h as i32)) as u32,
        1 | 32 << 16,
    ];
    let mut file = b"BM".to_vec();
    for v in header.into_iter().chain([0, size, 0, 0, 0, 0]) {
        file.extend(v.to_le_bytes());
    }
    out.px.iter().for_each(|p| file.extend(p.to_le_bytes()));
    std::fs::write(path, file)?;
    Ok(())
}

impl Dock {
    fn new() -> Outcome<Self> {
        screen::use_real_pixels();
        let com = Com::new()?;
        let window = DockWindow::new(&com)?;
        let settings_path = data_dir()
            .ok_or("dossier de données introuvable")?
            .join("dock.json");
        let mut catalog = Catalog::default();
        catalog.refresh(installed(&com)?);
        let settings = match Settings::load(&settings_path)? {
            Some(s) => s,
            None => {
                let s = Settings {
                    pins: taskbar_pins(&com, &catalog),
                    ..Settings::default()
                };
                s.save(&settings_path)?;
                s
            }
        };
        let screen = screen::primary();
        let sizes = Sizes::new(screen.scale, &settings.look);
        let theme = Theme::read(&com, &screen, &settings.look);
        let world = World::new(&com, &settings);
        let edge = edge(&screen)?;
        let mut dock = Self {
            trash: draw::load_trash(&com, &sizes),
            grid_icon: draw::logo_icon(&sizes),
            clock: Clock::now(&sizes),
            menu: None,
            grid: None,
            preview: None,
            grid_closed: false,
            theme,
            pins: Pins::new(settings.pins.iter().cloned()),
            com,
            window,
            screen,
            sizes,
            settings,
            settings_path,
            catalog,
            apps: vec![],
            icons: HashMap::new(),
            known: HashMap::new(),
            active: None,
            parts: vec![],
            slots: vec![],
            places: vec![],
            glass: Image::default(),
            surface: Surface::new(1, 1)?,
            label: None,
            cursor: None,
            last_x: 0.0,
            press: None,
            animate: false,
            zoom: 0.0,
            hidden: 0.0,
            touched: false,
            stale: true,
            ticking: false,
            covered: false,
            announced: false,
            checks: 0,
            last_front: None,
            desktop: None,
            calls: HashSet::new(),
            peeking: false,
            menu_at: (0, 0),
            held: false,
            quit: false,
            world,
            desk: Desk::default(),
            genie: None,
            frames: HashMap::new(),
            weather: None,
            state_dir: data_dir()
                .ok_or("dossier de données introuvable")?
                .join("state"),
            messages: vec![],
            edge,
            update: None,
            guarded: std::env::args().any(|a| a == "--guarded"),
        };
        dock.apply_animations();
        dock.repair_pins()?;
        dock.refresh_windows()?;
        Ok(dock)
    }

    fn apply_animations(&mut self) {
        self.animate = match self.settings.animations {
            Animations::Windows => screen::animations_enabled(),
            Animations::On => true,
            Animations::Off => false,
        };
    }

    // ---- contenu -------------------------------------------------------------------------

    /// Une application mise à jour dans un nouveau dossier garde sa place.
    fn repair_pins(&mut self) -> Outcome<()> {
        let mut changed = false;
        for (i, id) in self.pins.ids().to_vec().into_iter().enumerate() {
            if !Path::new(&id).exists()
                && let Some(new) = self.catalog.moved(&id)
            {
                self.pins.remove(&id);
                self.pins.insert(new, i);
                changed = true;
            }
        }
        if changed { self.save() } else { Ok(()) }
    }

    /// Accorde le dock aux épingles de Windows, si elles ont changé.
    fn follow_pins(&mut self) -> Outcome<()> {
        if !self.settings.follow_pins {
            return Ok(());
        }
        let now = taskbar_pins(&self.com, &self.catalog);
        if now.is_empty() || now == self.settings.seen_pins {
            return Ok(());
        }
        let pins = pinned::follow(self.pins.ids(), &self.settings.seen_pins, &now);
        self.pins = Pins::new(pins);
        self.settings.seen_pins = now;
        self.save()?;
        self.refresh_windows()?;
        self.settle();
        Ok(())
    }

    fn refresh_windows(&mut self) -> Outcome<()> {
        let open = open_windows();
        self.known.retain(|w, _| open.contains(w));
        let mut groups: Vec<(String, String, Vec<Window>)> = Vec::new();
        for w in &open {
            let pid = w.process();
            let (_, id, name) = match self.known.get(w) {
                Some(k) if k.0 == pid => k.clone(),
                _ => {
                    let (aumid, exe) = w.owner();
                    let found = match self.catalog.owner(aumid.as_deref(), &exe) {
                        Some(app) => (pid, app.id.clone(), app.name.clone()),
                        None if exe.is_empty() => continue,
                        None => (pid, exe.clone(), stem(&exe).to_owned()),
                    };
                    self.known.insert(*w, found.clone());
                    found
                }
            };
            match groups.iter_mut().find(|g| g.0 == id) {
                Some(g) => g.2.push(*w),
                None => groups.push((id, name, vec![*w])),
            }
        }
        let mut old = std::mem::take(&mut self.apps);
        let mut add = |id: &str, name: &str, windows: Vec<Window>, pinned: bool| {
            let launched = old
                .iter_mut()
                .find(|a| a.id == id)
                .and_then(|a| a.launched.take());
            self.apps.push(App {
                id: id.into(),
                name: name.into(),
                // La fenêtre attendue est là : l'icône finit son saut puis s'arrête.
                launched: launched.filter(|_| windows.is_empty()),
                windows,
                pinned,
            });
        };
        for id in self.pins.ids() {
            let at = groups.iter().position(|g| g.0 == *id);
            let windows = at.map(|i| groups.remove(i).2).unwrap_or_default();
            // Une épingle dont l'application est désinstallée disparaît du dock.
            let name = match self.catalog.name(id) {
                Some(n) => n,
                None if Path::new(id).exists() || !windows.is_empty() => stem(id),
                None => continue,
            };
            add(id, name, windows, true);
        }
        // Les autres gardent leur ordre d'arrivée.
        let order: Vec<String> = old.iter().map(|a| a.id.clone()).collect();
        groups.sort_by_key(|g| order.iter().position(|id| *id == g.0).unwrap_or(usize::MAX));
        let mut add = |g: (String, String, Vec<Window>)| {
            self.apps.push(App {
                id: g.0,
                name: g.1,
                windows: g.2,
                pinned: false,
                launched: None,
            });
        };
        groups.into_iter().for_each(&mut add);

        let apps = &self.apps;
        self.icons.retain(|id, _| apps.iter().any(|a| a.id == *id));
        for a in apps {
            if !self.icons.contains_key(&a.id) {
                let icon = draw::load_icon(&self.com, &a.id, &a.name, &self.sizes);
                self.icons.insert(a.id.clone(), icon);
            }
        }
        self.frames.retain(|w, _| open.contains(w));
        for w in open.iter().filter(|w| !w.minimized()) {
            if let Some(f) = w.frame() {
                self.frames.insert(*w, f);
            }
        }
        let front = foreground();
        if open.contains(&front) {
            self.active = Some(front);
        } else if self
            .active
            .is_some_and(|w| !open.contains(&w) || w.minimized())
        {
            self.active = None;
        }
        let name = self.known.get(&front).map_or("", |k| k.2.as_str());
        let keyboard = system::keyboard();
        if self.world.active != name || self.world.keyboard != keyboard {
            self.world.active = name.into();
            self.world.keyboard = keyboard;
            self.desk.touch_bar();
        }
        self.window.follow_foreground();
        if self.last_front != Some(front) {
            // Un jeu prend parfois tout l'écran plus tard, sans l'annoncer.
            self.last_front = Some(front);
            self.checks = 4;
            self.window.set_timer(TIMER_LATE, 700);
        }
        let desktop = active_desktop(front);
        // Le bureau peut remonter un peu après être devenu actif.
        if desktop.is_some() || self.desktop.is_some() {
            self.desktop = desktop;
            self.desk.widgets.over_desktop(desktop);
        }
        self.calls.retain(|w| open.contains(w) && *w != front);
        self.arrange()?;
        self.look_around(&open, front);
        self.refresh_preview()
    }

    /// Recompose la suite d'éléments, et la surface si le dock a changé de longueur.
    fn arrange(&mut self) -> Outcome<()> {
        let s = self.sizes;
        self.parts.clear();
        self.parts.push(Part::Grid);
        let pinned = self.apps.iter().filter(|a| a.pinned).count();
        for i in 0..self.apps.len() {
            if i == pinned {
                self.parts.push(Part::Separator);
            }
            self.parts.push(Part::App(i));
        }
        if !self.apps.is_empty() {
            self.parts.push(Part::Separator);
        }
        self.parts
            .extend(self.weather.is_some().then_some(Part::Weather));
        // La barre du haut montre déjà l'heure : inutile de la répéter.
        let clock = !self.settings.bar;
        self.parts.extend(clock.then_some(Part::Clock));
        if clock || self.weather.is_some() {
            self.parts.push(Part::Separator);
        }
        self.parts.push(Part::Background);
        self.parts.push(Part::Trash);
        self.parts.push(Part::Power);
        self.slots.clear();
        self.slots.extend(self.parts.iter().map(|p| match p {
            Part::Grid | Part::App(_) | Part::Trash => s.app(),
            Part::Separator => s.separator(),
            Part::Weather => s.fixed(s.weather),
            Part::Clock => s.fixed(s.clock),
            Part::Background | Part::Power => s.fixed((s.icon * 0.55).round()),
        }));
        let rest: f32 = self.slots.iter().map(|x| x.width + s.gap).sum::<f32>() - s.gap;
        let longest = rest + EXTRA_ICONS * s.icon + 2.0 * (s.side() + s.shadow);
        // Largeur paire : le centre tombe entre deux pixels, au repos comme agrandi.
        let w = (longest / 2.0).ceil() as usize * 2;
        let h = (s.room + s.bar + s.margin) as usize;
        if (self.surface.w, self.surface.h) != (w, h) {
            self.surface = Surface::new(w, h)?;
            self.make_glass();
        }
        self.label = None;
        self.update_label();
        Ok(())
    }

    fn make_glass(&mut self) {
        self.stale = true;
        let (x, y) = self.origin();
        let y = y + self.sizes.room as i32;
        let (w, h) = (self.surface.w, self.sizes.bar as usize);
        self.glass = draw::glass(
            &self.com,
            &self.screen,
            (x, y, w, h),
            &self.theme,
            Glass::Dock,
        );
    }

    /// Coin haut gauche de la surface à l'écran.
    fn origin(&self) -> (i32, i32) {
        let w = self.screen.work;
        (
            (w[0] + w[2]) / 2 - self.surface.w as i32 / 2,
            w[3] - self.surface.h as i32,
        )
    }

    fn look_around(&mut self, open: &[Window], front: Window) {
        let length: f32 = self.slots.iter().map(|x| x.width + self.sizes.gap).sum();
        let middle = (self.screen.work[0] + self.screen.work[2]) / 2;
        let half = (length / 2.0 + self.sizes.side()) as i32;
        let bottom = self.screen.work[3] - self.sizes.margin as i32;
        let top = bottom - self.sizes.bar as i32;
        self.touched = open.iter().any(|w| {
            !w.minimized()
                && w.frame().is_some_and(|f| {
                    f[0] < middle + half && f[2] > middle - half && f[1] < bottom && f[3] > top
                })
        });
        let full = self.screen.full;
        let spared = self.screen.work[1] > full[1];
        let work = self.screen.work;
        // La plus haute fenêtre qui remplit l'écran compte aussi : une vidéo reste en plein
        // écran quand une petite fenêtre passe devant elle.
        let widest = open.iter().find(|w| {
            !w.minimized()
                && w.frame().is_some_and(|f| {
                    f[0] <= work[0] + 2
                        && f[1] <= work[1] + 2
                        && f[2] >= work[2] - 2
                        && f[3] >= work[3] - 2
                })
        });
        self.covered = front.fullscreen(full, spared)
            || widest.is_some_and(|w| {
                w.fullscreen(full, spared) || self.announced && *w == front && !w.maximized()
            });
        let buried = open.iter().any(|w| {
            !w.minimized()
                && w.frame().is_some_and(|f| {
                    f[0] <= work[0] && f[1] <= work[1] + 2 && f[2] >= work[2] && f[3] >= work[3] - 2
                })
        });
        if (self.desk.covered, self.desk.buried) != (self.covered, buried) {
            (self.desk.covered, self.desk.buried) = (self.covered, buried);
            let (desk, x) = self.split();
            desk.widgets.touch_all();
            desk.sync_visual(x);
            // Tout de suite : si plus rien ne bouge, aucune image ne viendra cacher la barre.
            desk.frame(x, 0.0);
            self.arm();
        }
        if !self.covered {
            self.window.keep_above();
        }
    }

    fn refresh_screen(&mut self) -> Outcome<()> {
        let screen = screen::primary();
        let sizes = Sizes::new(screen.scale, &self.settings.look);
        if (sizes.k, sizes.icon, sizes.zoom) != (self.sizes.k, self.sizes.icon, self.sizes.zoom) {
            self.sizes = sizes;
            self.surface = Surface::new(1, 1)?;
            self.icons.clear();
            self.clock = Clock::now(&self.sizes);
            self.trash = draw::load_trash(&self.com, &self.sizes);
        }
        self.edge = edge(&screen)?;
        self.screen = screen;
        draw::forget_wall();
        self.theme = Theme::read(&self.com, &self.screen, &self.settings.look);
        self.grid_icon = draw::logo_icon(&self.sizes);
        self.draw_weather();
        // Dessinés pour l'ancien écran : ils se rouvriront à la bonne taille.
        (self.menu, self.grid, self.preview) = (None, None, None);
        self.apply_animations();
        self.refresh_windows()?;
        self.make_glass();
        self.sync_desk(true)
    }

    // ---- reste du bureau -------------------------------------------------------------------

    fn split(&mut self) -> (&mut Desk, Ctx<'_>) {
        let x = Ctx {
            com: &self.com,
            screen: &self.screen,
            sizes: &self.sizes,
            theme: &self.theme,
            settings: &self.settings,
            world: &self.world,
            animate: self.animate,
        };
        (&mut self.desk, x)
    }

    fn sync_desk(&mut self, fresh: bool) -> Outcome<()> {
        if self.settings.widgets_on && self.settings.widgets.iter().any(|w| w.kind == Kind::Photos)
        {
            self.world.load_photo();
        }
        let (desk, x) = self.split();
        desk.sync(x, fresh)?;
        self.arm();
        Ok(())
    }

    fn draw_weather(&mut self) {
        let f = self.world.forecast.as_ref().map(|f| (f.now, f.code));
        let night = !(7..21).contains(&self.world.now.hour);
        let height = self.sizes.icon / self.sizes.k;
        self.weather = f.filter(|_| self.settings.online).map(|(now, code)| {
            let (_, x) = self.split();
            sketch(x, 66.0, height, |ui| {
                ui.weather(sky(code).0, night, 4.0, height / 2.0 - 11.0, 22.0);
                let f = font(15.0).bold().right();
                ui.text(&format!("{now}°"), 63.0, height / 2.0 - 0.5, f);
            })
        });
    }

    /// Relance les minuteries utiles ; sans rien à animer, aucune ne tourne.
    fn arm(&mut self) {
        let w = &self.desk.widgets;
        let live = !self.desk.buried
            && (w.has(&[Kind::Horloge, Kind::Systeme])
                || w.has(&[Kind::Lecture]) && self.world.playing());
        let wanted = live
            || self.world.resting()
            || self.world.watching()
            || self.desk.island_open()
            || matches!(self.world.focus, Some(Timer::Running(_)));
        if wanted && !std::mem::replace(&mut self.ticking, true) {
            self.window.set_timer(TIMER_TICK, 1000);
        }
        let music = self.desk.island.is_some() && self.world.playing() && !self.desk.covered;
        if self.animate && (music || !self.desk.buried && w.snowing()) {
            let open = self.desk.island_open();
            self.window
                .set_timer(TIMER_ANIM, if open { 33 } else { 50 });
        }
    }

    /// Fenêtres ouvertes de ce programme, donné par son nom de fichier.
    fn windows_of<'a>(&'a self, source: &str) -> impl Iterator<Item = (&'a App, Window)> {
        let name = source.rsplit('\\').next().unwrap_or(source).to_lowercase();
        let all = self.apps.iter();
        all.flat_map(|a| a.windows.iter().map(move |w| (a, *w)))
            .filter(move |(_, w)| {
                let exe = w.owner().1.to_lowercase();
                name.ends_with(".exe") && exe.rsplit('\\').next() == Some(name.as_str())
            })
    }

    /// Identité et nom de l'application qui joue.
    fn player(&self, source: &str) -> (String, String) {
        if let Some((a, _)) = self.windows_of(source).next() {
            return (a.id.clone(), a.name.clone());
        }
        self.catalog.owner(Some(source), source).map_or_else(
            || (source.to_owned(), stem(source).to_owned()),
            |a| (a.id.clone(), a.name.clone()),
        )
    }

    /// Retrouve le son de l'application qui joue.
    fn find_app_sound(&mut self) {
        let mut names = vec![];
        if let Some(t) = &self.world.track {
            let (id, _) = self.player(&t.source);
            let same = self.apps.iter().filter(|a| a.id == id);
            let open = same.flat_map(|a| a.windows.iter().map(|w| w.owner().1));
            names.extend(open.chain([t.source.clone()]).filter_map(|p| {
                let name = p.rsplit('\\').next()?.to_lowercase();
                name.ends_with(".exe").then_some(name)
            }));
            names.sort();
            names.dedup();
        }
        if let Some(v) = &self.world.volume {
            self.world.app_sound.find(v, &names);
        }
    }

    fn show_app_sound(&mut self) {
        self.world.app_level = self.world.app_sound.get();
        self.desk.touch_panels();
    }

    /// Lit le temps dans la fenêtre qui joue, si l'application le tait.
    fn seek_time(&mut self) {
        let Some(title) = self.world.glance_due() else {
            return;
        };
        let source = self.world.track.as_ref().map_or("", |t| &t.source);
        let (id, _) = self.player(source);
        let same = self.apps.iter().filter(|a| a.id == id);
        let same = same.flat_map(|a| a.windows.iter().copied());
        let mut open = self.windows_of(source).map(|w| w.1).chain(same);
        let window = open.find_map(|w| {
            // Un navigateur montre peut-être un autre onglet : son titre doit correspondre.
            let sure = w.title().contains(&title);
            let fits = !w.minimized() && (sure || !capture::is_browser(&w.owner().1));
            fits.then_some((w, sure))
        });
        drop(open);
        self.world.look(title, window);
    }

    fn second(&mut self) {
        self.ticking = false;
        let before = self.world.now.second;
        if self.world.tire()
            && let Some(i) = &mut self.desk.island
        {
            i.panel.dirty = true;
        }
        self.world.now = system::now();
        self.seek_time();
        if self.settings.video_covers {
            self.world.find_cover();
        }
        if self.world.now.second / 2 != before / 2 {
            self.world.measure();
            self.desk.widgets.touch(&[Kind::Systeme]);
        }
        let mut kinds = vec![Kind::Horloge];
        if self.world.playing() {
            kinds.push(Kind::Lecture);
            if let Some(i) = self.desk.island.as_mut().filter(|i| i.open) {
                i.panel.dirty = true;
                if self.world.app_sound.old() {
                    self.find_app_sound();
                    self.show_app_sound();
                }
            }
        }
        if let Some(Timer::Running(end)) = self.world.focus {
            kinds.push(Kind::Focus);
            self.desk.touch_bar();
            if end <= Instant::now() {
                self.world.focus = None;
                self.say("Minuteur terminé", "Tu peux faire une pause.".into());
            }
        }
        self.desk.widgets.touch(&kinds);
        self.arm();
    }

    /// Installe la version prête, sans couper un jeu, une vidéo ou un minuteur.
    fn install_update(&mut self) {
        // Un mail en cours d'écriture ne doit pas être coupé.
        if self.covered
            || self.world.focus.is_some()
            || sys_windows::page::any_open()
            || self.world.google.sending.is_some()
        {
            return;
        }
        if let Some(r) = self.update.take()
            && self.settings.auto_update
            && !sys_windows::update::apply(&r)
        {
            self.say("Mise à jour impossible", format!("Version {}", r.version));
        }
    }

    fn minute(&mut self) {
        if self.settings.auto_update && self.update.is_none() {
            self.world.look_for_update();
        }
        self.install_update();
        self.world.minute();
        self.world.weather(&self.settings, false);
        self.google_due();
        let now = self.world.now;
        let mut due = Vec::new();
        for r in &mut self.settings.reminders {
            if !r.done && !r.told && r.at.is_some_and(|t| t <= now.minutes()) {
                r.told = true;
                due.push(("Rappel", r.text.clone()));
            }
        }
        for c in &mut self.settings.countdowns {
            if !c.told && c.day <= now.days() {
                c.told = true;
                due.push(("C'est aujourd'hui", c.name.clone()));
            }
        }
        if !due.is_empty() {
            self.window.set_timer(TIMER_SAVE, 400);
        }
        for (title, text) in due {
            self.say(title, text);
        }
        if now.minute == 0 {
            self.draw_weather();
        }
        if self.settings.widgets.iter().any(|w| w.kind == Kind::Photos) {
            self.world.load_photo();
        }
        self.desk.widgets.touch_all();
        self.desk.touch_bar();
    }

    fn say(&mut self, title: &str, text: String) {
        self.messages.push(Message {
            title: title.into(),
            text,
            icon: None,
            glyph: Glyph::Clock,
            button: None,
        });
        self.next_message();
    }

    /// Message des mails, avec un bouton.
    fn say_mail(&mut self, title: String, text: String, button: (&'static str, Act)) {
        self.messages.push(Message {
            title,
            text,
            icon: None,
            glyph: Glyph::Mail,
            button: Some(button),
        });
        self.next_message();
    }

    fn next_message(&mut self) {
        if self.desk.toast.is_some() || self.messages.is_empty() {
            return;
        }
        let m = self.messages.remove(0);
        let s = &self.sizes;
        let bottom = self.screen.work[3] - (s.bar + s.margin + 16.0 * s.k) as i32;
        let (desk, x) = self.split();
        // Un message qui ne peut pas s'afficher ne doit rien arrêter.
        let _ = desk.notify(x, m, bottom);
        self.window.set_timer(TIMER_TOAST, 9000);
    }

    fn wake(&mut self, w: Wake) -> Outcome<()> {
        match w {
            Wake::Media => {
                self.world.listen();
                self.find_app_sound();
                self.show_app_sound();
                if let Some(t) = &self.world.track {
                    let (id, name) = self.player(&t.source);
                    self.world.source_name = name;
                    if t.cover.is_some() {
                        self.world.drop_stand_in();
                    } else if self.world.lacks_cover() {
                        let m = draw::stand_in(&self.com, &id, &self.world.source_name);
                        self.world.stand_in(m);
                    }
                    self.world.dress();
                    self.world.look_again();
                    self.seek_time();
                    if self.settings.video_covers {
                        self.world.find_cover();
                    }
                }
                let (desk, x) = self.split();
                desk.track_changed(x);
                self.desk.touch_panels();
                self.arm();
            }
            Wake::Volume => {
                self.world.level = self.world.volume.as_ref().and_then(|v| v.get());
                self.desk.touch_bar();
                self.desk.touch_panels();
            }
            Wake::Device => {
                if let Some(v) = &mut self.world.volume {
                    v.reopen();
                }
                for v in self.desk.visual.iter().chain(&self.desk.stage) {
                    v.new_device();
                }
                return self.wake(Wake::Volume);
            }
            Wake::Network => {
                self.world.online = system::online();
                self.world.weather(&self.settings, false);
                self.desk.touch_bar();
                self.desk.touch_panels();
            }
            Wake::Privacy => {
                let now = personal::privacy();
                if now != self.world.privacy {
                    self.world.privacy = now;
                    self.desk.touch_bar();
                }
            }
            Wake::Pins => self.follow_pins()?,
            Wake::Google => {
                self.world.follow_google();
                self.google_due();
                self.desk.widgets.touch(&[Kind::Mails, Kind::Drive]);
                self.desk.touch_panels();
            }
            Wake::Job => {
                while let Ok(job) = self.world.jobs.try_recv() {
                    self.finish(job)?;
                }
                let (desk, x) = self.split();
                desk.sync_visual(x);
            }
        }
        Ok(())
    }

    fn finish(&mut self, job: Job) -> Outcome<()> {
        match job {
            Job::City(Some(city)) => {
                self.choose_city(city)?;
            }
            Job::City(None) => self.say(
                "Ville introuvable",
                "Vérifie le nom ou ta connexion.".into(),
            ),
            Job::Cities(query, all) => {
                if let Some(f) = &mut self.desk.finder {
                    f.show_cities(&query, all);
                }
            }
            Job::Google(news) => self.google_news(news),
            Job::Measured(sizes, open) => {
                let c = &mut self.world.cleaner;
                (c.sizes, c.open, c.stage) = (sizes, open, Stage::Ready);
                self.desk.widgets.touch(&[Kind::Nettoyage]);
            }
            Job::Cleaned(report) => {
                self.world.cleaner.stage = Stage::Done(report);
                self.trash = draw::load_trash(&self.com, &self.sizes);
                self.stale = true;
                self.desk.widgets.touch(&[Kind::Nettoyage]);
                let freed = clean::size_text(report.bytes);
                self.say("Nettoyage terminé", format!("{freed} libérés."));
            }
            Job::Seen(title, time) => self.world.seen(&title, time),
            Job::Cover(title, Some(image)) => {
                // Coupé entre la demande et la réponse : l'icône reste.
                if self.settings.video_covers && self.world.cover_found(&title, image) {
                    let (desk, x) = self.split();
                    desk.track_changed(x);
                    self.desk.touch_panels();
                }
            }
            Job::Cover(_, None) | Job::Update(None) => {}
            Job::Update(Some(r)) => {
                self.update = Some(r);
                self.install_update();
            }
            Job::Forecast(f) => {
                if f.is_some() || !self.world.online {
                    self.world.forecast = f;
                }
                self.draw_weather();
                self.arrange()?;
                self.held = true;
                self.window.set_timer(TIMER_HIDE, 1500);
                self.desk.widgets.touch(&[Kind::Meteo]);
            }
            Job::Brightness(v) => {
                self.world.brightness = v;
                self.desk.touch_panels();
            }
            Job::Photos(Some(dir)) => self.edit(|s| s.photos = Some(dir))?,
            Job::Calendar(Some(file)) => self.edit(|s| s.calendar = Some(file))?,
            Job::Photo(found) => {
                self.world.photo_read(found);
                self.desk.widgets.touch(&[Kind::Photos]);
            }
            Job::Photos(None) | Job::Calendar(None) => {}
            Job::Wallpaper(ok) => {
                if ok {
                    self.refresh_screen()?;
                } else {
                    self.say(
                        "Fond d'écran inchangé",
                        "Windows a refusé cette image.".into(),
                    );
                }
            }
        }
        Ok(())
    }

    /// Change les réglages, puis n'adapte que ce qui a changé.
    fn edit(&mut self, f: impl FnOnce(&mut Settings)) -> Outcome<()> {
        let old = self.settings.clone();
        f(&mut self.settings);
        self.settings.tidy();
        let new = self.settings.clone();
        if new == old {
            return Ok(());
        }
        self.window.set_timer(TIMER_SAVE, 400);
        if new.hide_taskbar != old.hide_taskbar && !self.taskbar(new.hide_taskbar) {
            self.settings.hide_taskbar = false;
            self.say(
                "Barre Windows inchangée",
                "Le gardien n'a pas pu démarrer.".into(),
            );
        }
        if new.finder_key != old.finder_key
            && !self.window.hotkey(Hotkey::Finder, new.finder_key)
            && new.finder_key
        {
            self.say(
                "Alt+Espace est déjà pris",
                "Un autre logiciel l'utilise.".into(),
            );
        }
        if new.desk_type != old.desk_type {
            typing::enable(new.desk_type);
        }
        if new.follow_pins && !old.follow_pins {
            // Rallumé à la main : le dock reprend exactement la liste de Windows.
            self.settings.seen_pins.clear();
            self.follow_pins()?;
        }
        if new.animations != old.animations {
            self.apply_animations();
        }
        let lists = |s: &Settings| (s.zones.clone(), s.calendar.clone(), s.photos.clone());
        if lists(&new) != lists(&old) {
            self.world.reload(&self.settings);
        }
        if new.video_covers != old.video_covers {
            self.world.drop_stand_in();
            self.wake(Wake::Media)?;
        }
        if new.city.is_none() && old.city.is_some() || new.online != old.online {
            self.world.forecast = self
                .world
                .forecast
                .take()
                .filter(|_| new.city.is_some() && new.online);
            self.draw_weather();
            self.arrange()?;
            self.world.weather(&self.settings, false);
        }
        let (mut a, mut b) = (new.look, old.look);
        // Ceux-ci ne touchent ni aux couleurs ni aux tailles.
        (a.scene, a.glow, a.reduction, a.bar_glass) = (b.scene, b.glow, b.reduction, b.bar_glass);
        if a != b {
            b = a;
            debug_assert!(a == b);
            return self.refresh_screen();
        }
        self.sync_desk(false)
    }

    /// Masque ou rétablit la barre de Windows. Le gardien démarre toujours avant le masquage.
    fn taskbar(&mut self, hide: bool) -> bool {
        if !hide {
            return restore::restore(&WindowsDesktop, &self.state_dir).is_ok();
        }
        let mut hidden = || -> Outcome<()> {
            restore::remember(&WindowsDesktop, &self.state_dir)?;
            if !self.guarded {
                let me = std::env::current_exe()?;
                let started = std::process::Command::new(me.with_file_name("guardian.exe"))
                    .arg(std::process::id().to_string())
                    .arg(&self.state_dir)
                    .arg(&me)
                    .spawn();
                if let Err(e) = started {
                    restore::restore(&WindowsDesktop, &self.state_dir)?;
                    return Err(e.into());
                }
                self.guarded = true;
            }
            taskbar::hide();
            Ok(())
        };
        hidden().is_ok()
    }

    fn act(&mut self, act: Act) -> Outcome<()> {
        match act {
            Act::Media(o) => {
                if let Some(m) = &self.world.media {
                    m.order(o);
                }
            }
            Act::AppVolume(v) => {
                if self.world.app_sound.old() {
                    self.find_app_sound();
                }
                self.world.app_sound.set(v);
                self.show_app_sound();
            }
            Act::AppMute => {
                self.find_app_sound();
                self.world.app_sound.toggle_mute();
                self.show_app_sound();
            }
            Act::Volume(v) => {
                if let Some(volume) = &mut self.world.volume {
                    volume.set(v);
                }
                self.wake(Wake::Volume)?;
            }
            Act::Mute => {
                if let Some(volume) = &mut self.world.volume {
                    volume.toggle_mute();
                }
                self.wake(Wake::Volume)?;
            }
            Act::Brightness(v) => {
                // L'écran répond lentement : une seule demande par pas de 5 %.
                let v = (v * 20.0).round() / 20.0;
                if self.world.brightness != Some(v) {
                    self.world.brightness = Some(v);
                    self.world.work(move || {
                        system::set_brightness(v);
                        Job::Brightness(Some(v))
                    });
                    self.desk.touch_panels();
                }
            }
            Act::Open(id) => {
                self.desk.close();
                self.open(&id);
            }
            Act::Link(uri) => {
                self.desk.close();
                launch::open(uri);
            }
            Act::File(path) => {
                self.desk.close();
                launch::open(&path.to_string_lossy());
            }
            Act::Edit(f) => self.edit(|s| f(s))?,
            Act::Show(View::Grid) => {
                self.desk.close();
                self.open_grid()?;
            }
            Act::Show(view) => {
                (self.menu, self.grid, self.preview) = (None, None, None);
                let (desk, x) = self.split();
                desk.show(x, view)?;
            }
            Act::Command(c) => {
                self.desk.close();
                self.command(c)?;
            }
            Act::Focus => {
                self.world.focus = Some(match self.world.focus {
                    Some(Timer::Running(end)) => {
                        Timer::Paused(end.saturating_duration_since(Instant::now()))
                    }
                    Some(Timer::Paused(left)) => Timer::Running(Instant::now() + left),
                    None => {
                        let minutes = u64::from(self.settings.focus_minutes);
                        Timer::Running(Instant::now() + Duration::from_secs(minutes * 60))
                    }
                });
                self.focus_changed();
            }
            Act::FocusAdd(n) => {
                let by = Duration::from_secs(u64::from(n.unsigned_abs()) * 60);
                let shift = |left: Duration| {
                    let left = if n < 0 {
                        left.saturating_sub(by)
                    } else {
                        left + by
                    };
                    left.clamp(Duration::from_secs(60), Duration::from_secs(600 * 60))
                };
                match self.world.focus {
                    None => self.edit(|s| {
                        s.focus_minutes = s.focus_minutes.saturating_add_signed(n).clamp(1, 600);
                    })?,
                    Some(Timer::Paused(left)) => {
                        self.world.focus = Some(Timer::Paused(shift(left)));
                        self.focus_changed();
                    }
                    Some(Timer::Running(end)) => {
                        let now = Instant::now();
                        let left = shift(end.saturating_duration_since(now));
                        self.world.focus = Some(Timer::Running(now + left));
                        self.focus_changed();
                    }
                }
            }
            Act::FocusReset => {
                self.world.focus = None;
                self.focus_changed();
            }
            Act::Stage => {
                self.desk.close();
                let (desk, x) = self.split();
                desk.show_stage(x);
            }
            Act::Wallpaper(art) => self.change_wallpaper(art)?,
            Act::PickPhotos => self.world.work(|| Job::Photos(personal::choose(true))),
            Act::PickCalendar => self.world.work(|| Job::Calendar(personal::choose(false))),
            Act::Startup(on) => {
                personal::start_with_windows(on);
                self.world.startup = personal::starts_with_windows();
                self.desk.touch_panels();
            }
            Act::Pin(id) => {
                self.pins.insert(&id, usize::MAX);
                self.save()?;
                self.refresh_windows()?;
                self.settle();
            }
            Act::Section(i) => {
                if let Some(o) = &mut self.desk.options {
                    o.section = i;
                    o.panel.dirty = true;
                }
            }
            Act::Shake => {
                self.desk.widgets.shake();
                self.arm();
            }
            Act::IslandOpen(open) => {
                self.find_app_sound();
                self.show_app_sound();
                if let Some(i) = &mut self.desk.island {
                    i.open = open;
                }
                self.arm();
            }
            Act::City(city) => {
                self.desk.close();
                self.choose_city(city)?;
            }
            Act::Clean(step) => {
                let on = self.settings.clean;
                let c = &mut self.world.cleaner;
                match step {
                    Clean::Measure => self.world.measure_junk(),
                    Clean::Ask if c.total(&on) > 0 => c.stage = Stage::Asking,
                    // Deux clics distincts : rien ne part sans la confirmation.
                    Clean::Go if c.stage == Stage::Asking => self.world.sweep_junk(on),
                    Clean::Cancel => c.stage = Stage::Ready,
                    Clean::Ask | Clean::Go => {}
                }
                self.desk.widgets.touch(&[Kind::Nettoyage]);
            }
            Act::Google(ask) => {
                self.world.ask_google(ask);
                self.desk.widgets.touch(&[Kind::Mails, Kind::Drive]);
                self.desk.touch_panels();
            }
            Act::Page(drive, target) => {
                self.world.google.over = None;
                self.desk.widgets.touch(&[Kind::Drive]);
                self.desk.close();
                crate::page::open(drive, &target);
            }
            Act::Accounts => {
                if self.desk.options.is_none() {
                    self.act(Act::Show(View::Options))?;
                }
                self.act(Act::Section(crate::options::ACCOUNTS))?;
            }
            Act::Browse(url) => {
                self.desk.close();
                launch::browse(&url);
            }
            Act::Quit => self.quit = true,
            Act::Close => self.desk.close(),
        }
        Ok(())
    }

    fn choose_city(&mut self, city: core_portable::weather::City) -> Outcome<()> {
        self.world.forecast = None;
        self.edit(|s| (s.city, s.online) = (Some(city), true))?;
        self.world.weather(&self.settings, true);
        Ok(())
    }

    fn google_news(&mut self, news: News) {
        match news {
            News::Imported(None) => return,
            News::Imported(Some(true)) => {}
            News::Imported(Some(false)) => self.say(
                "Ce n'est pas le bon fichier",
                "Prends le fichier JSON d'un client « Application de bureau ».".into(),
            ),
            News::Connected(done) => {
                self.world.google.connecting = false;
                match done {
                    Ok(email) => self.say("Compte ajouté", email),
                    Err(f) => self.say("Compte non ajouté", google::failure(f).into()),
                }
            }
            News::Found(f) => {
                let mail = f.mail;
                self.world.google.found(f);
                self.world.search_google(mail);
                self.desk.widgets.touch(&[Kind::Mails, Kind::Drive]);
                return;
            }
            News::Sending(done, total) => {
                if let Some(s) = &mut self.world.google.sending {
                    (s.done, s.total) = (done, total);
                }
                self.desk.widgets.touch(&[Kind::Drive]);
                return;
            }
            News::Sent(to, done) => {
                self.world.google.sending = None;
                self.world.send_files();
                match done {
                    Ok(()) => {
                        let target = Target {
                            account: to.account,
                            item: if to.folder == "root" {
                                String::new()
                            } else {
                                to.folder
                            },
                            ..Target::default()
                        };
                        let text = format!("Rangé dans {}", to.name);
                        self.say_drive("Envoi terminé", text, ("Ouvrir", Act::Page(true, target)));
                    }
                    Err(Block::Stopped) => {}
                    Err(b) => {
                        let why = crate::page::trouble(b).to_owned();
                        let go = ("Voir mes comptes", Act::Accounts);
                        self.say_drive("Envoi impossible", why, go);
                    }
                }
                self.world.google.stale();
                self.google_due();
                self.desk.widgets.touch(&[Kind::Drive]);
                return;
            }
            News::Removed(true) => {}
            News::Removed(false) => {
                self.say(
                    "Compte non retiré",
                    "Le fichier n'a pas pu être écrit.".into(),
                );
            }
            News::Done(account, thread, action, done) => {
                match (action, done) {
                    (Action::Trash, Ok(())) => {
                        let back = Ask::Do(account, thread, Action::Untrash);
                        self.say_mail(
                            "Mail mis à la corbeille".into(),
                            "Il y reste 30 jours.".into(),
                            ("Annuler", Act::Google(back)),
                        );
                    }
                    (_, Ok(())) => {}
                    (_, Err(b)) => {
                        self.world.google.forget_mails();
                        let why = crate::page::trouble(b).to_owned();
                        let go = ("Voir mes comptes", Act::Accounts);
                        self.say_mail("Action impossible".into(), why, go);
                    }
                }
                self.world.google.stale();
                self.world.search_google(true);
                self.google_due();
                return;
            }
            News::Fresh(all) => {
                if self.world.google.reloaded(&all) {
                    let why = crate::page::trouble(Block::Offline).to_owned();
                    self.say("Mails non rechargés", why);
                }
                let new = self.world.google.fresh(all);
                if self.settings.mail_alerts && !self.covered {
                    self.announce_mail(&new);
                }
                // Quelque chose a changé pendant la lecture.
                self.google_due();
                self.desk.widgets.touch(&[Kind::Mails, Kind::Drive]);
                self.desk.touch_panels();
                return;
            }
        }
        self.world.follow_google();
        self.google_due();
        self.desk.widgets.touch(&[Kind::Mails, Kind::Drive]);
        self.desk.touch_panels();
    }

    fn say_drive(&mut self, title: &str, text: String, button: (&'static str, Act)) {
        self.messages.push(Message {
            title: title.into(),
            text,
            icon: None,
            glyph: Glyph::Drive,
            button: Some(button),
        });
        self.next_message();
    }

    fn announce_mail(&mut self, new: &[(String, Mail)]) {
        let Some((account, first)) = new.first() else {
            return;
        };
        let mut target = Target {
            account: account.clone(),
            ..Target::default()
        };
        let (title, text) = if new.len() == 1 {
            target.item.clone_from(&first.thread);
            (first.from.clone(), first.subject.clone())
        } else {
            let from: Vec<&str> = new.iter().map(|m| m.1.from.as_str()).collect();
            (format!("{} nouveaux mails", new.len()), from.join(", "))
        };
        self.say_mail(title, text, ("Ouvrir", Act::Page(false, target)));
    }

    /// Rien n'est demandé à Google tant qu'aucun widget ne le montre.
    fn google_due(&mut self) {
        if self.settings.widgets_on && self.desk.widgets.has(&[Kind::Mails, Kind::Drive]) {
            self.world.look_at_google();
        }
    }

    fn focus_changed(&mut self) {
        self.desk.widgets.touch(&[Kind::Focus]);
        self.desk.touch_bar();
        self.arm();
    }

    fn command(&mut self, c: Command) -> Outcome<()> {
        match c {
            Command::City(name) => {
                if self.settings.online {
                    self.world.find_city(name);
                } else {
                    self.say("Météo coupée", "Autorise-la dans Vie privée.".into());
                }
            }
            Command::Timer(n) => {
                self.world.focus = Some(Timer::Running(
                    Instant::now() + Duration::from_secs(u64::from(n) * 60),
                ));
                self.focus_changed();
                self.say("Minuteur lancé", format!("Fin dans {n} min."));
            }
            Command::Reminder(text, at) => {
                self.edit(|s| {
                    s.reminders.retain(|r| !r.done);
                    s.reminders.push(Reminder {
                        text: text.clone(),
                        at,
                        done: false,
                        told: false,
                    });
                })?;
                let when = at.map(Moment::from_minutes);
                let when = when.map_or(String::new(), |m| {
                    format!(", à {:02}:{:02}", m.hour, m.minute)
                });
                self.say("Rappel ajouté", format!("{text}{when}"));
            }
            Command::Countdown(name, day) => {
                self.edit(|s| {
                    s.countdowns.push(Countdown {
                        name: name.clone(),
                        day,
                        told: false,
                    });
                })?;
                self.say("Compte à rebours ajouté", name);
            }
        }
        Ok(())
    }

    /// Un de nos fonds, ou le retour à celui d'origine.
    fn change_wallpaper(&mut self, art: Option<core_portable::art::Art>) -> Outcome<()> {
        let Some(art) = art else {
            if let Some(before) = self.settings.wallpaper_before.clone() {
                self.edit(|s| s.wallpaper_before = None)?;
                self.world
                    .work(move || Job::Wallpaper(wallpaper::set(&before)));
            }
            return Ok(());
        };
        if self.settings.wallpaper_before.is_none() {
            let now = wallpaper::path().unwrap_or_default();
            self.edit(|s| s.wallpaper_before = Some(now))?;
        }
        let Some(dir) = data_dir() else {
            return Ok(());
        };
        let f = self.screen.full;
        let size = ((f[2] - f[0]) as usize, (f[3] - f[1]) as usize);
        self.world.work(move || {
            let file = dir.join(format!("fond-{art:?}.bmp").to_lowercase());
            let made = std::fs::write(&file, core_portable::art::bmp(art, size.0, size.1));
            Job::Wallpaper(made.is_ok() && wallpaper::set(&file.to_string_lossy()))
        });
        Ok(())
    }

    fn widget_menu(&mut self, i: usize, at: (i32, i32)) -> Outcome<()> {
        let Some(w) = self.settings.widgets.get(i).copied() else {
            return Ok(());
        };
        let mut list = vec![Entry::Title(w.kind.name().into()), Entry::Separator];
        if w.kind == Kind::Meteo {
            let city = Choice::Do(Act::Show(View::City));
            list.push(Entry::Action("Choisir la ville".into(), city));
            list.push(Entry::Separator);
        }
        for (name, size) in [("Petit", Size::S), ("Moyen", Size::M), ("Grand", Size::L)] {
            if size != w.size {
                let act = crate::ui::edit(move |s| {
                    if let Some(w) = s.widgets.get_mut(i) {
                        w.size = size;
                    }
                });
                list.push(Entry::Action(format!("Taille : {name}"), Choice::Do(act)));
            }
        }
        let remove = crate::ui::edit(move |s| {
            if i < s.widgets.len() {
                s.widgets.remove(i);
            }
        });
        let locked = self.settings.locked;
        let lock = crate::ui::edit(move |s| s.locked = !locked);
        list.push(Entry::Switch(
            "Verrouiller la place".into(),
            locked,
            Choice::Do(lock),
        ));
        list.push(Entry::Action(
            "Retirer ce widget".into(),
            Choice::Do(remove),
        ));
        list.push(Entry::Separator);
        let options = Choice::Do(Act::Show(View::Options));
        list.push(Entry::Action("Réglages de Lucarne".into(), options));
        self.open_menu(list, at)
    }

    /// Lance l'effet de réduction ; la fenêtre se réduit juste après.
    fn start_genie(&mut self, w: Window) {
        if !self.animate {
            return;
        }
        let Some(frame) = self.frames.get(&w).copied() else {
            return;
        };
        let part = self.apps.iter().position(|a| a.windows.contains(&w));
        let (x, _) = self.above(part.map(Part::App));
        let to = (
            x,
            self.screen.work[3] - self.sizes.margin as i32 - self.sizes.icon as i32,
        );
        let kind = self.settings.look.reduction;
        self.held = true;
        self.window.set_timer(TIMER_HIDE, 1200);
        self.genie = Genie::new(w, frame, to, kind, self.screen.full)
            .ok()
            .flatten();
    }

    fn save(&mut self) -> Outcome<()> {
        self.settings.pins = self.pins.ids().to_vec();
        Ok(self.settings.save(&self.settings_path)?)
    }

    // ---- événements ----------------------------------------------------------------------

    fn handle(&mut self, e: Event) -> Outcome<()> {
        match e {
            Event::Move(x, y) => {
                let origin = self.origin();
                let (x, y) = (x - origin.0, y - origin.1);
                self.cursor = Some((x, y));
                // Quand le curseur part, le grossissement se referme là où il était.
                self.last_x = x as f32 - self.surface.w as f32 / 2.0;
                self.held = true;
                self.drag()?;
                self.update_label();
            }
            Event::Leave => {
                self.cursor = None;
                self.label = None;
                self.window.set_timer(TIMER_HIDE, 500);
                self.window.set_timer(TIMER_PREVIEW_END, 300);
            }
            Event::Press(x, y) => {
                self.menu = None;
                self.preview = None;
                self.grid_closed = self.grid.take().is_some();
                self.handle(Event::Move(x, y))?;
                if let (Some(Part::App(i)), Some(start)) = (self.under_cursor(), self.cursor) {
                    let id = self.apps[i].id.clone();
                    self.press = Some(Press {
                        id,
                        start,
                        dragging: false,
                    });
                }
            }
            Event::Release(x, y) => {
                self.handle(Event::Move(x, y))?;
                match self.press.take() {
                    Some(p) if p.dragging => self.drop_icon(&p.id)?,
                    _ => match self.under_cursor() {
                        Some(Part::App(i)) if shell::shift() => {
                            self.open(&self.apps[i].id.clone());
                        }
                        Some(Part::App(i)) => self.click(i),
                        Some(Part::Grid) if !self.grid_closed => self.open_grid()?,
                        Some(Part::Background) => self.background_menu()?,
                        Some(Part::Power) => {
                            self.preview = None;
                            let at = self.above(Some(Part::Power));
                            self.open_menu(Self::power_entries(), at)?;
                        }
                        Some(Part::Trash) => launch::open("shell:RecycleBinFolder"),
                        Some(Part::Clock) => launch::open("ms-settings:dateandtime"),
                        Some(Part::Weather) => self.act(Act::Show(View::City))?,
                        _ => {}
                    },
                }
            }
            Event::Interrupted => self.press = None,
            Event::Middle(x, y) => {
                self.handle(Event::Move(x, y))?;
                if let Some(Part::App(i)) = self.under_cursor() {
                    self.open(&self.apps[i].id.clone());
                }
            }
            Event::Menu(x, y) => {
                self.handle(Event::Move(x, y))?;
                self.dock_menu()?;
            }
            Event::Windows => self.refresh_windows()?,
            Event::Apps => {
                let new = self.catalog.refresh(installed(&self.com)?).added;
                self.known.clear();
                self.announce(new);
                self.repair_pins()?;
                self.refresh_windows()?;
                if let Some(g) = &mut self.grid {
                    g.set_apps(self.catalog.iter());
                }
            }
            Event::Screen => self.refresh_screen()?,
            Event::Timer(TIMER_CLOCK) => {
                let next = Clock::now(&self.sizes);
                if next.time != self.clock.time {
                    // Une fois par minute : l'icône de la corbeille suit son contenu.
                    self.trash = draw::load_trash(&self.com, &self.sizes);
                }
                self.clock = next;
                self.window.set_timer(TIMER_CLOCK, until_next_minute());
                self.minute();
            }
            Event::Timer(TIMER_HIDE) if self.cursor.is_none() => {
                // Au bord de l'écran, loin du dock : il attend que la souris s'en aille.
                self.held = self.touched && !self.covered && self.at_edge();
                if self.held {
                    self.window.set_timer(TIMER_HIDE, 500);
                }
            }
            Event::Timer(TIMER_PREVIEW) => self.show_preview()?,
            Event::Timer(TIMER_PREVIEW_END) => {
                let wanted = self.preview_wanted().is_some();
                if !wanted && self.preview.as_ref().is_some_and(|p| !p.inside) {
                    self.preview = None;
                }
            }
            Event::Timer(TIMER_TICK) => self.second(),
            Event::Timer(TIMER_ANIM) => {
                let bands = self.desk.visual.as_ref().and_then(|v| v.bands());
                if let Some(i) = &mut self.desk.island
                    && self.world.playing()
                {
                    i.tick(if i.open { 0.033 } else { 0.05 }, bands);
                }
                self.desk.widgets.snow_tick(0.05);
                self.arm();
            }
            Event::Timer(TIMER_SAVE) => self.save()?,
            Event::Timer(TIMER_TOAST) => {
                self.desk.toast = None;
                self.next_message();
            }
            Event::Timer(TIMER_CITY) => {
                let wanted = self.desk.finder.as_mut().and_then(|f| f.city_wanted());
                if let Some(name) = wanted {
                    self.world.find_cities(name);
                }
            }
            Event::Wake(w) => self.wake(w)?,
            Event::Hotkey(Hotkey::Finder) => self.act(Act::Show(View::Finder))?,
            Event::Hotkey(Hotkey::Panic) => self.quit = true,
            Event::Typed(c) => {
                if self.desk.finder.is_none() {
                    self.act(Act::Show(View::Finder))?;
                }
                if let Some(id) = self.desk.finder.as_ref().map(|f| f.panel.popup.id()) {
                    self.popup_input(id, Input::Char(c))?;
                }
            }
            Event::Minimized(w, down) => {
                if down && self.genie.is_none() {
                    self.start_genie(w);
                }
            }
            Event::Explorer => {
                // La barre et le visualiseur dépendaient de l'Explorateur disparu.
                (self.desk.bar, self.desk.visual) = (None, None);
                if self.settings.hide_taskbar {
                    taskbar::hide();
                }
                self.refresh_screen()?;
            }
            Event::Popup(id, input) => self.popup_input(id, input)?,
            Event::Fullscreen(on) => {
                self.announced = on;
                self.refresh_windows()?;
            }
            Event::Flash(w) => {
                if self.active != Some(w) && self.calls.insert(w) {
                    self.stale = true;
                }
            }
            Event::Timer(TIMER_LATE) => {
                self.checks = self.checks.saturating_sub(1);
                if self.checks > 0 {
                    self.window.set_timer(TIMER_LATE, 1500);
                }
                self.refresh_windows()?;
            }
            Event::Timer(TIMER_PEEK) if self.peeking => {
                // Pas pendant qu'on s'en sert.
                let low = screen::cursor().1 > self.screen.full[3] - 160;
                if low {
                    self.window.set_timer(TIMER_PEEK, 3000);
                } else {
                    self.end_peek();
                }
            }
            Event::Timer(_) => {}
        }
        Ok(())
    }

    fn under_cursor(&self) -> Option<Part> {
        let (x, y) = self.cursor?;
        if (y as f32) < self.sizes.room - self.sizes.icon * (self.sizes.zoom - 1.0) {
            return None;
        }
        let x = x as f32 - self.surface.w as f32 / 2.0;
        let near = self.sizes.gap / 2.0;
        let i = self
            .places
            .iter()
            .position(|p| x >= p.0 - near && x < p.0 + p.1 + near)?;
        self.parts.get(i).copied().filter(|p| *p != Part::Separator)
    }

    fn update_label(&mut self) {
        let part = self
            .under_cursor()
            .filter(|p| !matches!(p, Part::Clock | Part::Weather));
        if self.label.as_ref().map(|l| l.0) == part {
            return;
        }
        // Un aperçu déjà ouvert suit tout de suite le curseur, le premier attend un peu.
        let wait = if self.preview.is_some() { 60 } else { 400 };
        self.window.set_timer(TIMER_PREVIEW, wait);
        self.window.set_timer(TIMER_PREVIEW_END, 300);
        self.label = part.map(|p| {
            let name = match p {
                Part::App(i) => self.apps[i].name.as_str(),
                Part::Grid => "Applications",
                Part::Background => "En arrière-plan",
                Part::Power => "Marche et arrêt",
                _ => "Corbeille",
            };
            (
                p,
                text::mask(name, (14.0 * self.sizes.k).round() as i32, false),
            )
        });
    }

    fn open(&mut self, id: &str) {
        if id.as_bytes().get(1) == Some(&b':') {
            launch::open(id);
        } else {
            launch::open(&format!(r"shell:AppsFolder\{id}"));
        }
        let app = self.apps.iter_mut().find(|a| a.id == id);
        if let Some(app) = app.filter(|a| self.animate && a.windows.is_empty()) {
            app.launched = Some(Instant::now());
        }
    }

    fn click(&mut self, i: usize) {
        let app = &self.apps[i];
        let front = &self
            .active
            .filter(|w| app.windows.contains(w) && !w.minimized());
        match (front, app.windows.as_slice()) {
            (_, []) => self.open(&app.id.clone()),
            (Some(w), [_]) => {
                let w = *w;
                self.start_genie(w);
                w.minimize();
            }
            // Déjà devant : passe à la fenêtre laissée de côté depuis le plus longtemps.
            (Some(_), [.., last]) => last.activate(),
            (None, [first, ..]) => first.activate(),
        }
    }

    fn drag(&mut self) -> Outcome<()> {
        let (Some(p), Some((x, y))) = (&mut self.press, self.cursor) else {
            return Ok(());
        };
        if !p.dragging {
            p.dragging = (x - p.start.0).abs().max((y - p.start.1).abs()) > DRAG_PIXELS;
        }
        let Some(i) = self
            .apps
            .iter()
            .position(|a| a.id == p.id)
            .filter(|_| p.dragging)
        else {
            return Ok(());
        };
        let x = x as f32 - self.surface.w as f32 / 2.0;
        let others = self.apps.iter().zip(self.places.iter().skip(1)).enumerate();
        let to = others
            .filter(|(n, (a, at))| *n != i && a.pinned && at.0 + at.1 / 2.0 < x)
            .count();
        if self.apps[i].pinned && to != i && self.pins.move_to(&self.apps[i].id, to) {
            let app = self.apps.remove(i);
            self.apps.insert(to, app);
            self.arrange()?;
        }
        Ok(())
    }

    /// Tirée au-dessus du dock, l'icône est retirée ; sinon son nouvel ordre est gardé.
    fn drop_icon(&mut self, id: &str) -> Outcome<()> {
        if self.cursor.is_some_and(|(_, y)| self.pulled_out(y)) {
            self.pins.remove(id);
        }
        self.save()?;
        self.refresh_windows()
    }

    fn pulled_out(&self, y: i32) -> bool {
        (y as f32) < self.sizes.room - 24.0 * self.sizes.k
    }

    // ---- fenêtres passagères ----------------------------------------------------------------

    /// Point à l'écran juste au-dessus des icônes, à l'aplomb d'un élément.
    fn above(&self, part: Option<Part>) -> (i32, i32) {
        let (x, y) = self.origin();
        let i = part.and_then(|p| self.parts.iter().position(|q| *q == p));
        let center = i
            .and_then(|i| self.places.get(i))
            .map_or(0.0, |p| p.0 + p.1 / 2.0);
        let s = &self.sizes;
        let top = s.room + s.baseline() - s.icon * s.zoom - 8.0 * s.k;
        (
            x + self.surface.w as i32 / 2 + center as i32,
            y + top as i32,
        )
    }

    fn app_entries(&self, id: &str) -> Vec<Entry<Choice>> {
        let known = self.apps.iter().find(|a| a.id == id);
        let windows = known.map_or(&[][..], |a| a.windows.as_slice());
        let name = known
            .map(|a| a.name.as_str())
            .or(self.catalog.name(id))
            .unwrap_or(id);
        let mut list = vec![Entry::Title(name.into()), Entry::Separator];
        let recent = shell::recent(&self.com, id, 6);
        if !recent.is_empty() {
            list.push(Entry::Title("Récents".into()));
            for (name, path) in recent {
                list.push(Entry::Action(name, Choice::Do(Act::File(path))));
            }
            list.push(Entry::Separator);
        }
        for w in windows.iter().take(8) {
            list.push(Entry::Action(w.title(), Choice::Show(*w)));
        }
        if !windows.is_empty() {
            list.push(Entry::Separator);
        }
        let open = if windows.is_empty() {
            "Ouvrir"
        } else {
            "Nouvelle fenêtre"
        };
        list.push(Entry::Action(open.into(), Choice::Open(id.into())));
        let pinned = self.pins.ids().iter().any(|p| p == id);
        let pin = if pinned {
            "Retirer du dock"
        } else {
            "Garder dans le dock"
        };
        list.push(Entry::Action(pin.into(), Choice::Pin(id.into(), !pinned)));
        let target = self.catalog.get(id).and_then(|c| c.target.clone());
        let file = target.unwrap_or_else(|| id.to_owned());
        if Path::new(&file).is_file() {
            if file.to_lowercase().ends_with(".exe") {
                list.push(Entry::Action(
                    "Exécuter en administrateur".into(),
                    Choice::Admin(file.clone()),
                ));
            }
            list.push(Entry::Action(
                "Afficher dans l'Explorateur".into(),
                Choice::Reveal(file),
            ));
        }
        let close = match windows.len() {
            0 => return list,
            1 => "Fermer".into(),
            n => format!("Fermer les {n} fenêtres"),
        };
        list.push(Entry::Action(close, Choice::CloseAll(id.into())));
        // L'Explorateur porte aussi le bureau : on ne l'arrête pas d'ici.
        if !windows.iter().any(|w| w.of_windows()) {
            list.push(Entry::Action(
                "Fin de tâche…".into(),
                Choice::AskEnd(id.into()),
            ));
        }
        list
    }

    fn end_peek(&mut self) {
        self.peeking = false;
        if self.settings.hide_taskbar {
            taskbar::hide();
        }
    }

    /// Outils de la barre de Windows.
    fn system_entries(&self) -> Vec<Entry<Choice>> {
        let tool = |name: &str, t| Entry::Action(name.into(), Choice::Tool(t));
        let mut list = vec![
            tool("Gestionnaire des tâches", Tool::TaskManager),
            tool("Afficher le bureau", Tool::Desktop),
            tool("Vue des tâches", Tool::TaskView),
            tool("Paramètres de Windows", Tool::Settings),
            Entry::Action("Outils, veille et arrêt…".into(), Choice::Tools),
        ];
        if self.settings.hide_taskbar {
            let name = if self.peeking {
                "Recacher la barre Windows"
            } else {
                "Montrer la barre Windows un instant"
            };
            list.push(Entry::Action(name.into(), Choice::Peek));
        }
        list.push(Entry::Separator);
        list
    }

    fn tools_entries() -> Vec<Entry<Choice>> {
        let tool = |name: &str, t| Entry::Action(name.into(), Choice::Tool(t));
        let mut list = vec![
            tool("Ce PC", Tool::Files),
            tool("Exécuter…", Tool::Run),
            tool("Terminal", Tool::Terminal),
            tool("Applications installées", Tool::Installed),
            tool("Gestionnaire de périphériques", Tool::Devices),
            tool("Gestion des disques", Tool::Disks),
            Entry::Separator,
        ];
        list.extend(Self::power_entries());
        list
    }

    fn power_entries() -> Vec<Entry<Choice>> {
        let tool = |name: &str, t| Entry::Action(name.into(), Choice::Tool(t));
        let sure = |name: &str, t| Entry::Action(name.into(), Choice::Sure(t));
        let mut list = vec![
            tool("Verrouiller", Tool::Lock),
            tool("Mettre en veille", Tool::Sleep),
            sure("Redémarrer…", Tool::Restart),
            sure("Éteindre…", Tool::ShutDown),
            Entry::Separator,
            sure("Démarrage avancé (Maj + Redémarrer)…", Tool::Recovery),
        ];
        if shell::has_firmware_menu() {
            list.push(sure("Redémarrer dans le BIOS…", Tool::Firmware));
        }
        list
    }

    /// Applications allumées sans fenêtre ouverte, de la plus gourmande à la plus légère.
    fn background_menu(&mut self) -> Outcome<()> {
        struct Group {
            id: String,
            name: String,
            memory: u64,
            pids: Vec<u32>,
            windowed: bool,
        }
        let mut all: Vec<Group> = Vec::new();
        for p in background::processes_of_user() {
            let Some(app) = self.catalog.owner(p.id.as_deref(), &p.exe) else {
                continue;
            };
            let at = all.iter().position(|g| g.id == app.id);
            let at = at.unwrap_or_else(|| {
                all.push(Group {
                    id: app.id.clone(),
                    name: app.name.clone(),
                    memory: 0,
                    pids: vec![],
                    windowed: false,
                });
                all.len() - 1
            });
            let g = &mut all[at];
            g.memory += p.memory;
            g.windowed |= p.windowed;
            g.pids.push(p.pid);
        }
        let open = |id: &str| {
            self.apps
                .iter()
                .any(|a| a.id == id && !a.windows.is_empty())
        };
        all.retain(|g| g.windowed && !open(&g.id));
        all.sort_by_key(|g| std::cmp::Reverse(g.memory));
        let title = match all.len() {
            0 => "Rien ne tourne en arrière-plan".into(),
            1 => "1 appli en arrière-plan".into(),
            n => format!("{n} applis en arrière-plan"),
        };
        let mut list = vec![Entry::Title(title), Entry::Separator];
        for g in all.into_iter().take(14) {
            let icon = draw::app_image(&self.com, &g.id, &g.name, 40);
            list.push(Entry::App(
                icon,
                g.name.clone(),
                clean::size_text(g.memory),
                Choice::Open(g.id),
                Choice::AskStop(g.name, g.pids),
            ));
        }
        list.push(Entry::Separator);
        let name = "Gestionnaire des tâches".into();
        list.push(Entry::Action(name, Choice::Tool(Tool::TaskManager)));
        if self.settings.hide_taskbar {
            let name = "Icônes de Windows, près de l'heure".into();
            list.push(Entry::Action(name, Choice::Peek));
        }
        self.preview = None;
        self.open_menu(list, self.above(Some(Part::Background)))
    }

    /// Clic droit sur la barre du haut.
    fn bar_menu(&mut self, at: (i32, i32)) -> Outcome<()> {
        let mut list = self.system_entries();
        let options = Choice::Do(Act::Show(View::Options));
        list.push(Entry::Action("Réglages de Lucarne".into(), options));
        self.open_menu(list, at)
    }

    fn dock_menu(&mut self) -> Outcome<()> {
        let part = self.under_cursor();
        let mut list = match part {
            Some(Part::App(i)) => {
                let mut l = self.app_entries(&self.apps[i].id);
                l.push(Entry::Separator);
                let name = "Gestionnaire des tâches".into();
                l.push(Entry::Action(name, Choice::Tool(Tool::TaskManager)));
                l
            }
            _ => self.system_entries(),
        };
        if !matches!(part, Some(Part::App(_))) {
            let dodge = self.settings.dodge;
            let act = crate::ui::edit(move |s| s.dodge = !dodge);
            let name = "S'effacer devant les fenêtres".into();
            list.push(Entry::Switch(name, dodge, Choice::Do(act)));
            let options = Choice::Do(Act::Show(View::Options));
            list.push(Entry::Action("Réglages de Lucarne".into(), options));
            list.push(Entry::Action(
                "Quitter Lucarne".into(),
                Choice::Do(Act::Quit),
            ));
        }
        self.preview = None;
        self.grid = None;
        self.open_menu(list, self.above(part))
    }

    fn open_menu(&mut self, list: Vec<Entry<Choice>>, at: (i32, i32)) -> Outcome<()> {
        self.menu_at = at;
        let menu = Menu::new(&self.com, &self.screen, &self.sizes, &self.theme, list, at)?;
        self.menu = Some(menu);
        Ok(())
    }

    fn open_grid(&mut self) -> Outcome<()> {
        let apps = self.catalog.iter();
        let grid = Grid::new(&self.com, &self.screen, &self.sizes, &self.theme, apps)?;
        self.grid = Some(Box::new(grid));
        Ok(())
    }

    /// Application survolée qui a des fenêtres à montrer.
    fn preview_wanted(&self) -> Option<usize> {
        if !self.settings.previews
            || self.menu.is_some()
            || self.grid.is_some()
            || self.press.is_some()
        {
            return None;
        }
        match self.under_cursor()? {
            Part::App(i) if !self.apps[i].windows.is_empty() => Some(i),
            _ => None,
        }
    }

    fn show_preview(&mut self) -> Outcome<()> {
        let Some(i) = self.preview_wanted() else {
            return Ok(());
        };
        let a = &self.apps[i];
        if self.preview.as_ref().is_some_and(|p| p.id == a.id) {
            return Ok(());
        }
        let source = preview::Source {
            id: &a.id,
            name: &a.name,
            windows: &a.windows,
        };
        let at = self.above(Some(Part::App(i)));
        let (com, screen) = (&self.com, &self.screen);
        self.preview = Some(Preview::new(
            com,
            screen,
            &self.sizes,
            &self.theme,
            &source,
            at,
        )?);
        Ok(())
    }

    /// Les fenêtres de l'application montrée ont changé : refait l'aperçu, ou le ferme.
    fn refresh_preview(&mut self) -> Outcome<()> {
        let Some(old) = &self.preview else {
            return Ok(());
        };
        let Some(i) = self.apps.iter().position(|a| a.id == old.id) else {
            self.preview = None;
            return Ok(());
        };
        let a = &self.apps[i];
        let same = a.windows.len() == old.windows.len()
            && a.windows.iter().all(|w| old.windows.contains(w));
        if same {
            return Ok(());
        }
        if a.windows.is_empty() {
            self.preview = None;
            return Ok(());
        }
        let source = preview::Source {
            id: &a.id,
            name: &a.name,
            windows: &a.windows,
        };
        let at = self.above(Some(Part::App(i)));
        let mut new = Preview::new(
            &self.com,
            &self.screen,
            &self.sizes,
            &self.theme,
            &source,
            at,
        )?;
        new.inside = old.inside;
        self.preview = Some(new);
        Ok(())
    }

    /// Propose de garder une application qui vient d'être installée.
    fn announce(&mut self, new: Vec<core_portable::catalog::App>) {
        // Une mise à jour de Windows peut en ajouter beaucoup : la grille suffit alors.
        if new.len() > 3 {
            return;
        }
        for app in new {
            let side = (54.0 * self.sizes.k) as usize;
            self.messages.push(Message {
                icon: Some(draw::app_image(&self.com, &app.id, &app.name, side)),
                glyph: Glyph::Clock,
                title: app.name,
                text: "Nouvelle application installée".into(),
                button: Some(("Garder dans le dock", Act::Pin(app.id))),
            });
        }
        self.next_message();
    }

    fn popup_input(&mut self, id: u32, input: Input) -> Outcome<()> {
        let x = Ctx {
            com: &self.com,
            screen: &self.screen,
            sizes: &self.sizes,
            theme: &self.theme,
            settings: &self.settings,
            world: &self.world,
            animate: self.animate,
        };
        if let Input::Menu(at, _) = input
            && self
                .desk
                .bar
                .as_ref()
                .is_some_and(|b| b.panel.popup.id() == id)
        {
            return self.bar_menu((at, self.screen.work[1] + 4));
        }
        match self.desk.popup(x, &self.catalog, id, input) {
            desk::Reply::Unknown => {}
            desk::Reply::Nothing => {
                if self.desk.finder.as_ref().is_some_and(|f| f.cities)
                    && matches!(input, Input::Char(_) | Input::Key(_))
                {
                    // Une seule demande, une fois la frappe terminée.
                    self.window.set_timer(TIMER_CITY, 450);
                }
                if matches!(input, Input::Move(..)) && self.desk.widgets.snowing() {
                    self.arm();
                }
                return Ok(());
            }
            desk::Reply::Act(a) => {
                let r = self.act(a);
                self.next_message();
                return r;
            }
            desk::Reply::WidgetMenu(i, at) => return self.widget_menu(i, at),
        }
        if let Some(m) = self.menu.as_mut().filter(|m| m.popup.id() == id) {
            let choice = match m.input(input) {
                menu::Reply::Nothing => return Ok(()),
                menu::Reply::Close => None,
                menu::Reply::Choose(c) => Some(c),
            };
            let elsewhere = input == Input::Blur;
            self.menu = None;
            self.settle();
            if let Some(g) = &self.grid {
                if !elsewhere {
                    g.popup.focus();
                } else if !g.popup.has_focus() {
                    self.grid = None;
                }
            }
            return choice.map_or(Ok(()), |c| self.choose(c));
        }
        if let Some(g) = self.grid.as_mut().filter(|g| g.popup.id() == id) {
            // Le menu ouvert depuis la grille lui prend le clavier : ce n'est pas un départ.
            if input == Input::Blur && self.menu.is_some() {
                return Ok(());
            }
            match g.input(input) {
                grid::Reply::Nothing => {}
                grid::Reply::Close => self.grid = None,
                grid::Reply::Open(app) => {
                    self.grid = None;
                    self.open(&app);
                }
                grid::Reply::Menu(app) => {
                    let Input::Menu(x, y) = input else {
                        return Ok(());
                    };
                    self.open_menu(self.app_entries(&app), (x, y))?;
                }
            }
            if self.grid.is_none() {
                self.settle();
            }
            return Ok(());
        }
        let Some(p) = self.preview.as_mut().filter(|p| p.popup.id() == id) else {
            return Ok(());
        };
        match p.input(input) {
            preview::Reply::Nothing => {}
            preview::Reply::Leave => self.window.set_timer(TIMER_PREVIEW_END, 300),
            preview::Reply::Close(w) => w.close(),
            preview::Reply::Show(w) => {
                self.preview = None;
                self.settle();
                w.activate();
            }
        }
        Ok(())
    }

    /// Après une fenêtre passagère, le dock reste visible un court instant.
    fn settle(&mut self) {
        self.held = true;
        self.window.set_timer(TIMER_HIDE, 500);
    }

    fn choose(&mut self, choice: Choice) -> Outcome<()> {
        match choice {
            Choice::Open(id) => {
                self.grid = None;
                self.open(&id);
            }
            Choice::Show(w) => w.activate(),
            Choice::CloseAll(id) => {
                let app = self.apps.iter().find(|a| a.id == id);
                app.into_iter()
                    .flat_map(|a| &a.windows)
                    .for_each(|w| w.close());
            }
            Choice::Pin(id, on) => {
                if on {
                    self.pins.insert(&id, usize::MAX);
                } else {
                    self.pins.remove(&id);
                }
                self.save()?;
                self.refresh_windows()?;
            }
            Choice::Reveal(file) => {
                self.grid = None;
                launch::reveal(&file);
            }
            Choice::Do(act) => self.act(act)?,
            Choice::Nothing => {}
            Choice::Tool(t) => shell::start(&self.com, t),
            Choice::Admin(file) => {
                self.grid = None;
                shell::run_as_admin(file);
            }
            Choice::Tools => self.open_menu(Self::tools_entries(), self.menu_at)?,
            Choice::Sure(t) => {
                let (title, word) = match t {
                    Tool::Restart => ("Redémarrer le PC ?", "redémarrer"),
                    Tool::Recovery => ("Ouvrir le démarrage avancé ?", "redémarrer"),
                    Tool::Firmware => ("Redémarrer dans le BIOS ?", "redémarrer"),
                    _ => ("Éteindre le PC ?", "éteindre"),
                };
                let list = vec![
                    Entry::Title(title.into()),
                    Entry::Separator,
                    Entry::Action("Annuler".into(), Choice::Nothing),
                    Entry::Action(format!("Oui, {word}"), Choice::Tool(t)),
                ];
                self.open_menu(list, self.menu_at)?;
            }
            Choice::AskEnd(id) => {
                let list = vec![
                    Entry::Title("Ce qui n'est pas enregistré sera perdu".into()),
                    Entry::Separator,
                    Entry::Action("Annuler".into(), Choice::Nothing),
                    Entry::Action("Oui, arrêter l'appli".into(), Choice::End(id)),
                ];
                self.open_menu(list, self.menu_at)?;
            }
            Choice::AskStop(name, all) => {
                let list = vec![
                    Entry::Title(format!("Arrêter {name} ?")),
                    Entry::Separator,
                    Entry::Action("Annuler".into(), Choice::Nothing),
                    Entry::Action("Oui, arrêter".into(), Choice::Stop(all)),
                ];
                self.open_menu(list, self.menu_at)?;
            }
            Choice::Stop(all) => shell::end_processes(all),
            Choice::End(id) => {
                if let Some(a) = self.apps.iter().find(|a| a.id == id) {
                    shell::end_task(&a.windows);
                }
            }
            Choice::Peek if self.peeking => self.end_peek(),
            Choice::Peek => {
                self.peeking = true;
                taskbar::peek();
                self.window.set_timer(TIMER_PEEK, 15_000);
            }
        }
        Ok(())
    }

    fn popups_moving(&self) -> bool {
        self.menu.as_ref().is_some_and(Menu::moving)
            || self.grid.as_ref().is_some_and(|g| g.moving())
            || self.preview.as_ref().is_some_and(Preview::moving)
            || self.genie.is_some()
            || {
                let x = Ctx {
                    com: &self.com,
                    screen: &self.screen,
                    sizes: &self.sizes,
                    theme: &self.theme,
                    settings: &self.settings,
                    world: &self.world,
                    animate: self.animate,
                };
                self.desk.moving(x)
            }
    }

    fn popups_frame(&mut self, elapsed: f32) {
        if self.genie.as_ref().is_some_and(|g| !g.frame()) {
            self.genie = None;
        }
        let (desk, x) = self.split();
        desk.frame(x, elapsed);
        let (animate, s, t) = (self.animate, &self.sizes, &self.theme);
        if let Some(g) = &mut self.grid {
            let opening = !g.popup.shown();
            g.frame(&self.com, elapsed, animate, s, t);
            if opening {
                // Le dock reste devant la grille.
                self.window.show();
            }
        }
        if let Some(p) = &mut self.preview {
            p.frame(elapsed, animate, s, t);
        }
        if let Some(m) = &mut self.menu {
            m.frame(elapsed, animate, s, t);
        }
    }

    // ---- mouvement -----------------------------------------------------------------------

    fn zoom_target(&self) -> f32 {
        let over = self
            .cursor
            .is_some_and(|(_, y)| y as f32 > self.sizes.room - self.sizes.icon);
        f32::from(self.animate && over && !self.dragging())
    }

    fn hidden_target(&self) -> f32 {
        let wanted = self.covered || self.settings.dodge && self.touched && !self.held;
        let busy = self.menu.is_some() || self.grid.is_some() || self.preview.is_some();
        f32::from(wanted && !busy && !self.dragging())
    }

    /// La souris touche le bas de l'écran.
    fn at_edge(&self) -> bool {
        let ((x, y), w) = (screen::cursor(), self.screen.work);
        x >= w[0] && x < w[2] && y >= w[3] - EDGE && y < w[3]
    }

    fn dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.dragging)
    }

    fn moving(&self) -> bool {
        self.zoom != self.zoom_target()
            || self.hidden != self.hidden_target()
            || self.apps.iter().any(|a| a.launched.is_some())
    }

    fn step(&mut self, elapsed: f32) {
        let animate = self.animate;
        let toward = |v: f32, target: f32, speed: f32| {
            let next = v + (target - v) * (1.0 - (-elapsed * speed).exp());
            if !animate || (next - target).abs() < 0.004 {
                target
            } else {
                next
            }
        };
        self.zoom = toward(self.zoom, self.zoom_target(), 15.0);
        self.hidden = toward(self.hidden, self.hidden_target(), 12.0);
        for a in &mut self.apps {
            a.launched = a
                .launched
                .filter(|t| t.elapsed().as_secs_f32() < BOUNCE_LIMIT);
        }
    }

    /// Hauteur montrée à l'écran, comptée depuis le bas de la surface.
    fn shown_height(&self) -> i32 {
        let s = &self.sizes;
        let busy = self.zoom > 0.0
            || self.label.is_some()
            || self.cursor.is_some()
            || self.apps.iter().any(|a| a.launched.is_some());
        let room = if busy { s.room } else { s.shadow };
        (room + s.bar + s.margin) as i32
    }

    fn draw(&mut self) {
        let s = self.sizes;
        let (x, y) = self.origin();
        let bottom = y + self.surface.h as i32;
        if self.hidden >= 1.0 {
            // Bande invisible au bas de l'écran : y passer la souris fait revenir le dock.
            // Rien ne reste devant une fenêtre plein écran.
            let sense = u32::from(!self.covered) << 24;
            self.edge.pixels().fill(sense);
            let part = (0, 0, self.edge.w as i32, EDGE);
            let at = (self.screen.work[0], bottom - EDGE);
            self.window.present(&self.edge, part, at);
            return;
        }
        let height = self.shown_height();
        let top = self.surface.h as i32 - height;
        let (w, h) = (self.surface.w, self.surface.h);
        let middle = w as f32 / 2.0;
        let px = self.surface.pixels();
        px.fill(0);
        let mut c = Canvas { w, h, px };
        let zoom = Zoom {
            max: s.zoom,
            reach: s.reach(),
            cursor: self.cursor.map_or(self.last_x, |p| p.0 as f32 - middle),
            amount: self.zoom,
        };
        let length = layout(&self.slots, s.gap, &zoom, &mut self.places);
        let whole = (length / 2.0 + s.side()).round();
        let bar = Rect {
            x: middle - whole,
            y: s.room,
            w: whole * 2.0,
            h: s.bar,
        };
        draw::bar(&mut c, bar, &s, &self.glass, &self.theme);
        let base = s.room + s.baseline();
        let dragged = self
            .press
            .as_ref()
            .filter(|p| p.dragging)
            .map(|p| p.id.as_str());
        for (part, &(at, size)) in self.parts.iter().zip(&self.places) {
            let left = if self.zoom == 0.0 {
                (middle + at).round()
            } else {
                middle + at
            };
            match *part {
                Part::Separator => draw::separator(&mut c, left, base, size, &s, &self.theme),
                Part::Weather => {
                    if let Some(m) = &self.weather {
                        let (left, top) = (left.round() as usize, (base - s.icon) as usize);
                        for (y, row) in m.px.chunks_exact(m.w).enumerate() {
                            let line = &mut c.px[(top + y) * w + left..][..m.w];
                            for (o, p) in line.iter_mut().zip(row) {
                                *o = core_portable::paint::over(*o, *p);
                            }
                        }
                    }
                }
                Part::Background => {
                    let hot = self.label.as_ref().is_some_and(|l| l.0 == Part::Background);
                    draw::arrow(&mut c, left + size / 2.0, base, hot, &s, &self.theme);
                }
                Part::Power => {
                    let hot = self.label.as_ref().is_some_and(|l| l.0 == Part::Power);
                    draw::power(&mut c, left + size / 2.0, base, hot, &s, &self.theme);
                }
                Part::Clock => self.clock.draw(&mut c, left.round(), base, &s, &self.theme),
                Part::Grid => self.grid_icon.draw(&mut c, left, base, size, s.icon, 255),
                Part::Trash => self.trash.draw(&mut c, left, base, size, s.icon, 255),
                Part::App(i) => {
                    let a = &self.apps[i];
                    if dragged != Some(a.id.as_str()) {
                        let hop = a.launched.map_or(0.0, |t| {
                            let p = (t.elapsed().as_secs_f32() / BOUNCE_SECONDS).fract();
                            18.0 * s.k * 4.0 * p * (1.0 - p)
                        });
                        if let Some(icon) = self.icons.get(&a.id) {
                            icon.draw(&mut c, left, base - hop, size, s.icon, 255);
                        }
                    }
                    if !a.windows.is_empty() {
                        let active = self.active.is_some_and(|w| a.windows.contains(&w));
                        let calls = a.windows.iter().any(|w| self.calls.contains(w));
                        let mark = (active, calls);
                        draw::indicator(&mut c, left + size / 2.0, base, mark, &s, &self.theme);
                    }
                }
            }
        }
        if let (Some(id), Some((cx, cy))) = (dragged, self.cursor) {
            let half = s.icon / 2.0;
            let out = (cy as f32) < s.room - 24.0 * s.k;
            if let Some(icon) = self.icons.get(id) {
                let alpha = if out { 120 } else { 255 };
                icon.draw(
                    &mut c,
                    cx as f32 - half,
                    cy as f32 + half,
                    s.icon,
                    s.icon,
                    alpha,
                );
            }
        } else if self.preview.is_none()
            && self.menu.is_none()
            && let Some((part, mask)) = &self.label
            && let Some(i) = self.parts.iter().position(|p| p == part)
        {
            let (at, size) = self.places[i];
            let above = base - size - 12.0 * s.k;
            draw::label(&mut c, mask, middle + at + size / 2.0, above, &s);
        }
        // En s'effaçant, le dock descend derrière la barre des tâches.
        let slide = (self.hidden * (s.bar + s.margin)).round() as i32;
        let shown = (height - slide).max(1);
        let part = (0, top, w as i32, shown);
        self.window
            .present(&self.surface, part, (x, bottom - shown));
    }
}

/// Hauteur de la bande sensible, en pixels.
const EDGE: i32 = 3;

fn edge(screen: &Screen) -> Outcome<Surface> {
    let w = screen.work;
    Ok(Surface::new((w[2] - w[0]).max(1) as usize, EDGE as usize)?)
}

/// Durée jusqu'au changement de minute, en millisecondes.
fn until_next_minute() -> u32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let ms = now.map_or(0, |d| (d.as_millis() % 60_000) as u32);
    60_000 - ms + 20
}

/// Applications épinglées à la barre de Windows, dans le même ordre.
fn taskbar_pins(com: &Com, catalog: &Catalog) -> Vec<String> {
    let raw = personal::taskbar_order();
    let mut found: Vec<(usize, String)> = Vec::new();
    for link in personal::taskbar_links(com) {
        // Un raccourci absent de la liste est un reste d'une ancienne épingle.
        let Some(at) = pinned::position(&raw, &link.file) else {
            continue;
        };
        let name = link.file[..link.file.len() - 4].to_owned();
        // Windows garde ce nom anglais quelle que soit la langue.
        let aumid = if name == "File Explorer" {
            Some("Microsoft.Windows.Explorer".to_owned())
        } else {
            link.aumid
        };
        let target = link.target.unwrap_or(name);
        let id = match catalog.owner(aumid.as_deref(), &target) {
            Some(app) => app.id.clone(),
            None if Path::new(&target).is_absolute() => target,
            None => continue,
        };
        found.push((at, id));
    }
    // Les applications du Store n'ont pas de raccourci : seule leur identité est notée.
    for (id, _) in catalog.iter().filter(|a| a.0.contains('!')) {
        if let Some(at) = pinned::position(&raw, id) {
            found.push((at, id.to_owned()));
        }
    }
    found.sort();
    let mut ids: Vec<String> = Vec::new();
    for (_, id) in found {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}
