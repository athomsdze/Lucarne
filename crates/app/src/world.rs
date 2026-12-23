//! Ce que le PC et le monde racontent : musique, son, météo, réseau, heure.

use crate::google::{Ask, Found, Google, News};
use core_portable::clean::{self, Report};
use core_portable::date::Moment;
use core_portable::ics::{self, Event};
use core_portable::paint::Image;
use core_portable::settings::Settings;
use core_portable::theme::{Rgb, dominant};
use core_portable::video;
use core_portable::weather::{
    City, Forecast, city_path, forecast_path, read_cities, read_city, read_forecast,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime};
use sys_windows::apps::Com;
use sys_windows::media::{Media, Order, Track};
use sys_windows::sound::{AppSound, Volume};
use sys_windows::system::{self, Load, Meter, Zone};
use sys_windows::update::{self, Ready};
use sys_windows::web::{self, Host};
use sys_windows::window::{Wake, wake};
use sys_windows::windows_list::Window;
use sys_windows::{capture, google, history, personal, wic};

const WEATHER_EVERY: Duration = Duration::from_secs(30 * 60);
/// Jamais plus d'une demande par quart d'heure, même après un échec.
const WEATHER_RETRY: Duration = Duration::from_secs(15 * 60);
const UPDATE_EVERY: Duration = Duration::from_secs(30 * 60);
const PHOTO: usize = 720;

/// Accès à Google pour les boutons des widgets.
static SESSION: LazyLock<google::Session> = LazyLock::new(google::Session::default);

pub enum Job {
    City(Option<City>),
    Forecast(Option<Forecast>),
    Brightness(Option<f32>),
    Photos(Option<PathBuf>),
    /// Photo décodée pour le widget, et son fichier.
    Photo(Option<(Image, PathBuf)>),
    Calendar(Option<PathBuf>),
    Wallpaper(bool),
    /// Villes proposées pour ce texte.
    Cities(String, Vec<(City, String)>),
    /// Taille de chaque groupe, et applications à fermer pour aller plus loin.
    Measured([u64; clean::COUNT], Vec<&'static str>),
    Cleaned(Report),
    /// Temps lu dans la fenêtre qui joue ce titre.
    Seen(String, Option<(f64, f64, Instant)>),
    /// Miniature de la vidéo de ce titre.
    Cover(String, Option<Image>),
    /// Nouvelle version contrôlée, prête à installer.
    Update(Option<Ready>),
    Google(News),
}

/// Miniature YouTube d'une vidéo de Stream Tube. Lent : à appeler hors du fil principal.
pub fn video_cover(title: &str) -> Option<Image> {
    let all = history::recent();
    let id = video::find(all.iter().map(String::as_str), title)?;
    let bytes = web::get(Host::Covers, &video::cover_path(&id))?;
    wic::from_bytes(&bytes, 320, 180).ok()
}

/// Demandes de miniature pour un même titre : l'historique peut s'écrire un peu après.
const COVER_TRIES: u8 = 8;

/// Image montrée quand l'application n'en donne pas.
struct StandIn {
    title: String,
    image: Arc<Image>,
    colors: [Rgb; 2],
    /// Demandes de vraie miniature déjà faites, et date de la dernière.
    tries: u8,
    last: Option<Instant>,
}

/// Regards rapprochés dans la fenêtre qui joue, pour un même titre.
const GLANCES: u8 = 12;

/// Ce qu'on a déjà regardé de la lecture en cours.
#[derive(Default)]
struct Glance {
    title: String,
    waiting: bool,
    tries: u8,
    last: Option<Instant>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Idle,
    Measuring,
    Ready,
    /// Attend la confirmation de l'utilisateur.
    Asking,
    Cleaning,
    Done(Report),
}

#[derive(Default)]
pub struct Cleaner {
    pub stage: Stage,
    pub sizes: [u64; clean::COUNT],
    pub open: Vec<&'static str>,
}

impl Cleaner {
    pub fn total(&self, on: &[bool; clean::COUNT]) -> u64 {
        let chosen = self.sizes.iter().zip(on).filter(|(_, on)| **on);
        chosen.map(|(v, _)| v).sum()
    }
}

#[derive(Clone, Copy)]
pub enum Timer {
    Running(Instant),
    Paused(Duration),
}

/// Temps pendant lequel l'île reste après une pause.
const PAUSE: Duration = Duration::from_secs(60);

pub struct World {
    pub media: Option<Media>,
    pub track: Option<Track>,
    /// Début de la pause en cours. Vide si rien n'a joué depuis que Lucarne regarde.
    paused: Option<Instant>,
    /// Dernière annonce de version examinée.
    notice: Option<SystemTime>,
    /// Dernière question posée à GitHub.
    sought: Option<Instant>,
    pub volume: Option<Volume>,
    pub level: Option<(f32, bool)>,
    /// Son de l'application qui joue, réglé depuis l'île.
    pub app_sound: AppSound,
    pub app_level: Option<(f32, bool)>,
    pub online: bool,
    pub privacy: (bool, bool),
    pub battery: Option<(u8, bool)>,
    pub keyboard: Option<&'static str>,
    pub now: Moment,
    pub load: Load,
    meter: Meter,
    /// Processeur, une valeur par relevé.
    pub history: Vec<f32>,
    pub forecast: Option<Forecast>,
    asked: Option<Instant>,
    pub brightness: Option<f32>,
    pub focus: Option<Timer>,
    pub events: Vec<Event>,
    pub zones: Vec<(String, Option<Zone>)>,
    pub photo: Option<Image>,
    photos: Vec<PathBuf>,
    photo_at: usize,
    /// La photo montrée a fait son temps ; elle reste jusqu'à l'arrivée de la suivante.
    photo_old: bool,
    photo_busy: bool,
    /// Nom de l'application active.
    pub active: String,
    /// Nom de l'application qui joue.
    pub source_name: String,
    pub startup: bool,
    pub cleaner: Cleaner,
    pub google: Google,
    stand_in: Option<StandIn>,
    glance: Glance,
    sender: Sender<Job>,
    pub jobs: Receiver<Job>,
}

impl World {
    pub fn new(com: &Com, s: &Settings) -> Self {
        let (sender, jobs) = channel();
        let volume = Volume::new(com).ok();
        let mut w = Self {
            media: Media::start().ok(),
            track: None,
            paused: None,
            notice: None,
            sought: None,
            level: volume.as_ref().and_then(Volume::get),
            volume,
            app_sound: AppSound::default(),
            app_level: None,
            online: system::online(),
            privacy: personal::privacy(),
            battery: system::battery(),
            keyboard: system::keyboard(),
            now: system::now(),
            load: Load::default(),
            meter: Meter::default(),
            history: vec![],
            forecast: None,
            asked: None,
            brightness: None,
            focus: None,
            events: vec![],
            zones: vec![],
            photo: None,
            photos: vec![],
            photo_at: 0,
            photo_old: false,
            photo_busy: false,
            active: String::new(),
            source_name: String::new(),
            startup: personal::starts_with_windows(),
            cleaner: Cleaner::default(),
            google: Google::default(),
            stand_in: None,
            glance: Glance::default(),
            sender,
            jobs,
        };
        system::watch_network();
        personal::watch_privacy();
        w.measure();
        w.google.follow(&google::load());
        w.reload(s);
        w
    }

    /// Relit ce qui dépend des réglages.
    pub fn reload(&mut self, s: &Settings) {
        let keys: Vec<String> = s.zones.iter().map(|z| z.1.clone()).collect();
        let names = s.zones.iter().map(|z| z.0.clone());
        self.zones = names.zip(Zone::find(&keys)).collect();
        self.events = s.calendar.as_deref().map(read_calendar).unwrap_or_default();
        self.photos = s
            .photos
            .clone()
            .or_else(personal::pictures)
            .map(|d| list_photos(&d))
            .unwrap_or_default();
        self.photo = None;
    }

    /// Travail lent, hors du fil d'affichage.
    pub fn work(&self, f: impl FnOnce() -> Job + Send + 'static) {
        let sender = self.sender.clone();
        // Sans fil disponible, le travail est simplement abandonné.
        let _ = std::thread::Builder::new()
            .name("travail".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                if sender.send(f()).is_ok() {
                    wake(Wake::Job);
                }
            });
    }

    /// Regarde si une nouvelle version vient d'être déposée ou publiée.
    pub fn look_for_update(&mut self) {
        if !update::installed() {
            return;
        }
        let stamp = update::stamp();
        let local = stamp.is_some() && stamp != self.notice;
        let online = self.sought.is_none_or(|t| t.elapsed() >= UPDATE_EVERY);
        if !local && !online {
            return;
        }
        self.notice = stamp;
        if online {
            self.sought = Some(Instant::now());
        }
        // L'un après l'autre : les deux écrivent le même fichier.
        self.work(move || {
            let current = env!("CARGO_PKG_VERSION");
            let found = local.then(|| update::prepare(current)).flatten();
            Job::Update(found.or_else(|| online.then(|| update::download(current)).flatten()))
        });
    }

    /// Des comptes ont pu changer : les accès gardés ne valent plus.
    pub fn follow_google(&mut self) {
        SESSION.forget();
        self.google.follow(&google::load());
    }

    /// Nouveautés des comptes Google, au plus toutes les trois minutes.
    pub fn look_at_google(&mut self) {
        if self.online && self.google.due() {
            self.work(|| Job::Google(News::Fresh(google::refresh())));
        }
    }

    /// Cherche ce qui est écrit dans le widget des mails, ou du Drive.
    pub fn search_google(&mut self, mail: bool) {
        let Some((query, emails)) = self.google.next_search(mail) else {
            return;
        };
        self.work(move || {
            let mut out = Found {
                mail,
                ..Found::default()
            };
            let mut heard = false;
            for e in emails {
                let done = if mail {
                    SESSION.search_mails(&e, &query).map(|all| {
                        out.mails.extend(all.into_iter().map(|m| (e.clone(), m)));
                    })
                } else {
                    SESSION.search(&e, &query).map(|all| {
                        out.files.extend(all.into_iter().map(|f| (e.clone(), f)));
                    })
                };
                match done {
                    Ok(()) => heard = true,
                    Err(b) => out.trouble = Some(b),
                }
            }
            out.files.sort_by_key(|f| std::cmp::Reverse(f.1.at));
            out.mails.sort_by_key(|m| std::cmp::Reverse(m.1.at));
            if heard {
                out.trouble = None;
            }
            out.query = query;
            Job::Google(News::Found(out))
        });
    }

    pub fn send_files(&mut self) {
        let Some((to, stop)) = self.google.next_sending() else {
            return;
        };
        let sender = self.sender.clone();
        self.work(move || {
            let all = to.files.iter().map(Path::new);
            let total = all.clone().filter_map(crate::page::measure);
            let total = total.map(|f| f.size).sum();
            let (mut done, mut last) = (0, Instant::now());
            let mut follow = |more: u64| {
                done += more;
                if last.elapsed() > Duration::from_millis(200) || more == 0 {
                    last = Instant::now();
                    let news = Job::Google(News::Sending(done, total));
                    if sender.send(news).is_ok() {
                        wake(Wake::Job);
                    }
                }
                !stop.load(Ordering::Relaxed)
            };
            let mut all = all;
            let sent =
                all.try_for_each(|f| SESSION.upload(&to.account, f, &to.folder, &mut follow));
            Job::Google(News::Sent(to, sent))
        });
    }

    pub fn ask_google(&mut self, ask: Ask) {
        match ask {
            Ask::Import => self.work(|| {
                let file = personal::choose(false);
                Job::Google(News::Imported(file.map(|f| google::import(&f))))
            }),
            Ask::Connect(_) if self.google.connecting => {}
            Ask::Connect(hint) => {
                self.google.connecting = true;
                self.work(move || Job::Google(News::Connected(google::connect(&hint))));
            }
            Ask::Do(account, thread, action) => {
                self.google.act(&account, &thread, action);
                self.work(move || {
                    let done = SESSION.touch(&account, &thread, action);
                    Job::Google(News::Done(account, thread, action, done))
                });
            }
            Ask::Scroll(mail, by, room) => self.google.scroll(mail, by, room),
            Ask::Remove(email) => {
                self.work(move || Job::Google(News::Removed(google::remove(&email))));
            }
            Ask::Typing(mail, on) => self.google.type_in(mail, on),
            Ask::Typed(mail, text) => {
                self.google.typed(mail, text);
                self.search_google(mail);
            }
            Ask::Leave(mail) => {
                self.google.type_in(mail, false);
                self.google.typed(mail, String::new());
            }
            Ask::Over(size) => self.google.over = size,
            Ask::Send(to) => {
                self.google.over = None;
                self.google.queue.push(to);
                self.send_files();
            }
            Ask::Stop => {
                if let Some(s) = &self.google.sending {
                    s.stop.store(true, Ordering::Relaxed);
                }
            }
            Ask::Reload => {
                if self.online {
                    self.google.reload();
                    self.look_at_google();
                }
            }
            Ask::NextMail => self.google.next(true),
            Ask::NextDrive => self.google.next(false),
        }
    }

    pub fn find_city(&self, name: String) {
        self.work(move || {
            Job::City(web::get(Host::Cities, &city_path(&name)).and_then(|b| read_city(&b)))
        });
    }

    /// Le morceau n'a pas d'image, et aucune n'est prête pour ce titre.
    pub fn lacks_cover(&self) -> bool {
        self.track.as_ref().is_some_and(|t| {
            let ready = self.stand_in.as_ref().is_some_and(|s| s.title == t.title);
            t.cover.is_none() && !ready
        })
    }

    pub fn stand_in(&mut self, image: Image) {
        let title = self
            .track
            .as_ref()
            .map_or(String::new(), |t| t.title.clone());
        self.stand_in = Some(StandIn {
            title,
            colors: dominant(&image.px),
            image: Arc::new(image),
            tries: 0,
            last: None,
        });
    }

    /// Demande la vraie miniature, tant que l'icône la remplace.
    pub fn find_cover(&mut self) {
        let (Some(t), Some(s)) = (&self.track, &mut self.stand_in) else {
            return;
        };
        // 1, 2, 4 puis 8 secondes entre deux essais.
        let wait = Duration::from_secs(1 << s.tries.min(3));
        let soon = s.last.is_some_and(|l| l.elapsed() < wait);
        if t.title != s.title || !history::known(&t.source) || s.tries >= COVER_TRIES || soon {
            return;
        }
        (s.tries, s.last) = (s.tries + 1, Some(Instant::now()));
        let title = t.title.clone();
        self.work(move || {
            let image = Com::new().ok().and_then(|_com| video_cover(&title));
            Job::Cover(title, image)
        });
    }

    /// Rend vrai si l'image du morceau a changé.
    pub fn cover_found(&mut self, title: &str, image: Image) -> bool {
        let Some(s) = self.stand_in.as_mut().filter(|s| s.title == title) else {
            return false;
        };
        s.colors = dominant(&image.px);
        (s.image, s.tries) = (Arc::new(image), COVER_TRIES);
        self.dress();
        true
    }

    /// Le morceau vient avec sa propre image : elle passe avant la nôtre.
    pub fn drop_stand_in(&mut self) {
        self.stand_in = None;
    }

    /// Donne au morceau son image de remplacement.
    pub fn dress(&mut self) {
        if let (Some(t), Some(s)) = (&mut self.track, &self.stand_in)
            && s.title == t.title
        {
            (t.cover, t.colors) = (Some(s.image.clone()), s.colors);
        }
    }

    /// La fenêtre qui joue a encore quelque chose à nous apprendre pendant la lecture.
    pub fn watching(&self) -> bool {
        self.playing() && self.track.as_ref().is_some_and(|t| t.blind)
    }

    /// La lecture vient de changer (reprise, pause) : on recommence à regarder souvent.
    pub fn look_again(&mut self) {
        self.glance.tries = 0;
    }

    /// Titre dont il faut regarder la fenêtre maintenant.
    pub fn glance_due(&self) -> Option<String> {
        let t = self.track.as_ref()?;
        let g = &self.glance;
        if t.title.is_empty() || !t.blind || g.waiting {
            return None;
        }
        let wait = match () {
            () if g.title != t.title => Duration::ZERO,
            // La position compte seule ; une relecture rattrape un saut dans la vidéo.
            () if !t.timed && g.tries < GLANCES => Duration::from_secs(2),
            () => Duration::from_secs(10),
        };
        let ready = g.last.is_none_or(|l| l.elapsed() >= wait);
        ready.then(|| t.title.clone())
    }

    /// `sure` : le titre de la fenêtre confirme déjà la vidéo.
    pub fn look(&mut self, title: String, window: Option<(Window, bool)>) {
        if self.glance.title != title {
            self.glance = Glance::default();
            self.glance.title.clone_from(&title);
        }
        self.glance.last = Some(Instant::now());
        // Fenêtre réduite ou cachée : on attend, sans compter un essai.
        let Some((w, sure)) = window else {
            return;
        };
        (self.glance.waiting, self.glance.tries) = (true, self.glance.tries.saturating_add(1));
        self.work(move || {
            let time = capture::look(w, &title, sure);
            Job::Seen(title, time)
        });
    }

    pub fn seen(&mut self, title: &str, time: Option<(f64, f64, Instant)>) {
        self.glance.waiting = false;
        let current = self.track.as_ref().is_some_and(|t| t.title == title);
        if let (true, Some((at, length, when)), Some(m)) = (current, time, &self.media) {
            m.order(Order::Found(at, length, when));
        }
    }

    /// Couleurs de la pochette en cours, quand il y en a une.
    pub fn palette(&self) -> Option<[core_portable::theme::Rgb; 2]> {
        let t = self.track.as_ref()?;
        t.cover.as_ref().map(|_| t.colors)
    }

    pub fn find_cities(&self, name: String) {
        self.work(move || {
            let found = web::get(Host::Cities, &city_path(&name));
            Job::Cities(name, found.map_or(vec![], |b| read_cities(&b)))
        });
    }

    /// Calcule ce que le nettoyage libérerait, sans rien toucher.
    pub fn measure_junk(&mut self) {
        self.cleaner.stage = Stage::Measuring;
        self.work(|| {
            let (now, running) = (SystemTime::now(), sys_windows::clean::running());
            let (mut sizes, mut open) = ([0; clean::COUNT], vec![]);
            for s in clean::spots(&sys_windows::clean::roots()) {
                match s.blocked(&running) {
                    Some(app) if !open.contains(&app) => open.push(app),
                    Some(_) => {}
                    None => sizes[s.group] += s.measure(now).bytes,
                }
            }
            sizes[clean::BIN] = sys_windows::clean::bin().0;
            Job::Measured(sizes, open)
        });
    }

    /// Vide les groupes choisis. Seulement après confirmation.
    pub fn sweep_junk(&mut self, on: [bool; clean::COUNT]) {
        self.cleaner.stage = Stage::Cleaning;
        self.work(move || {
            let (now, running) = (SystemTime::now(), sys_windows::clean::running());
            let mut all = Report::default();
            for s in clean::spots(&sys_windows::clean::roots()) {
                if on[s.group] && s.blocked(&running).is_none() {
                    all.add(s.sweep(now));
                }
            }
            if on[clean::BIN] {
                let (bytes, files) = sys_windows::clean::bin();
                if files > 0 && sys_windows::clean::empty_bin() {
                    all.add(Report {
                        bytes,
                        files,
                        kept: 0,
                    });
                }
            }
            Job::Cleaned(all)
        });
    }

    /// Demande la météo si elle est ancienne, si une ville est choisie et le réseau permis.
    pub fn weather(&mut self, s: &Settings, now: bool) {
        let wait = if self.forecast.is_some() {
            WEATHER_EVERY
        } else {
            WEATHER_RETRY
        };
        let due = now || self.asked.is_none_or(|t| t.elapsed() > wait);
        let Some(city) = s.city.clone().filter(|_| s.online && self.online && due) else {
            return;
        };
        self.asked = Some(Instant::now());
        self.work(move || {
            let reply = web::get(Host::Forecast, &forecast_path(&city));
            Job::Forecast(reply.and_then(|b| read_forecast(&b)))
        });
    }

    pub fn read_brightness(&self) {
        self.work(|| Job::Brightness(system::brightness()));
    }

    pub fn measure(&mut self) {
        self.load = self.meter.read();
        self.history.push(self.load.cpu);
        let extra = self.history.len().saturating_sub(48);
        self.history.drain(..extra);
    }

    pub fn minute(&mut self) {
        self.now = system::now();
        self.battery = system::battery();
        if self.now.minute.is_multiple_of(5) {
            self.photo_old = true;
        }
    }

    /// Photo du moment, lue seulement quand un widget la montre.
    pub fn load_photo(&mut self) {
        let ready = self.photo.is_some() && !self.photo_old;
        if ready || self.photo_busy || self.photos.is_empty() {
            return;
        }
        self.photo_busy = true;
        // Quelques essais : certains fichiers peuvent être illisibles.
        let turn = self.photos.iter().cycle().skip(self.photo_at + 1);
        let tries: Vec<PathBuf> = turn.take(self.photos.len().min(8)).cloned().collect();
        self.work(move || {
            let _com = Com::new();
            let read = |p: PathBuf| Some((wic::from_file(&p, PHOTO, PHOTO).ok()?, p));
            Job::Photo(tries.into_iter().find_map(read))
        });
    }

    pub fn photo_read(&mut self, found: Option<(Image, PathBuf)>) {
        (self.photo_busy, self.photo_old) = (false, false);
        // Le dossier a pu changer pendant la lecture.
        let place = |p: &PathBuf| self.photos.iter().position(|q| q == p);
        if let Some((image, at)) = found.and_then(|(i, p)| Some((i, place(&p)?))) {
            (self.photo, self.photo_at) = (Some(image), at);
        }
    }

    /// Durée restante du minuteur.
    pub fn focus_left(&self) -> Option<Duration> {
        self.focus.map(|f| match f {
            Timer::Running(end) => end.saturating_duration_since(Instant::now()),
            Timer::Paused(left) => left,
        })
    }

    /// Prend le dernier relevé de la musique.
    pub fn listen(&mut self) {
        let new = self.media.as_ref().and_then(Media::track);
        self.paused = match (&self.track, &new) {
            (Some(old), Some(t)) if !t.playing && old.source == t.source => {
                if old.playing {
                    Some(Instant::now())
                } else {
                    self.paused
                }
            }
            _ => None,
        };
        self.track = new;
    }

    /// Une lecture en cours, ou arrêtée depuis peu : l'île a une raison d'être là.
    pub fn lively(&self) -> bool {
        self.playing() || self.paused.is_some()
    }

    /// Rend `true` une fois, quand la pause a assez duré.
    pub fn tire(&mut self) -> bool {
        let over = self.paused.is_some_and(|t| t.elapsed() > PAUSE);
        if over {
            self.paused = None;
        }
        over
    }

    /// La fin d'une pause est encore à surveiller.
    pub fn resting(&self) -> bool {
        self.paused.is_some()
    }

    pub fn playing(&self) -> bool {
        self.track.as_ref().is_some_and(|t| t.playing)
    }
}

fn read_calendar(path: &Path) -> Vec<Event> {
    core_portable::files::read_limited(path, 4 * 1024 * 1024)
        .map(|b| ics::parse(&String::from_utf8_lossy(&b), system::to_local))
        .unwrap_or_default()
}

fn list_photos(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            let e = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
            ["jpg", "jpeg", "png", "bmp"].contains(&e.to_lowercase().as_str())
        })
        .take(500)
        .collect();
    all.sort();
    all
}
