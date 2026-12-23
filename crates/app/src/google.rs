//! Comptes Google : état gardé en mémoire, et les widgets Mails et Drive.

use crate::ui::{Act, Ui, font};
use crate::widgets::{bytes, header, hint};
use core_portable::bridge::Target;
use core_portable::date::Moment;
use core_portable::glyphs::Glyph;
use core_portable::google::{Mail, Safe, when};
use core_portable::paint::color;
use core_portable::theme::Rgb;
use core_portable::widgets::Size;
use std::time::{Duration, Instant};
use sys_windows::google::{Action, Block, Failure, Fresh};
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
    /// Compte suivant dans le widget des mails, ou du Drive.
    NextMail,
    NextDrive,
}

pub enum News {
    Imported(Option<bool>),
    Connected(Result<String, Failure>),
    Removed(bool),
    Done(String, String, Action, Result<(), Block>),
    Fresh(Vec<Fresh>),
}

#[derive(Default)]
pub struct Google {
    pub client: bool,
    pub accounts: Vec<Fresh>,
    /// Le navigateur attend l'utilisateur.
    pub connecting: bool,
    reading: bool,
    asked: Option<Instant>,
    /// 0 : tous les comptes ; sinon le rang du compte, à partir de 1.
    mail_of: usize,
    drive_of: usize,
    /// Première ligne montrée.
    mail_at: usize,
    drive_at: usize,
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

    /// Montre le résultat tout de suite, sans attendre Google.
    pub fn act(&mut self, account: &str, thread: &str, action: Action) {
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
        let all: usize = self.shown(of).map(|a| count(a.1)).sum();
        let at = if mail {
            &mut self.mail_at
        } else {
            &mut self.drive_at
        };
        *at = at
            .saturating_add_signed(by as isize)
            .min(all.saturating_sub(room));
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
    if g.accounts.len() > 1 {
        let name = match of.checked_sub(1).and_then(|i| g.accounts.get(i)) {
            Some(a) => a.email.as_str(),
            None if w < 200.0 => "Tous",
            None => "Tous les comptes",
        };
        let room = w - 110.0;
        let wide = if of > 0 {
            let ink = tint(of - 1);
            ui.text(name, w - 16.0, 22.0, font(12.0).right().max(room).ink(ink))
        } else {
            ui.text(name, w - 16.0, 22.0, font(12.0).right().max(room).dim())
        };
        let left = w - 24.0 - wide;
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

/// Nombre de lignes visibles.
pub fn room(size: Size) -> usize {
    match size {
        Size::S => 0,
        Size::M => 3,
        Size::L => 8,
    }
}

pub fn mails(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let g = &ui.x.world.google;
    let of = g.mail_of;
    if top(ui, "Mails", of, Ask::NextMail, w, h).is_none() {
        return;
    }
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
        return;
    }
    if read && unread > 0 {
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
        all.extend(a.mails.iter().flatten().map(|m| Line {
            account: i,
            title: &m.from,
            note: m.subject.clone(),
            at: m.at,
            strong: m.unread,
            act: Act::Page(false, target(&a.email, &m.thread)),
            mail: Some((&m.thread, m.starred)),
        }));
    }
    list(
        ui,
        all,
        (of, g.mail_at, size, w, h),
        ["Boîte vide", "Je lis tes mails…"],
        { g.shown(of).any(|a| a.1.mails.is_some()) },
    );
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
    (of, at, size, w, h): (usize, usize, Size, f32, f32),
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
    let (count, room) = (all.len(), room(size) - usize::from(late));
    let at = at.min(count.saturating_sub(room));
    all.drain(..at);
    all.truncate(room);
    let many = ui.x.world.google.accounts.len() > 1;
    if count > room {
        // Où l'on en est dans la liste.
        let (tall, ink) = (room as f32 * 38.0, ui.ink);
        let part = tall / count as f32;
        ui.fill(
            w - 5.0,
            36.0 + part * at as f32,
            2.0,
            part * room as f32,
            1.0,
            ink,
            0.25,
        );
    }
    lines(ui, &all, many, w, 55.0, 38.0);
}

pub fn drive(ui: &mut Ui, size: Size, w: f32, h: f32) {
    let g = &ui.x.world.google;
    let of = g.drive_of;
    if top(ui, "Drive", of, Ask::NextDrive, w, h).is_none() {
        return;
    }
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
            Act::Page(true, target(first, "")),
        );
        let spaces = || g.shown(of).filter_map(|a| a.1.space.as_ref());
        if spaces().next().is_none() {
            ui.text("…", 16.0, 82.0, font(32.0));
            return;
        }
        let used: u64 = spaces().map(|s| s.used).sum();
        // Un seul compte illimité suffit : aucun total n'a alors de sens.
        let limit: Option<u64> = spaces().map(|s| s.limit).sum();
        ui.text(&bytes(used), 16.0, 78.0, font(28.0).max(w - 30.0));
        let ink = ui.ink;
        match limit {
            Some(l) => {
                let part = used as f32 / l.max(1) as f32;
                let ink = if part > 0.9 { ui.x.theme.accent } else { ink };
                ui.text(&format!("sur {}", bytes(l)), 16.0, 106.0, font(12.5).dim());
                ui.progress(16.0, 130.0, w - 32.0, part, ink);
            }
            None => {
                ui.text("Place illimitée", 16.0, 106.0, font(12.5).dim());
            }
        }
        return;
    }
    let mut all: Vec<Line> = Vec::new();
    for (i, a) in g.shown(of) {
        all.extend(a.files.iter().flatten().map(|f| Line {
            account: i,
            title: &f.name,
            note: f.kind.into(),
            at: f.at,
            strong: false,
            act: Act::Page(true, target(&a.email, &f.id)),
            mail: None,
        }));
    }
    list(
        ui,
        all,
        (of, g.drive_at, size, w, h),
        ["Aucun fichier", "Je lis ton Drive…"],
        { g.shown(of).any(|a| a.1.files.is_some()) },
    );
}

/// Deux comptes inventés, pour les images de contrôle.
#[cfg(feature = "snapshot")]
pub fn example(now: Moment) -> Google {
    use core_portable::google::{File, Space};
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

#[cfg(test)]
mod tests {
    use super::*;
    use core_portable::google::Key;

    #[test]
    fn plusieurs_comptes() {
        let key = |email: &str| Key {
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
}
