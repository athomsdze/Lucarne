//! Fenêtres Mails et Drive : un programme à part, fermé avec sa fenêtre.
//!
//! La page affiche et demande ; tout ce qui touche à Google ou au disque se fait ici.

use crate::draw::Theme;
use core_portable::bridge::{self, Given, Order, Target};
use core_portable::google::base64url;
use core_portable::settings::Settings;
use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use sys_windows::apps::Com;
use sys_windows::google::{self, Block, Session};
use sys_windows::page::{self, Look, post};
use sys_windows::{data_dir, launch, screen, window};

/// Un fil de mails complet, avec ses images.
const MOST: usize = 48 * 1024 * 1024;

fn title(drive: bool) -> &'static str {
    if drive {
        "Drive – Lucarne"
    } else {
        "Mails – Lucarne"
    }
}

/// Ouvre la fenêtre depuis le bureau, ou réveille celle déjà ouverte.
pub fn open(drive: bool, target: &Target) {
    let text = target.write();
    if page::hand_over(title(drive), &text) {
        return;
    }
    if let Ok(me) = std::env::current_exe() {
        let mode = if drive { "--drive" } else { "--mails" };
        // Windows limite la longueur d'une commande : une longue liste suit à part.
        let long = text.len() > 8000;
        let mut start = std::process::Command::new(me);
        start.arg(mode);
        if !long {
            start.arg(&text);
        }
        // Un échec laisse simplement le widget tel quel.
        if start.spawn().is_ok() && long {
            thread::spawn(move || {
                for _ in 0..40 {
                    thread::sleep(Duration::from_millis(250));
                    if page::hand_over(title(drive), &text) {
                        break;
                    }
                }
            });
        }
    }
}

fn html() -> String {
    // Seul le script de Lucarne porte ce numéro, tiré au hasard à chaque ouverture.
    let r = RandomState::new();
    let nonce = format!("{:016x}{:016x}", r.hash_one(1), r.hash_one(2));
    let script = concat!(
        include_str!("page/commun.js"),
        include_str!("page/mails.js"),
        include_str!("page/drive.js")
    );
    // Essai avec des données inventées : absent du programme publié.
    #[cfg(feature = "snapshot")]
    let script = match std::env::var("LUCARNE_ESSAI") {
        Ok(mode) => format!(
            "window.ESSAI={mode:?};\n{}\n{script}",
            include_str!("page/essai.js")
        ),
        Err(_) => script.to_owned(),
    };
    include_str!("page/page.html")
        .replace("NONCE", &nonce)
        .replacen("\nSCRIPT\n", &format!("\n{script}\n"), 1)
}

struct Room {
    drive: bool,
    light: bool,
    accent: String,
    session: Session,
    /// Ce qu'il faut montrer, tant que la page ne l'a pas demandé.
    target: Mutex<Option<Target>>,
    /// Fichiers que l'utilisateur a lui-même donnés à la fenêtre : seuls ceux-là partent.
    given: Mutex<HashSet<String>>,
    /// Fichiers reçus par cette fenêtre : seuls ceux-là s'ouvrent.
    saved: Mutex<HashSet<String>>,
    stopped: Mutex<HashSet<u32>>,
}

pub fn run(drive: bool, target: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    screen::use_real_pixels();
    let target = target.and_then(Target::read).unwrap_or_default();
    if page::hand_over(title(drive), &target.write()) {
        return Ok(());
    }
    let dir = data_dir().ok_or("dossier de données introuvable")?;
    let settings = Settings::load(&dir.join("dock.json"))?.unwrap_or_default();
    let com = Com::new()?;
    let area = screen::primary();
    let theme = Theme::read(&com, &area, &settings.look);
    let [r, g, b] = theme.accent;
    let room = Arc::new(Room {
        drive,
        light: theme.light,
        accent: format!("#{r:02x}{g:02x}{b:02x}"),
        session: Session::default(),
        target: Mutex::default(),
        given: Mutex::default(),
        saved: Mutex::default(),
        stopped: Mutex::default(),
    });
    if let Ok(mut t) = room.target.lock() {
        *t = Some(room.welcome(target));
    }
    let [left, top, right, bottom] = area.work;
    let (w, h) = (right - left, bottom - top);
    let size = |v: f32, most: i32| ((v * area.scale) as i32).min(most * 92 / 100);
    let (wide, tall) = (size(1240.0, w), size(820.0, h));
    let look = Look {
        title: title(drive),
        light: theme.light,
        back: if theme.light {
            [247, 247, 248]
        } else {
            [20, 21, 23]
        },
        place: [left + (w - wide) / 2, top + (h - tall) / 2, wide, tall],
    };
    let hear = Box::new(move |text: String, files: Vec<PathBuf>| room.hear(&text, &files));
    let done = page::run(&look, html(), &dir.join("webview"), hear);
    if done.is_err() {
        page::alert(
            title(drive),
            "Cette fenêtre n'a pas pu s'ouvrir, ou s'est arrêtée. Elle a besoin de Microsoft \
             Edge WebView2, livré avec Windows 11. Réessaie, ou répare WebView2 dans \
             Paramètres > Applications.",
        );
    }
    Ok(done?)
}

impl Room {
    fn hear(self: &Arc<Self>, text: &str, files: &[PathBuf]) {
        // Demande d'un autre widget, transmise par `hand_over`.
        if let Some(other) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            if let Some(t) = Target::read(other) {
                let me = self.clone();
                thread::spawn(move || {
                    let t = me.welcome(t);
                    // La page s'ouvre encore : elle le recevra avec sa première réponse.
                    match me.target.lock().as_deref_mut() {
                        Ok(Some(first)) => *first = t,
                        _ => post(t.event()),
                    }
                });
            }
            return;
        }
        let Some(order) = Order::read(text) else {
            return;
        };
        let has = |all: &Mutex<HashSet<String>>, p: &str| all.lock().is_ok_and(|a| a.contains(p));
        match order {
            Order::Close => page::close(),
            // La page a choisi de rester ouverte.
            Order::Hello { id: 0 } => page::stay(),
            Order::Browse { url } => launch::browse(&url),
            Order::Changed => window::tell_main(window::Wake::Google),
            Order::Open { path } if has(&self.saved, &path) => launch::open(&path),
            Order::Reveal { path } if has(&self.saved, &path) => launch::reveal(&path),
            Order::Open { .. } | Order::Reveal { .. } => {}
            Order::Cancel { id } => {
                if let Ok(mut s) = self.stopped.lock() {
                    s.insert(id);
                }
            }
            order => {
                let (me, files) = (self.clone(), files.to_vec());
                thread::spawn(move || me.work(order, &files));
            }
        }
    }

    /// Note les fichiers donnés, et rend ce qu'il faut savoir d'eux.
    fn accept(&self, files: impl Iterator<Item = PathBuf>) -> Vec<Given> {
        let all: Vec<Given> = files.filter_map(|p| measure(&p)).collect();
        if let Ok(mut g) = self.given.lock() {
            g.extend(all.iter().map(|f| f.path.clone()));
        }
        all
    }

    fn welcome(&self, mut t: Target) -> Target {
        t.files = self.accept(t.files.iter().map(|f| PathBuf::from(&f.path)));
        t
    }

    fn work(&self, order: Order, files: &[PathBuf]) {
        let (id, result) = match order {
            Order::Hello { id } => {
                let emails: Vec<String> = emails();
                let mode = if self.drive { "drive" } else { "mails" };
                let target = self.target.lock().ok().and_then(|mut t| t.take());
                let target = target.unwrap_or_default();
                let text = bridge::hello(mode, &emails, &target, self.light, &self.accent);
                (id, Ok((200, text)))
            }
            Order::Api {
                id,
                account,
                host,
                method,
                path,
                mail,
                body,
            } => {
                let body = body.unwrap_or_default();
                let kind = if mail { "message/rfc822" } else { google::JSON };
                let body = (kind, body.as_bytes());
                let r = self.session.api(&account, host, &method, &path, body, MOST);
                let r = r.map(|(s, b)| (s, String::from_utf8_lossy(&b).into_owned()));
                (id, r)
            }
            Order::Data { id, account, path } => {
                let body = (google::JSON, &[][..]);
                let host = bridge::Service::Drive;
                let r = self.session.api(&account, host, "GET", &path, body, MOST);
                (id, r.map(|(s, b)| (s, base64url(&b))))
            }
            Order::Dropped { id } => {
                let all = self.accept(files.iter().cloned());
                (id, Ok((200, bridge::given(&all))))
            }
            Order::Upload {
                id,
                account,
                parent,
                files,
            } => (id, self.upload(id, &account, &parent, &files)),
            Order::Download {
                id,
                account,
                path,
                name,
                attachment,
            } => {
                let mut follow = self.follow(id, 0);
                let what = (path.as_str(), name.as_str());
                let r = self
                    .session
                    .download(&account, what, attachment, &mut follow);
                let r = r.map(|p| {
                    let p = p.display().to_string();
                    if let Ok(mut s) = self.saved.lock() {
                        s.insert(p.clone());
                    }
                    (200, p)
                });
                (id, r)
            }
            Order::Connect { id, account } => {
                let done = google::connect(&account);
                self.session.forget();
                window::tell_main(window::Wake::Google);
                let r = match done {
                    Ok(_) => (200, bridge::list(&emails())),
                    Err(f) => (400, crate::google::failure(f).to_owned()),
                };
                (id, Ok(r))
            }
            _ => return,
        };
        let (status, body) = result.unwrap_or_else(|b: Block| (b as u32, String::new()));
        if let Ok(mut s) = self.stopped.lock() {
            s.remove(&id);
        }
        post(bridge::answer(id, status, &body));
    }

    /// Compte les octets, prévient la page dix fois par seconde au plus, et s'arrête sur demande.
    fn follow(&self, id: u32, total: u64) -> impl FnMut(u64) -> bool {
        let (mut done, mut last) = (0, Instant::now());
        move |more| {
            done += more;
            if last.elapsed() > Duration::from_millis(100) {
                last = Instant::now();
                post(bridge::progress(id, done, total));
            }
            !self.stopped.lock().is_ok_and(|s| s.contains(&id))
        }
    }

    fn upload(
        &self,
        id: u32,
        account: &str,
        parent: &str,
        files: &[String],
    ) -> Result<(u32, String), Block> {
        let known = |f: &String| self.given.lock().is_ok_and(|g| g.contains(f));
        if !files.iter().all(known) {
            return Err(Block::Refused);
        }
        let total = files
            .iter()
            .filter_map(|f| measure(Path::new(f)))
            .map(|f| f.size)
            .sum();
        let mut follow = self.follow(id, total);
        for f in files {
            self.session
                .upload(account, Path::new(f), parent, &mut follow)?;
        }
        Ok((200, String::new()))
    }
}

fn emails() -> Vec<String> {
    google::load().keys.into_iter().map(|k| k.email).collect()
}

/// Nom et poids d'un fichier, ou d'un dossier avec tout son contenu.
pub fn measure(path: &Path) -> Option<Given> {
    fn weight(p: &Path) -> u64 {
        let Ok(m) = std::fs::symlink_metadata(p) else {
            return 0;
        };
        if m.is_dir() {
            let all = std::fs::read_dir(p).into_iter().flatten().flatten();
            return all.map(|e| weight(&e.path())).sum();
        }
        if m.is_file() { m.len() } else { 0 }
    }
    let info = std::fs::symlink_metadata(path).ok()?;
    if !path.is_absolute() || !(info.is_dir() || info.is_file()) {
        return None;
    }
    Some(Given {
        path: path.to_str()?.to_owned(),
        name: path.file_name()?.to_string_lossy().into_owned(),
        size: weight(path),
        folder: info.is_dir(),
    })
}

/// Les raisons d'un refus, pour les messages des widgets.
pub fn trouble(b: Block) -> &'static str {
    match b {
        Block::Narrow => "Autorise d'abord ce compte, une seule fois.",
        Block::Expired => "Reconnecte ce compte dans Réglages > Comptes.",
        _ => "Google n'a pas répondu. Vérifie ta connexion.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_complete() {
        let page = html();
        assert!(!page.contains("NONCE") && !page.contains("\nSCRIPT\n"));
        assert!(!page.contains("window.ESSAI"), "aucune donnée d'essai");
        // Limite de WebView2 pour une page donnée en texte.
        assert!(page.len() < 1_500_000);
        assert_ne!(page, html(), "le numéro change à chaque fois");
    }

    #[test]
    fn poids_d_un_dossier() {
        let dir = std::env::temp_dir().join(format!("lucarne-poids-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("a.txt"), "abc").unwrap();
        std::fs::write(dir.join("b/c.txt"), "de").unwrap();
        let g = measure(&dir).unwrap();
        assert!(g.folder && g.size == 5);
        assert!(measure(&dir.join("absent")).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
