//! Comptes Google : état gardé en mémoire, et les widgets Mails et Drive.

use crate::ui::{Act, Ui, font};
use crate::widgets::{bytes, header, hint};
use core_portable::date::Moment;
use core_portable::glyphs::Glyph;
use core_portable::google::{Safe, file_link, mail_link, when};
use core_portable::theme::Rgb;
use core_portable::widgets::Size;
use std::time::{Duration, Instant};
use sys_windows::google::{Failure, Fresh};
use sys_windows::system;

const EVERY: Duration = Duration::from_secs(5 * 60);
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
    Connect,
    Remove(String),
    /// Compte suivant dans le widget des mails, ou du Drive.
    NextMail,
    NextDrive,
}

pub enum News {
    Imported(Option<bool>),
    Connected(Result<String, Failure>),
    Removed(bool),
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
}

impl Google {
    /// Reprend les comptes du coffre ; ceux déjà lus gardent leur contenu.
    pub fn follow(&mut self, s: &Safe) {
        self.client = s.client.is_some();
        let mut old = std::mem::take(&mut self.accounts);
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
        (self.mail_of, self.drive_of, self.asked) = (0, 0, None);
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

    /// Une partie illisible cette fois garde son contenu d'avant.
    pub fn fresh(&mut self, all: Vec<Fresh>) {
        self.reading = false;
        for new in all {
            // Retiré pendant la lecture : il ne revient pas.
            let Some(a) = self.accounts.iter_mut().find(|a| a.email == new.email) else {
                continue;
            };
            a.expired = new.expired;
            a.unread = new.unread.or(a.unread);
            a.mails = new.mails.or(a.mails.take());
            a.files = new.files.or(a.files.take());
            a.space = new.space.or(a.space.take());
        }
    }

    pub fn next(&mut self, mail: bool) {
        let n = self.accounts.len() + 1;
        let at = if mail {
            &mut self.mail_of
        } else {
            &mut self.drive_of
        };
        *at = (*at + 1) % n;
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
    link: String,
}

fn lines(ui: &mut Ui, all: &[Line], many: bool, w: f32, top: f32, step: f32) {
    let now = ui.x.world.now;
    for (i, l) in all.iter().enumerate() {
        let y = top + i as f32 * step;
        let hot = ui.zone(
            8.0,
            y - step / 2.0,
            w - 16.0,
            step,
            Act::Browse(l.link.clone()),
        );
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
        let date = when(now, local(l.at));
        let used = ui.text(&date, w - 16.0, y - 8.0, font(11.0).right().dim());
        let room = w - left - 26.0 - used;
        let f = font(12.5).max(room);
        let f = if l.strong { f.bold() } else { f.alpha(0.85) };
        ui.text(l.title, left, y - 8.0, f);
        let f = font(11.5).dim().max(w - left - 16.0);
        ui.text(&l.note, left, y + 8.0, f);
    }
}

fn room(size: Size) -> usize {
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
            Act::Browse(mail_link(first, None)),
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
            link: mail_link(&a.email, Some(&m.id)),
        }));
    }
    list(
        ui,
        all,
        (of, size, w, h),
        ["Boîte vide", "Je lis tes mails…"],
        { g.shown(of).any(|a| a.1.mails.is_some()) },
    );
}

/// Les plus récents d'abord, tous comptes mêlés.
fn list(
    ui: &mut Ui,
    mut all: Vec<Line>,
    (of, size, w, h): (usize, Size, f32, f32),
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
    all.truncate(room(size) - usize::from(late));
    let many = ui.x.world.google.accounts.len() > 1;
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
            Act::Browse(file_link(first, "")),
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
            link: file_link(&a.email, &f.link),
        }));
    }
    list(
        ui,
        all,
        (of, size, w, h),
        ["Aucun fichier", "Je lis ton Drive…"],
        { g.shown(of).any(|a| a.1.files.is_some()) },
    );
}

/// Deux comptes inventés, pour les images de contrôle.
#[cfg(feature = "snapshot")]
pub fn example(now: Moment) -> Google {
    use core_portable::google::{File, Mail, Space};
    let base = now.minutes();
    let accounts = [("lou@exemple.fr", 0), ("lou.travail@exemple.fr", 7)]
        .map(|(email, shift)| Fresh {
            email: email.into(),
            expired: false,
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
                    from: from.into(),
                    subject: subject.into(),
                    at: base - ago - shift,
                    unread: ago < 500,
                })
                .collect(),
            ),
            files: Some(
                [("Budget 2027", "Sheets", 90), ("Rapport.pdf", "PDF", 2000)]
                    .into_iter()
                    .map(|(name, kind, ago)| File {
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
        safe.keys.remove(0);
        g.follow(&safe);
        assert_eq!((g.accounts.len(), g.accounts[0].unread), (1, Some(1)));
    }
}
