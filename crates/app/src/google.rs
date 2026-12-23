//! Comptes Google : état gardé en mémoire, et les widgets Mails et Drive.

use crate::ui::{Act, Ui, font};
use crate::widgets::{bytes, header, hint};
use core_portable::bridge::{Given, Target};
use core_portable::date::Moment;
use core_portable::glyphs::Glyph;
use core_portable::google::{File, Mail, Safe, when};
use core_portable::paint::color;
use core_portable::theme::Rgb;
use core_portable::vector::Shape;
use core_portable::widgets::Size;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use sys_windows::google::{Action, Block, Failure, Fresh};
use sys_windows::popup::{Input, Key};
use sys_windows::system;

const EVERY: Duration = Duration::from_secs(3 * 60);
/// Une couleur par compte, dans l'ordre d'ajout.
const TINTS: [Rgb; 6] = [
    [128, 156, 204],
    [217, 119, 74],
    [104, 170, 140],
    [160, 130, 190],
    [206, 92, 88],
    [150, 168, 96],
];

pub fn tint(i: usize) -> Rgb {
    TINTS[i % TINTS.len()]
}

/// Demandes venues des boutons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Choisir le fichier d'identité donné par Google.
    Import,
    /// Ajouter un compte, ou autoriser à nouveau celui-ci.
    Connect(String),
    /// Agir sur une conversation : compte, conversation, action.
    Do(String, String, Action),
    /// Molette : mails ou Drive, sens, nombre de lignes visibles.
    Scroll(bool, i32, usize),
    Remove(String),
    /// La recherche des mails, ou du Drive, prend ou rend le clavier.
    Typing(bool, bool),
    Typed(bool, String),
    /// Ferme la recherche des mails, ou du Drive.
    Leave(bool),
    /// Des fichiers passent au-dessus du widget Drive de cette taille.
    Over(Option<Size>),
    Send(Place),
    Stop,
    /// Regarder tout de suite s'il y a du nouveau.
    Reload,
    /// Compte suivant dans le widget des mails, ou du Drive.
    NextMail,
    NextDrive,
}

/// Où envoyer des fichiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub account: String,
    pub folder: String,
    pub name: String,
    pub files: Vec<String>,
}

pub struct Sending {
    pub to: Place,
    what: String,
    pub done: u64,
    pub total: u64,
    pub stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Found {
    /// Recherche des mails, ou du Drive.
    pub mail: bool,
    pub query: String,
    /// Compte et fichier.
    pub files: Vec<(String, File)>,
    pub mails: Vec<(String, Mail)>,
    /// Aucun compte n'a pu répondre.
    pub trouble: Option<Block>,
}

pub enum News {
    Found(Found),
    /// Octets partis, sur ce total.
    Sending(u64, u64),
    Sent(Place, Result<(), Block>),
    Imported(Option<bool>),
    Connected(Result<String, Failure>),
    Removed(bool),
    Done(String, String, Action, Result<(), Block>),
    Fresh(Vec<Fresh>),
}

/// Recherche d'un widget.
#[derive(Default)]
struct Search {
    typing: bool,
    query: String,
    found: Option<Found>,
    searching: bool,
}

impl Search {
    fn wanted(&self) -> &str {
        self.query.trim()
    }

    /// Le widget montre des résultats.
    fn looking(&self) -> bool {
        self.wanted().chars().count() >= 2
    }
}

#[derive(Default)]
pub struct Google {
    pub client: bool,
    pub accounts: Vec<Fresh>,
    /// Le navigateur attend l'utilisateur.
    pub connecting: bool,
    reading: bool,
    /// Le relevé en cours a été demandé par le bouton.
    reloading: bool,
    asked: Option<Instant>,
    /// 0 : tous les comptes ; sinon le rang du compte, à partir de 1.
    mail_of: usize,
    drive_of: usize,
    /// Première ligne montrée.
    mail_at: usize,
    drive_at: usize,
    /// Recherche du Drive, puis des mails.
    search: [Search; 2],
    pub over: Option<Size>,
    pub sending: Option<Sending>,
    pub queue: Vec<Place>,
}

impl Google {
    /// Reprend les comptes du coffre ; ceux déjà lus gardent leur contenu.
    pub fn follow(&mut self, s: &Safe) {
        self.client = s.client.is_some();
        let mut old = std::mem::take(&mut self.accounts);
        let before = old.len();
        for k in &s.keys {
            let known = old.iter().position(|a| a.email == k.email);
            self.accounts.push(match known {
                Some(i) => old.remove(i),
                None => Fresh {
                    email: k.email.clone(),
                    ..Fresh::default()
                },
            });
        }
        let same = old.is_empty() && self.accounts.len() == before;
        if !same {
            (self.mail_of, self.drive_of) = (0, 0);
            (self.mail_at, self.drive_at) = (0, 0);
        }
        self.asked = None;
    }

    /// Ce qui est montré a changé chez Google.
    pub fn stale(&mut self) {
        self.asked = None;
    }

    /// Les mails trouvés ne sont plus sûrs : ils seront relus.
    pub fn forget_mails(&mut self) {
        self.search[1].found = None;
    }

    pub fn reload(&mut self) {
        (self.reloading, self.asked) = (true, None);
    }

    /// Rend `true` si le bouton attendait un relevé et que Google n'a rien dit.
    pub fn reloaded(&mut self, all: &[Fresh]) -> bool {
        let mute = |a: &Fresh| !a.expired && a.mails.is_none() && a.unread.is_none();
        std::mem::take(&mut self.reloading) && all.iter().all(mute)
    }

    /// Montre le résultat tout de suite, sans attendre Google.
    pub fn act(&mut self, account: &str, thread: &str, action: Action) {
        let search = &mut self.search[1];
        if let Some(f) = &mut search.found {
            match action {
                Action::Trash => f.mails.retain(|(_, m)| m.thread != thread),
                Action::Star(on) => f
                    .mails
                    .iter_mut()
                    .filter(|m| m.1.thread == thread)
                    .for_each(|m| m.1.starred = on),
                // Il peut revenir dans les résultats : ils seront relus.
                Action::Untrash => search.found = None,
            }
        }
        let Some(a) = self.accounts.iter_mut().find(|a| a.email == account) else {
            return;
        };
        let Some(all) = &mut a.mails else { return };
        match action {
            Action::Trash => all.retain(|m| m.thread != thread),
            Action::Star(on) => all
                .iter_mut()
                .filter(|m| m.thread == thread)
                .for_each(|m| m.starred = on),
            Action::Untrash => {}
        }
    }

    pub fn scroll(&mut self, mail: bool, by: i32, room: usize) {
        let of = if mail { self.mail_of } else { self.drive_of };
        let count = |a: &Fresh| match mail {
            true => a.mails.as_ref().map_or(0, Vec::len),
            false => a.files.as_ref().map_or(0, Vec::len),
        };
        let all: usize = if self.looking(mail) {
            if mail {
                self.letters(of).count()
            } else {
                self.results(of).count()
            }
        } else {
            self.shown(of).map(|a| count(a.1)).sum()
        };
        let at = if mail {
            &mut self.mail_at
        } else {
            &mut self.drive_at
        };
        *at = at
            .saturating_add_signed(by as isize)
            .min(all.saturating_sub(room));
    }

    /// Nombre de lignes visibles.
    pub fn room(&self, mail: bool, size: Size) -> usize {
        match (size, mail) {
            (Size::S, true) if self.looking(true) => 3,
            (Size::S, _) => 0,
            (Size::M, true) => 3,
            (Size::L, true) => 8,
            (Size::M, false) => 2,
            (Size::L, false) if self.looking(false) => 6,
            (Size::L, false) => 3,
        }
    }

    fn looking(&self, mail: bool) -> bool {
        self.search[usize::from(mail)].looking()
    }

    pub fn typing(&self, mail: bool) -> bool {
        self.search[usize::from(mail)].typing
    }

    pub fn type_in(&mut self, mail: bool, on: bool) {
        self.search[usize::from(mail)].typing = on;
    }

    /// Trouvailles d'une recherche, pour les comptes montrés.
    fn hits<'a, T: 'a>(
        &'a self,
        of: usize,
        mail: bool,
        pick: fn(&Found) -> &[(String, T)],
    ) -> impl Iterator<Item = (usize, &'a T)> {
        // Pendant la frappe, les résultats du texte précédent restent.
        let s = &self.search[usize::from(mail)];
        let all = s.found.iter().filter(|_| s.looking());
        all.flat_map(pick).filter_map(move |(email, one)| {
            let i = self.accounts.iter().position(|a| a.email == *email)?;
            (of == 0 || of == i + 1).then_some((i, one))
        })
    }

    fn letters(&self, of: usize) -> impl Iterator<Item = (usize, &Mail)> {
        self.hits(of, true, |f| &f.mails)
    }

    fn results(&self, of: usize) -> impl Iterator<Item = (usize, &File)> {
        self.hits(of, false, |f| &f.files)
    }

    /// Touche frappée dans la recherche.
    pub fn key(&self, mail: bool, input: Input) -> Option<Act> {
        if !self.typing(mail) {
            return None;
        }
        let mut text = self.search[usize::from(mail)].query.clone();
        match input {
            Input::Char(c) if text.chars().count() < 60 => text.push(c),
            Input::Key(Key::Backspace) => {
                text.pop()?;
            }
            Input::Key(Key::Escape) if text.is_empty() => {
                return Some(Act::Google(Ask::Typing(mail, false)));
            }
            Input::Key(Key::Escape) => text.clear(),
            Input::Key(Key::Enter) if mail => {
                let (i, m) = self.letters(self.mail_of).next()?;
                return Some(Act::Page(false, target(&self.accounts[i].email, &m.thread)));
            }
            Input::Key(Key::Enter) => {
                let (i, f) = self.results(self.drive_of).next()?;
                return Some(Act::Page(true, target(&self.accounts[i].email, &f.id)));
            }
            _ => return None,
        }
        Some(Act::Google(Ask::Typed(mail, text)))
    }

    /// Note le texte ; rend ce qu'il faut demander à Google, une seule demande à la fois.
    pub fn typed(&mut self, mail: bool, text: String) {
        if mail {
            self.mail_at = 0;
        } else {
            self.drive_at = 0;
        }
        let s = &mut self.search[usize::from(mail)];
        s.query = text;
        if !s.looking() {
            s.found = None;
        }
    }

    pub fn next_search(&mut self, mail: bool) -> Option<(String, Vec<String>)> {
        let s = &mut self.search[usize::from(mail)];
        let known = s.found.as_ref().is_some_and(|f| f.query == s.wanted());
        if s.searching || known || !s.looking() {
            return None;
        }
        s.searching = true;
        let who = self.accounts.iter().filter(|a| !a.expired);
        Some((s.wanted().into(), who.map(|a| a.email.clone()).collect()))
    }

    pub fn found(&mut self, f: Found) {
        let s = &mut self.search[usize::from(f.mail)];
        s.searching = false;
        if s.looking() {
            s.found = Some(f);
        }
    }

    /// Fichiers à envoyer, sans dossier choisi : la fenêtre le demandera.
    pub fn choose(&self, files: Vec<String>) -> Target {
        // Le poids et le nom seront lus par la fenêtre.
        let given = |path| Given {
            path,
            name: String::new(),
            size: 0,
            folder: false,
        };
        Target {
            files: files.into_iter().map(given).collect(),
            ..target(&self.drive_account(), "")
        }
    }

    /// Prochain envoi à lancer.
    pub fn next_sending(&mut self) -> Option<(Place, Arc<AtomicBool>)> {
        if self.sending.is_some() || self.queue.is_empty() {
            return None;
        }
        let to = self.queue.remove(0);
        let name = |p: &String| p.rsplit('\\').next().unwrap_or("").to_owned();
        let what = match &to.files[..] {
            [one] => name(one),
            all => format!("{} fichiers", all.len()),
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.sending = Some(Sending {
            to: to.clone(),
            what,
            done: 0,
            total: 0,
            stop: stop.clone(),
        });
        Some((to, stop))
    }

    /// Compte montré par le widget Drive ; vide s'il les montre tous.
    pub fn drive_account(&self) -> String {
        self.only(self.drive_of)
    }

    fn only(&self, of: usize) -> String {
        let a = of.checked_sub(1).and_then(|i| self.accounts.get(i));
        a.map_or(String::new(), |a| a.email.clone())
    }

    /// Rend `true` s'il est temps de demander les nouveautés, et le note.
    pub fn due(&mut self) -> bool {
        let wait = self.asked.is_some_and(|t| t.elapsed() < EVERY);
        if self.accounts.is_empty() || self.reading || wait {
            return false;
        }
        (self.reading, self.asked) = (true, Some(Instant::now()));
        true
    }

    /// Une partie illisible cette fois garde son contenu d'avant. Rend les mails non lus qui
    /// viennent d'arriver, avec leur compte.
    pub fn fresh(&mut self, all: Vec<Fresh>) -> Vec<(String, Mail)> {
        self.reading = false;
        let mut arrived = vec![];
        for new in all {
            // Retiré pendant la lecture : il ne revient pas.
            let Some(a) = self.accounts.iter_mut().find(|a| a.email == new.email) else {
                continue;
            };
            (a.expired, a.narrow) = (new.expired, new.narrow);
            if let (Some(old), Some(now)) = (&a.mails, &new.mails) {
                // Un mail plus ancien peut revenir de la corbeille : ce n'est pas une arrivée.
                let last = old.iter().map(|m| m.at).max().unwrap_or(i64::MIN);
                let is_new =
                    |m: &&Mail| m.unread && m.at >= last && !old.iter().any(|o| o.id == m.id);
                arrived.extend(
                    now.iter()
                        .filter(is_new)
                        .map(|m| (a.email.clone(), m.clone())),
                );
            }
            a.unread = new.unread.or(a.unread);
            a.mails = new.mails.or(a.mails.take());
            a.files = new.files.or(a.files.take());
            a.folders = new.folders.or(a.folders.take());
            a.space = new.space.or(a.space.take());
        }
        arrived
    }

    pub fn next(&mut self, mail: bool) {
        let n = self.accounts.len() + 1;
        if mail {
            (self.mail_of, self.mail_at) = ((self.mail_of + 1) % n, 0);
        } else {
            (self.drive_of, self.drive_at) = ((self.drive_of + 1) % n, 0);
        }
    }

    fn shown(&self, of: usize) -> impl Iterator<Item = (usize, &Fresh)> {
        let all = self.accounts.iter().enumerate();
        all.filter(move |(i, _)| of == 0 || of == i + 1)
    }
}

pub fn failure(f: Failure) -> &'static str {
    match f {
        Failure::Given => "Connexion annulée, ou pas terminée dans les cinq minutes.",
        Failure::Google => "Google n'a pas répondu comme prévu. Réessaie.",
        Failure::Denied => "Coche les deux cases d'accord, et active les API Gmail et Drive.",
        Failure::Disk => "La clé n'a pas pu être enregistrée sur ce PC.",
    }
}

/// Titre à gauche, compte montré à droite : un clic passe au suivant. `None` : rien à montrer.
fn top(ui: &mut Ui, title: &str, of: usize, next: Ask, w: f32, h: f32) -> Option<()> {
    header(ui, title);
    let g = &ui.x.world.google;
    if g.accounts.is_empty() {
        if g.connecting {
            hint(ui, w, h, &["Termine la connexion", "dans ton navigateur"]);
        } else {
            let wide = (w - 32.0).min(200.0);
            let x = (w - wide) / 2.0;
            let glyph = if next == Ask::NextMail {
                Glyph::Mail
            } else {
                Glyph::Drive
            };
            ui.glyph(glyph, w / 2.0, h / 2.0 - 18.0, 34.0, 0.5);
            ui.button("Connecter Google", x, h - 50.0, wide, true, Act::Accounts);
        }
        return None;
    }
    let target = Target {
        account: g.only(of),
        ..Target::default()
    };
    if ui.zone(
        10.0,
        9.0,
        84.0,
        26.0,
        Act::Page(next == Ask::NextDrive, target),
    ) {
        let ink = ui.ink;
        ui.fill(10.0, 9.0, 84.0, 26.0, 6.0, ink, 0.08);
    }
    // Les deux boutons des mails tiennent au bout de la ligne.
    let end = if next == Ask::NextMail && w >= 200.0 {
        w - 68.0
    } else {
        w - 16.0
    };
    if g.accounts.len() > 1 {
        let name = match of.checked_sub(1).and_then(|i| g.accounts.get(i)) {
            Some(a) => a.email.as_str(),
            None if w < 200.0 => "Tous",
            None => "Tous les comptes",
        };
        let room = end - 94.0;
        let wide = if of > 0 {
            let ink = tint(of - 1);
            ui.text(name, end, 22.0, font(12.0).right().max(room).ink(ink))
        } else {
            ui.text(name, end, 22.0, font(12.0).right().max(room).dim())
        };
        let left = end - 8.0 - wide;
        if ui.zone(left, 9.0, wide + 16.0, 26.0, Act::Google(next)) {
            let ink = ui.ink;
            ui.fill(left, 9.0, wide + 16.0, 26.0, 6.0, ink, 0.08);
        }
    }
    Some(())
}

/// Compte à reconnecter parmi ceux montrés.
fn expired(ui: &mut Ui, of: usize, w: f32, y: f32) -> bool {
    let g = &ui.x.world.google;
    let Some((_, a)) = g.shown(of).find(|a| a.1.expired) else {
        return false;
    };
    let t = format!("Reconnecter {}", a.email);
    let accent = ui.x.theme.accent;
    ui.zone(12.0, y - 12.0, w - 24.0, 24.0, Act::Accounts);
    ui.text(&t, 16.0, y, font(12.0).ink(accent).max(w - 32.0));
    true
}

fn local(at: i64) -> Moment {
    system::to_local(Moment::from_minutes(at))
}

/// Une ligne cliquable : repère du compte, titre, précision et date.
struct Line<'a> {
    account: usize,
    title: &'a str,
    note: String,
    at: i64,
    strong: bool,
    act: Act,
    /// Conversation et favori, pour les boutons d'un mail.
    mail: Option<(&'a str, bool)>,
}

fn lines(ui: &mut Ui, all: &[Line], many: bool, w: f32, top: f32, step: f32) {
    let now = ui.x.world.now;
    for (i, l) in all.iter().enumerate() {
        let y = top + i as f32 * step;
        let hot = ui.zone(8.0, y - step / 2.0, w - 16.0, step, l.act.clone());
        let ink = ui.ink;
        if hot {
            ui.fill(8.0, y - step / 2.0, w - 16.0, step, 6.0, ink, 0.07);
        }
        let left = if many {
            ui.fill(16.0, y - 12.0, 2.5, 24.0, 1.2, tint(l.account), 1.0);
            26.0
        } else {
            16.0
        };
        let used = match l.mail {
            Some((thread, starred)) if hot => {
                let email = ui.x.world.google.accounts[l.account].email.clone();
                let ask = |a| Act::Google(Ask::Do(email.clone(), thread.to_owned(), a));
                ui.round(Glyph::Trash, w - 27.0, y, 28.0, ask(Action::Trash));
                ui.round(Glyph::Star, w - 57.0, y, 28.0, ask(Action::Star(!starred)));
                if starred {
                    let ink = color(ui.x.theme.accent, 1.0);
                    ui.glyph_in(Glyph::Star, w - 57.0, y, 14.0, ink);
                }
                60.0
            }
            _ => {
                let date = when(now, local(l.at));
                let used = ui.text(&date, w - 16.0, y - 8.0, font(11.0).right().dim());
                if l.mail.is_some_and(|m| m.1) {
                    let ink = color(ui.x.theme.accent, 1.0);
                    ui.glyph_in(Glyph::Star, w - 24.0, y + 8.0, 13.0, ink);
                }
                used
            }
        };
        let room = w - left - 26.0 - used;
        let f = font(12.5).max(room);
        let f = if l.strong { f.bold() } else { f.alpha(0.85) };
        ui.text(l.title, left, y - 8.0, f);
        let f = font(11.5)
            .dim()
            .max(w - left - if l.mail.is_some() { 42.0 } else { 16.0 });
        let f = if hot { f.max(room) } else { f };
        ui.text(&l.note, left, y + 8.0, f);
    }
}

pub fn mails(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let g = &ui.x.world.google;
    let of = g.mail_of;
    let looking = g.looking(true);
    // La recherche prend la place du titre.
    let open = !g.accounts.is_empty() && (g.typing(true) || looking);
    if open {
        search_field(ui, true, 7.0, w);
    } else if top(ui, "Mails", of, Ask::NextMail, w, h).is_none() {
        return;
    }
    if looking {
        let line = |(i, m)| mail_line(g, i, m);
        let all: Vec<Line> = g.letters(of).map(line).collect();
        if all.is_empty() {
            nothing(ui, true, w, (h + 38.0) / 2.0);
        } else {
            let many = g.accounts.len() > 1;
            part(ui, all, g.mail_at, g.room(true, size), many, w, 57.0);
        }
        return;
    }
    let find = Act::Google(Ask::Typing(true, true));
    let read = g.shown(of).any(|a| a.1.unread.is_some());
    let unread: u32 = g.shown(of).filter_map(|a| a.1.unread).sum();
    if size == Size::S {
        if expired(ui, of, w, h - 20.0) {
            return;
        }
        let first = g.shown(of).next().map_or("", |a| a.1.email.as_str());
        ui.zone(
            8.0,
            40.0,
            w - 16.0,
            h - 48.0,
            Act::Page(false, target(first, "")),
        );
        let big = if read {
            unread.to_string()
        } else {
            "…".into()
        };
        ui.text(&big, 16.0, 82.0, font(48.0).max(w - 30.0));
        let word = if unread > 1 { "non lus" } else { "non lu" };
        ui.text(word, 16.0, 122.0, font(13.0).bold());
        let last = g.shown(of).filter_map(|a| a.1.mails.as_ref()?.first());
        if let Some(m) = last.max_by_key(|m| m.at) {
            ui.text(&m.from, 16.0, 142.0, font(12.0).dim().max(w - 30.0));
        }
        if !open {
            ui.round(Glyph::Search, w - 27.0, 60.0, 30.0, find);
            reload(ui, w - 27.0, 92.0, 30.0);
        }
        return;
    }
    if !open {
        ui.round(Glyph::Search, w - 23.0, 22.0, 28.0, find);
        reload(ui, w - 51.0, 22.0, 28.0);
    }
    if read && unread > 0 && !open {
        let accent = ui.x.theme.accent;
        ui.text(
            &unread.to_string(),
            56.0,
            22.0,
            font(12.0).bold().ink(accent),
        );
    }
    let mut all: Vec<Line> = Vec::new();
    for (i, a) in g.shown(of) {
        all.extend(a.mails.iter().flatten().map(|m| mail_line(g, i, m)));
    }
    list(
        ui,
        all,
        (of, g.mail_at, g.room(true, size), w, h),
        ["Boîte vide", "Je lis tes mails…"],
        { g.shown(of).any(|a| a.1.mails.is_some()) },
    );
}

/// Bouton qui relit les comptes ; pâle le temps de la lecture.
fn reload(ui: &mut Ui, x: f32, y: f32, d: f32) {
    if ui.x.world.google.reloading {
        ui.glyph(Glyph::Reload, x, y, d * 0.5, 0.3);
    } else {
        ui.round(Glyph::Reload, x, y, d, Act::Google(Ask::Reload));
    }
}

fn mail_line<'a>(g: &Google, account: usize, m: &'a Mail) -> Line<'a> {
    Line {
        account,
        title: &m.from,
        note: m.subject.clone(),
        at: m.at,
        strong: m.unread,
        act: Act::Page(false, target(&g.accounts[account].email, &m.thread)),
        mail: Some((&m.thread, m.starred)),
    }
}

/// Recherche en cours ou sans résultat.
fn nothing(ui: &mut Ui, mail: bool, w: f32, y: f32) {
    let s = &ui.x.world.google.search[usize::from(mail)];
    let text = match &s.found {
        Some(f) if f.query == s.wanted() => match f.trouble {
            Some(b) => crate::page::trouble(b).to_owned(),
            None if w < 200.0 => "Rien trouvé".into(),
            None => format!("Rien trouvé pour « {} »", s.wanted()),
        },
        _ => "Je cherche…".into(),
    };
    ui.text(&text, w / 2.0, y, font(12.5).center().dim().max(w - 32.0));
}

fn target(account: &str, item: &str) -> Target {
    Target {
        account: account.into(),
        item: item.into(),
        ..Target::default()
    }
}

/// Les plus récents d'abord, tous comptes mêlés.
fn list(
    ui: &mut Ui,
    mut all: Vec<Line>,
    (of, at, room, w, h): (usize, usize, usize, f32, f32),
    [empty, waiting]: [&str; 2],
    read: bool,
) {
    let late = expired(ui, of, w, h - 16.0);
    if all.is_empty() {
        if !late {
            hint(ui, w, h, &[if read { empty } else { waiting }]);
        }
        return;
    }
    all.sort_by_key(|l| std::cmp::Reverse(l.at));
    let many = ui.x.world.google.accounts.len() > 1;
    let room = room - usize::from(late);
    part(ui, all, at, room, many, w, 55.0);
}

/// Lignes visibles à partir de la `at`-ième, avec un repère s'il y en a d'autres. `first` : milieu
/// de la première.
#[allow(clippy::too_many_arguments)] // la liste, sa partie visible et sa place
fn part(ui: &mut Ui, mut all: Vec<Line>, at: usize, room: usize, many: bool, w: f32, first: f32) {
    let count = all.len();
    let at = at.min(count.saturating_sub(room));
    all.drain(..at);
    all.truncate(room);
    if count > room {
        // Où l'on en est dans la liste.
        let (tall, ink) = (room as f32 * 38.0, ui.ink);
        let each = tall / count as f32;
        let top = first - 19.0 + each * at as f32;
        ui.fill(w - 5.0, top, 2.0, each * room as f32, 1.0, ink, 0.25);
    }
    lines(ui, &all, many, w, first, 38.0);
}

/// Contour en pointillé d'un endroit où lâcher des fichiers.
fn dashes(ui: &mut Ui, (x, y, w, h): (f32, f32, f32, f32), ink: Rgb, alpha: f32) {
    let (mut s, k, r) = (Shape::new(), ui.k, 9.0);
    let mut side = |from: (f32, f32), to: (f32, f32)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        // Un nombre entier de traits : le contour finit toujours proprement.
        let n = (dx.abs().max(dy.abs()) / 9.0).round().max(1.0);
        for i in 0..n as usize {
            let at = |v: f32| ui.point(from.0 + dx * v / n, from.1 + dy * v / n);
            s.trace(&[at(i as f32 + 0.2), at(i as f32 + 0.8)], 1.3 * k);
        }
    };
    side((x + r, y), (x + w - r, y));
    side((x + r, y + h), (x + w - r, y + h));
    side((x, y + r), (x, y + h - r));
    side((x + w, y + r), (x + w, y + h - r));
    for (cx, cy, turn) in [
        (x + w - r, y + r, 0.0),
        (x + w - r, y + h - r, 1.0),
        (x + r, y + h - r, 2.0),
        (x + r, y + r, 3.0),
    ] {
        let line: Vec<_> = (0..=4)
            .map(|i| {
                let (sin, cos) = ((turn + 0.15 + 0.7 * i as f32 / 4.0) * FRAC_PI_2).sin_cos();
                ui.point(cx + sin * r, cy - cos * r)
            })
            .collect();
        s.trace(&line, 1.3 * k);
    }
    ui.c.ink(&s, color(ink, alpha));
}

/// Case où lâcher des fichiers, pendant qu'ils passent au-dessus.
fn tile(
    ui: &mut Ui,
    (x, y, w, h): (f32, f32, f32, f32),
    (glyph, name, account): (Glyph, &str, Option<usize>),
    act: Act,
) {
    let hot = ui.zone(x, y, w, h, act);
    let (ink, accent) = (ui.ink, ui.x.theme.accent);
    ui.fill(
        x,
        y,
        w,
        h,
        9.0,
        if hot { accent } else { ink },
        if hot { 0.28 } else { 0.07 },
    );
    dashes(
        ui,
        (x, y, w, h),
        if hot { accent } else { ink },
        if hot { 1.0 } else { 0.25 },
    );
    if let Some(i) = account {
        ui.fill(x + 7.0, y + h / 2.0 - 10.0, 2.5, 20.0, 1.2, tint(i), 1.0);
    }
    ui.glyph(glyph, x + 26.0, y + h / 2.0, 19.0, 0.95);
    ui.text(name, x + 42.0, y + h / 2.0, font(13.0).bold().max(w - 50.0));
}

/// Cases proposées : les derniers dossiers, puis le choix libre.
fn tiles(ui: &mut Ui, of: usize, size: Size, w: f32, h: f32) {
    let g = &ui.x.world.google;
    let free = Act::Page(true, target(&g.drive_account(), ""));
    let (top, wide, tall) = (38.0, w - 24.0, h - 50.0);
    let most = match size {
        Size::S => 0,
        Size::M => 3,
        Size::L => 7,
    };
    let many = g.accounts.len() > 1;
    let mut all: Vec<(usize, String, String)> = vec![];
    // Un seul compte montré : la racine est sans ambiguïté.
    let mut shown = g.shown(of);
    if let (Some((i, _)), None) = (shown.next(), shown.next()) {
        all.push((i, "root".into(), "Mon Drive".into()));
    }
    all.extend(folders(g, of).map(|(i, f)| (i, f.id.clone(), f.name.clone())));
    all.truncate(most);
    if all.is_empty() {
        let name = if size == Size::S {
            "Lâche ici"
        } else {
            "Lâche ici, puis choisis où"
        };
        return tile(
            ui,
            (12.0, top, wide, tall),
            (Glyph::Upload, name, None),
            free,
        );
    }
    let rows = (all.len() + 1).div_ceil(2) as f32;
    let (cw, ch) = ((wide - 8.0) / 2.0, (tall - 8.0 * (rows - 1.0)) / rows);
    let spot = |i: usize| {
        let (c, r) = ((i % 2) as f32, (i / 2) as f32);
        (12.0 + c * (cw + 8.0), top + r * (ch + 8.0), cw, ch)
    };
    let n = all.len();
    for (n, (i, folder, name)) in all.into_iter().enumerate() {
        let to = Place {
            account: g.accounts[i].email.clone(),
            folder,
            name: name.clone(),
            files: vec![],
        };
        let what = (Glyph::Folder, name.as_str(), many.then_some(i));
        tile(ui, spot(n), what, Act::Google(Ask::Send(to)));
    }
    let mut last = spot(n);
    if n.is_multiple_of(2) {
        last.2 = wide;
    }
    tile(ui, last, (Glyph::Upload, "Choisir où…", None), free);
}

/// Derniers dossiers, un de chaque compte à tour de rôle.
fn folders(g: &Google, of: usize) -> impl Iterator<Item = (usize, &File)> {
    let most = g
        .shown(of)
        .filter_map(|a| a.1.folders.as_ref())
        .map(Vec::len)
        .max();
    (0..most.unwrap_or(0)).flat_map(move |n| {
        g.shown(of)
            .filter_map(move |(i, a)| Some((i, a.folders.as_ref()?.get(n)?)))
    })
}

/// Champ de recherche, dont `y` est le haut.
fn search_field(ui: &mut Ui, mail: bool, y: f32, w: f32) {
    let s = &ui.x.world.google.search[usize::from(mail)];
    let (ink, accent) = (ui.ink, ui.x.theme.accent);
    let middle = y + 15.0;
    let act = Act::Google(Ask::Typing(mail, true));
    let hot = ui.zone(12.0, y, w - 24.0, 30.0, act);
    let alpha = if hot || s.typing { 0.12 } else { 0.07 };
    ui.fill(12.0, y, w - 24.0, 30.0, 8.0, ink, alpha);
    ui.glyph(Glyph::Search, 27.0, middle, 14.0, 0.7);
    let mut end = 40.0;
    if s.query.is_empty() {
        let t = match (mail, s.typing) {
            (true, _) if w < 200.0 => "Rechercher",
            (true, _) => "Rechercher un mail",
            (false, true) => "Écris un nom",
            (false, false) => "Rechercher un fichier",
        };
        ui.text(t, 42.0, middle - 0.5, font(12.5).dim().max(w - 82.0));
    } else {
        // Un texte long garde sa fin visible, là où l'on écrit.
        let most = (((w - 82.0) / 7.2) as usize).min(34);
        let skip = s.query.chars().count().saturating_sub(most);
        let shown: String = s.query.chars().skip(skip).collect();
        end = 42.0 + ui.text(&shown, 42.0, middle - 0.5, font(12.5).max(w - 82.0));
    }
    if mail {
        let close = Act::Google(Ask::Leave(true));
        ui.round(Glyph::Close, w - 27.0, middle, 24.0, close);
    } else if !s.query.is_empty() {
        let clear = Act::Google(Ask::Typed(false, String::new()));
        ui.round(Glyph::Close, w - 27.0, middle, 24.0, clear);
    }
    if s.typing {
        ui.fill(end + 1.0, y + 7.0, 1.5, 16.0, 0.7, accent, 1.0);
    }
}
/// Place prise et place libre. `None` tant que Google n'a rien dit.
fn space(g: &Google, of: usize) -> Option<(u64, Option<u64>)> {
    let mut all = g.shown(of).filter_map(|a| a.1.space.as_ref()).peekable();
    all.peek()?;
    let all: Vec<_> = all.collect();
    // Un seul compte illimité suffit : aucun total n'a alors de sens.
    Some((
        all.iter().map(|s| s.used).sum(),
        all.iter().map(|s| s.limit).sum(),
    ))
}

fn space_line(ui: &mut Ui, of: usize, w: f32, y: f32) {
    let Some((used, limit)) = space(&ui.x.world.google, of) else {
        return;
    };
    let Some(limit) = limit else {
        ui.text(
            &format!("{} utilisés", bytes(used)),
            16.0,
            y,
            font(12.0).dim(),
        );
        return;
    };
    let part = used as f32 / limit.max(1) as f32;
    let ink = if part > 0.9 {
        ui.x.theme.accent
    } else {
        ui.ink
    };
    let left = format!("{} libres", bytes(limit.saturating_sub(used)));
    if w < 200.0 {
        ui.text(&left, 16.0, y, font(12.5).bold().ink(ink));
    } else {
        ui.text(&left, w - 16.0, y, font(12.0).right().bold().ink(ink));
        let t = format!("{} utilisés sur {}", bytes(used), bytes(limit));
        ui.text(&t, 16.0, y, font(12.0).dim());
    }
    ui.progress(16.0, y + 13.0, w - 32.0, part, ink);
}

/// Zone de dépôt au repos, ou envoi en cours.
fn landing(ui: &mut Ui, of: usize, (x, y, w, h): (f32, f32, f32, f32)) {
    let g = &ui.x.world.google;
    let (ink, accent) = (ui.ink, ui.x.theme.accent);
    let middle = y + h / 2.0;
    if let Some(s) = &g.sending {
        ui.fill(x, y, w, h, 9.0, ink, 0.06);
        let part = s.done as f32 / s.total.max(1) as f32;
        let t = format!("{} %", (part * 100.0).min(99.0) as u32);
        let stop = Act::Google(Ask::Stop);
        if w < 200.0 {
            ui.text(&t, x + 12.0, middle - 10.0, font(24.0));
            ui.round(Glyph::Close, x + w - 20.0, middle - 10.0, 26.0, stop);
        } else {
            let to = format!("Vers {}  ·  {t}", s.to.name);
            ui.text(
                &s.what,
                x + 14.0,
                middle - 14.0,
                font(12.5).bold().max(w - 60.0),
            );
            ui.text(&to, x + 14.0, middle + 4.0, font(12.0).dim().max(w - 60.0));
            ui.round(Glyph::Close, x + w - 22.0, middle - 6.0, 28.0, stop);
        }
        ui.progress(x + 14.0, y + h - 12.0, w - 28.0, part, accent);
        return;
    }
    let act = Act::Page(true, target(&g.drive_account(), ""));
    let late = g.shown(of).find(|a| a.1.expired || a.1.narrow);
    let (act, late) = match late {
        Some((_, a)) => (Act::Accounts, Some((a.expired, a.email.clone()))),
        None => (act, None),
    };
    let hot = ui.zone(x, y, w, h, act);
    ui.fill(x, y, w, h, 9.0, ink, if hot { 0.08 } else { 0.03 });
    dashes(ui, (x, y, w, h), ink, if hot { 0.5 } else { 0.28 });
    if let Some((gone, email)) = late {
        let t = if gone {
            "Reconnecter ce compte"
        } else {
            "Autoriser ce compte"
        };
        let f = font(12.5).center().bold().ink(accent).max(w - 16.0);
        ui.text(t, x + w / 2.0, middle - 8.0, f);
        ui.text(
            &email,
            x + w / 2.0,
            middle + 10.0,
            font(11.5).center().dim().max(w - 16.0),
        );
    } else if w < 200.0 {
        ui.glyph(Glyph::Upload, x + w / 2.0, middle - 12.0, 24.0, 0.85);
        ui.text(
            "Glisse ici",
            x + w / 2.0,
            middle + 15.0,
            font(12.5).center().bold(),
        );
    } else {
        let left = x + w / 2.0 - 100.0;
        ui.glyph(Glyph::Upload, left + 12.0, middle, 24.0, 0.85);
        ui.text(
            "Glisse tes fichiers ici",
            left + 36.0,
            middle - 9.0,
            font(13.0).bold(),
        );
        ui.text(
            "ou clique pour ouvrir Drive",
            left + 36.0,
            middle + 9.0,
            font(12.0).dim(),
        );
    }
}

pub fn drive(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let g = &ui.x.world.google;
    let of = g.drive_of;
    if top(ui, "Drive", of, Ask::NextDrive, w, h).is_none() {
        return;
    }
    if g.over == Some(size) {
        return tiles(ui, of, size, w, h);
    }
    if size == Size::S {
        landing(ui, of, (12.0, 38.0, w - 24.0, 78.0));
        space_line(ui, of, w, 135.0);
        return;
    }
    search_field(ui, false, 36.0, w);
    let many = g.accounts.len() > 1;
    let line = |i: usize, f: &'_ File| {
        (
            i,
            f.kind.to_owned(),
            f.at,
            target(&g.accounts[i].email, &f.id),
        )
    };
    let make = |i, f| {
        let (account, note, at, to) = line(i, f);
        Line {
            account,
            title: &f.name,
            note,
            at,
            strong: false,
            act: Act::Page(true, to),
            mail: None,
        }
    };
    let room = g.room(false, size);
    if g.looking(false) {
        let first = 88.0;
        let all: Vec<Line> = g.results(of).map(|(i, f)| make(i, f)).collect();
        if all.is_empty() {
            nothing(ui, false, w, (h + 66.0) / 2.0);
        } else {
            part(ui, all, g.drive_at, room, many, w, first);
        }
        if size == Size::L {
            space_line(ui, of, w, 323.0);
        }
        return;
    }
    if size == Size::M {
        landing(ui, of, (12.0, 73.0, w - 24.0, 57.0));
        space_line(ui, of, w, 143.0);
        return;
    }
    landing(ui, of, (12.0, 74.0, w - 24.0, 66.0));
    let quick: Vec<_> = folders(g, of).take(3).collect();
    let each = (w - 24.0 - 12.0) / 3.0;
    for (n, (i, f)) in quick.iter().enumerate() {
        let x = 12.0 + n as f32 * (each + 6.0);
        let hot = ui.zone(
            x,
            149.0,
            each,
            32.0,
            Act::Page(true, target(&g.accounts[*i].email, &f.id)),
        );
        let ink = ui.ink;
        ui.fill(
            x,
            149.0,
            each,
            32.0,
            8.0,
            ink,
            if hot { 0.13 } else { 0.07 },
        );
        let shade = color(if many { tint(*i) } else { ink }, 0.95);
        ui.glyph_in(Glyph::Folder, x + 16.0, 165.0, 15.0, shade);
        ui.text(&f.name, x + 29.0, 164.5, font(12.0).max(each - 36.0));
    }
    let mut all: Vec<Line> = vec![];
    for (i, a) in g.shown(of) {
        all.extend(a.files.iter().flatten().map(|f| make(i, f)));
    }
    if all.is_empty() {
        let read = g.shown(of).any(|a| a.1.files.is_some());
        let t = if read {
            "Aucun fichier"
        } else {
            "Je lis ton Drive…"
        };
        ui.text(t, w / 2.0, 245.0, font(12.5).center().dim());
    } else {
        all.sort_by_key(|l| std::cmp::Reverse(l.at));
        part(ui, all, g.drive_at, room, many, w, 205.0);
    }
    space_line(ui, of, w, 323.0);
}
/// Deux comptes inventés, pour les images de contrôle.
#[cfg(feature = "snapshot")]
pub fn example(now: Moment) -> Google {
    use core_portable::google::{FOLDER, Space};
    let base = now.minutes();
    let accounts = [("lou@exemple.fr", 0), ("lou.travail@exemple.fr", 7)]
        .map(|(email, shift)| Fresh {
            email: email.into(),
            expired: false,
            narrow: false,
            unread: Some(3 + shift as u32),
            mails: Some(
                [
                    ("Camille Morel", "Photos du week-end", 20),
                    (
                        "SNCF Connect",
                        "Ton billet pour Rennes, avec un objet vraiment très long",
                        300,
                    ),
                    ("Banque", "Relevé disponible", 1700),
                    ("Association", "Réunion de janvier", 9000),
                ]
                .into_iter()
                .map(|(from, subject, ago)| Mail {
                    id: "1".into(),
                    thread: "1".into(),
                    from: from.into(),
                    subject: subject.into(),
                    at: base - ago - shift,
                    unread: ago < 500,
                    starred: ago == 300,
                })
                .collect(),
            ),
            files: Some(
                [("Budget 2027", "Sheets", 90), ("Rapport.pdf", "PDF", 2000)]
                    .into_iter()
                    .map(|(name, kind, ago)| File {
                        id: "1".into(),
                        name: name.into(),
                        kind,
                        link: String::new(),
                        at: base - ago - shift,
                    })
                    .collect(),
            ),
            folders: Some(
                ["Photos", "Travaux", "Recettes", "Voyage à Rennes"]
                    .into_iter()
                    .skip((shift / 7) as usize)
                    .map(|name| File {
                        id: "1".into(),
                        name: name.into(),
                        kind: FOLDER,
                        link: String::new(),
                        at: base,
                    })
                    .collect(),
            ),
            space: Some(Space {
                used: 9 << 30,
                limit: Some(15 << 30),
            }),
        })
        .into();
    Google {
        client: true,
        accounts,
        ..Google::default()
    }
}

#[cfg(feature = "snapshot")]
impl Google {
    /// États à dessiner sans rien demander à Google.
    pub fn pretend(&mut self, what: &str) {
        match what {
            "recherche" => {
                let s = &mut self.search[0];
                (s.typing, s.query) = (true, "budget".into());
                let all = self.accounts.iter();
                let files = all.flat_map(|a| {
                    let f = a.files.iter().flatten().take(1);
                    f.map(|f| (a.email.clone(), f.clone()))
                });
                let files = files.collect();
                self.search[0].found = Some(Found {
                    query: "budget".into(),
                    files,
                    ..Found::default()
                });
            }
            "relire" => self.reloading = true,
            "chercher" => self.search[1].typing = true,
            "mails-trouves" => {
                let all = self.accounts.iter();
                let mails = all.flat_map(|a| {
                    let m = a.mails.iter().flatten().take(1);
                    m.map(|m| (a.email.clone(), m.clone()))
                });
                let mails = mails.collect();
                let s = &mut self.search[1];
                (s.typing, s.query) = (true, "photos".into());
                s.found = Some(Found {
                    mail: true,
                    query: "photos".into(),
                    mails,
                    ..Found::default()
                });
            }
            "envoi" => {
                self.queue.push(Place {
                    account: self.accounts[0].email.clone(),
                    folder: "1".into(),
                    name: "Photos".into(),
                    files: vec!["C:\\Plage.jpg".into()],
                });
                self.next_sending();
                if let Some(s) = &mut self.sending {
                    (s.done, s.total) = (62, 100);
                }
            }
            "depot" => self.over = Some(Size::L),
            "depot-m" => self.over = Some(Size::M),
            "depot-s" => self.over = Some(Size::S),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_portable::google::Key as Access;

    #[test]
    fn plusieurs_comptes() {
        let key = |email: &str| Access {
            email: email.into(),
            refresh: "x".into(),
        };
        let mut g = Google::default();
        assert!(!g.due(), "aucun compte");
        let mut safe = Safe::default();
        safe.add(key("a"));
        safe.add(key("b"));
        g.follow(&safe);
        assert!(g.due());
        assert!(!g.due(), "déjà en cours");
        let new = |email: &str, unread| Fresh {
            email: email.into(),
            unread,
            ..Fresh::default()
        };
        g.fresh(vec![
            new("a", Some(4)),
            new("b", Some(1)),
            new("parti", Some(9)),
        ]);
        assert_eq!(g.accounts.len(), 2);
        // Sans réseau, l'ancien nombre reste.
        g.fresh(vec![new("a", None)]);
        assert_eq!(g.accounts[0].unread, Some(4));
        // Le bouton n'attend pas les trois minutes, et signale un silence une seule fois.
        assert!(!g.due());
        g.reload();
        assert!(g.due());
        assert!(g.reloaded(&[new("a", None)]) && !g.reloaded(&[new("a", None)]));
        g.reload();
        assert!(!g.reloaded(&[new("a", None), new("b", Some(1))]));
        g.fresh(vec![]);
        g.next(true);
        assert_eq!(g.shown(g.mail_of).map(|a| a.0).collect::<Vec<_>>(), [0]);
        g.next(true);
        g.next(true);
        assert_eq!(g.shown(g.mail_of).count(), 2);
        // Seul un vrai nouveau mail non lu est annoncé, jamais le premier relevé.
        let mail = |id: &str, at, unread| Mail {
            id: id.into(),
            thread: id.into(),
            from: String::new(),
            subject: String::new(),
            at,
            unread,
            starred: false,
        };
        let with = |mails| Fresh {
            mails: Some(mails),
            ..new("a", None)
        };
        assert!(g.fresh(vec![with(vec![mail("1", 5, true)])]).is_empty());
        let got = g.fresh(vec![with(vec![
            mail("3", 9, true),
            mail("2", 8, false),
            mail("1", 5, true),
            mail("0", 2, true),
        ])]);
        assert_eq!(got.iter().map(|m| &m.1.id).collect::<Vec<_>>(), ["3"]);
        g.scroll(true, 1, 3);
        g.scroll(true, 1, 3);
        assert_eq!(g.mail_at, 1, "la liste ne dépasse pas sa fin");
        g.scroll(true, -1, 3);
        g.act("a", "3", Action::Trash);
        g.act("a", "1", Action::Star(true));
        let all = g.accounts[0].mails.as_ref().unwrap();
        assert!(all.len() == 3 && all[1].starred);
        safe.keys.remove(0);
        g.follow(&safe);
        assert_eq!((g.accounts.len(), g.accounts[0].unread), (1, Some(1)));
    }

    #[test]
    fn recherche_et_envoi() {
        let mut g = Google::default();
        g.accounts.push(Fresh {
            email: "a".into(),
            ..Fresh::default()
        });
        g.typed(false, "b".into());
        assert!(g.next_search(false).is_none(), "une lettre ne suffit pas");
        g.typed(false, "bu".into());
        assert_eq!(g.next_search(false).unwrap().0, "bu");
        g.typed(false, "bud".into());
        assert!(
            g.next_search(false).is_none(),
            "une seule demande à la fois"
        );
        g.found(Found {
            query: "bu".into(),
            ..Found::default()
        });
        assert_eq!(
            g.next_search(false).unwrap().0,
            "bud",
            "le texte a changé depuis"
        );
        // Les mails ont leur propre recherche.
        assert!(!g.looking(true) && g.key(true, Input::Char('x')).is_none());
        g.type_in(true, true);
        g.typed(true, "photos".into());
        assert_eq!(g.next_search(true).unwrap().0, "photos");
        let mail = Mail {
            id: "1".into(),
            thread: "t".into(),
            from: String::new(),
            subject: String::new(),
            at: 1,
            unread: false,
            starred: false,
        };
        g.found(Found {
            mail: true,
            query: "photos".into(),
            mails: vec![("a".into(), mail.clone()), ("parti".into(), mail)],
            ..Found::default()
        });
        assert_eq!(g.letters(0).count(), 1, "un compte retiré ne montre rien");
        let open = g.key(true, Input::Key(Key::Enter));
        assert!(matches!(open, Some(Act::Page(false, t)) if t.item == "t"));
        g.act("a", "t", Action::Trash);
        assert_eq!(g.letters(0).count(), 0);
        g.act("a", "t", Action::Untrash);
        assert!(g.next_search(true).is_some(), "relu après une annulation");
        let to = |f: &str| Place {
            account: "a".into(),
            folder: "x".into(),
            name: "X".into(),
            files: vec![f.into()],
        };
        g.queue = vec![to("C:\\un.txt"), to("C:\\deux.txt")];
        assert_eq!(g.next_sending().unwrap().0.files, ["C:\\un.txt"]);
        assert_eq!(g.sending.as_ref().unwrap().what, "un.txt");
        assert!(g.next_sending().is_none(), "chacun son tour");
        g.sending = None;
        assert!(g.next_sending().is_some());
    }
}
