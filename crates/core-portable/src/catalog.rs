//! Catalogue des applications installées, sans aucune liste fixe.

use std::collections::BTreeMap;

pub const MAX_APPS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Identité stable fournie par Windows.
    pub id: String,
    pub name: String,
    /// Programme lancé, si Windows le connaît.
    pub target: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub added: Vec<App>,
    pub renamed: Vec<App>,
    pub removed: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    apps: BTreeMap<String, App>,
    loaded: bool,
}

impl Catalog {
    /// Remplace le contenu par une nouvelle lecture de Windows et dit ce qui a changé.
    /// La première lecture ne signale rien : ces applications étaient déjà là.
    /// Une lecture vide après une lecture réussie est tenue pour une panne et ignorée.
    pub fn refresh(&mut self, found: impl IntoIterator<Item = App>) -> Changes {
        let mut next = BTreeMap::new();
        for app in found {
            if next.len() == MAX_APPS {
                break;
            }
            if !app.id.is_empty() && !app.name.trim().is_empty() {
                next.entry(app.id.clone()).or_insert(app);
            }
        }
        let mut changes = Changes::default();
        if next.is_empty() {
            return changes;
        }
        if self.loaded {
            for (id, app) in &next {
                match self.apps.get(id) {
                    None => changes.added.push(app.clone()),
                    Some(old) if old.name != app.name => changes.renamed.push(app.clone()),
                    Some(_) => {}
                }
            }
            changes.removed = self
                .apps
                .keys()
                .filter(|k| !next.contains_key(*k))
                .cloned()
                .collect();
        }
        self.apps = next;
        self.loaded = true;
        changes
    }

    pub fn name(&self, id: &str) -> Option<&str> {
        self.apps.get(id).map(|a| a.name.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.apps
            .iter()
            .map(|(id, a)| (id.as_str(), a.name.as_str()))
    }

    pub fn get(&self, id: &str) -> Option<&App> {
        self.apps.get(id)
    }

    /// Certaines applications changent de dossier à chaque mise à jour, donc d'identité.
    /// Rend la nouvelle identité si un seul programme porte le même nom de fichier.
    pub fn moved(&self, id: &str) -> Option<&str> {
        let file = |path: &str| path.rsplit_once('\\').map(|(_, f)| f.to_lowercase());
        let wanted = file(id).filter(|_| !self.apps.contains_key(id))?;
        let mut same = self
            .apps
            .keys()
            .filter(|k| file(k).as_ref() == Some(&wanted));
        same.next()
            .filter(|_| same.next().is_none())
            .map(String::as_str)
    }

    /// Retrouve l'application d'une fenêtre, du signe le plus sûr au plus indirect.
    pub fn owner(&self, aumid: Option<&str>, exe: &str) -> Option<&App> {
        if let Some(id) = aumid
            && let Some(app) = self.apps.values().find(|a| a.id.eq_ignore_ascii_case(id))
        {
            return Some(app);
        }
        let exe = exe.to_lowercase();
        let own = stem(&exe);
        if own.is_empty() {
            return None;
        }
        let targets = || {
            self.apps
                .values()
                .filter_map(|a| Some((a, a.target.as_ref()?.to_lowercase())))
        };
        if let Some((app, _)) = targets().find(|(_, t)| *t == exe) {
            return Some(app);
        }
        // Lanceur différent du programme (Update.exe) : même nom que l'application.
        let mut named = self.apps.values().filter(|a| plain(&a.name) == plain(own));
        if let (Some(app), None) = (named.next(), named.next()) {
            return Some(app);
        }
        // Programme secondaire du même dossier (steam.exe et steamwebhelper.exe).
        targets()
            .find(|(_, t)| {
                let folder = &t[..t.rfind('\\').map_or(0, |i| i + 1)];
                stem(t).len() >= 3
                    && !folder.is_empty()
                    && exe.starts_with(folder)
                    && own.starts_with(stem(t))
            })
            .map(|(app, _)| app)
    }
    pub fn len(&self) -> usize {
        self.apps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

/// Nom du programme, sans dossier ni extension.
pub fn stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(name, _)| name)
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Tuile dessinée pour une application sans icône.
#[derive(Debug, PartialEq, Eq)]
pub struct Tile {
    /// Teinte en degrés, toujours la même pour un même nom.
    pub hue: u16,
    pub letter: char,
}

pub fn fallback_tile(name: &str) -> Tile {
    let hue = name
        .chars()
        .fold(7u32, |a, c| (a * 31 + u32::from(c) % 360) % 360) as u16;
    let letter = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .and_then(|c| c.to_uppercase().next())
        .unwrap_or('?');
    Tile { hue, letter }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str) -> App {
        App {
            id: id.into(),
            name: name.into(),
            target: None,
        }
    }

    #[test]
    fn application_installee_plus_tard() {
        let mut c = Catalog::default();
        assert_eq!(
            c.refresh([app("brave", "Brave"), app("steam", "Steam")]),
            Changes::default()
        );
        let ch = c.refresh([
            app("brave", "Brave"),
            app("steam", "Steam"),
            app("riot", "Client Riot"),
        ]);
        assert_eq!(ch.added, [app("riot", "Client Riot")]);
        assert!(ch.removed.is_empty());
        assert_eq!(c.name("riot"), Some("Client Riot"));
    }

    #[test]
    fn mise_a_jour_puis_desinstallation() {
        let mut c = Catalog::default();
        c.refresh([app("sw", "SOLIDWORKS 2025"), app("x", "X")]);
        let ch = c.refresh([app("sw", "SOLIDWORKS 2026"), app("x", "X")]);
        assert_eq!(ch.renamed, [app("sw", "SOLIDWORKS 2026")]);
        assert!(ch.added.is_empty());
        assert_eq!(c.refresh([app("x", "X")]).removed, ["sw"]);
    }

    #[test]
    fn lecture_en_panne_ne_vide_rien() {
        let mut c = Catalog::default();
        c.refresh([app("x", "X")]);
        assert_eq!(c.refresh([]), Changes::default());
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn entrees_invalides_et_plafond() {
        let mut c = Catalog::default();
        c.refresh([
            app("", "Rien"),
            app("y", "  "),
            app("z", "Z"),
            app("z", "Doublon"),
        ]);
        assert_eq!(c.iter().collect::<Vec<_>>(), [("z", "Z")]);
        c.refresh((0..5000).map(|i| app(&format!("a{i}"), "A")));
        assert_eq!(c.len(), MAX_APPS);
    }

    #[test]
    fn reconnait_les_fenetres() {
        let mut c = Catalog::default();
        let with = |id: &str, name: &str, t: &str| App {
            target: Some(t.into()),
            ..app(id, name)
        };
        c.refresh([
            with("com.discord", "Discord", r"C:\U\Discord\Update.exe"),
            with(r"{G}\Steam.exe", "Steam", r"C:\Jeux\Steam\Steam.exe"),
            with("Brave", "Brave", r"C:\P\brave.exe"),
            app("Microsoft.Notepad!App", "Bloc-notes"),
        ]);
        let who = |a: Option<&str>, exe: &str| c.owner(a, exe).map(|a| a.name.as_str());
        assert_eq!(
            who(Some("microsoft.notepad!app"), "x.exe"),
            Some("Bloc-notes")
        );
        assert_eq!(who(None, r"c:\p\BRAVE.exe"), Some("Brave"));
        assert_eq!(
            who(None, r"C:\U\Discord\app-1\Discord.exe"),
            Some("Discord")
        );
        assert_eq!(
            who(None, r"C:\Jeux\Steam\bin\steamwebhelper.exe"),
            Some("Steam")
        );
        assert_eq!(who(None, r"C:\Jeux\Steam\steamapps\jeu.exe"), None);
        assert_eq!(who(Some("inconnu"), r"D:\portable\outil.exe"), None);
        assert_eq!(who(None, ""), None);
    }

    #[test]
    fn suit_une_application_mise_a_jour() {
        let mut c = Catalog::default();
        c.refresh([
            app(r"C:\R\v2\Jeu.exe", "Jeu"),
            app(r"C:\A\outil.exe", "A"),
            app(r"C:\B\outil.exe", "B"),
        ]);
        assert_eq!(c.moved(r"C:\R\v1\jeu.exe"), Some(r"C:\R\v2\Jeu.exe"));
        assert_eq!(c.moved(r"C:\R\v2\Jeu.exe"), None);
        assert_eq!(c.moved(r"C:\C\outil.exe"), None);
        assert_eq!(c.moved("Brave"), None);
    }

    #[test]
    fn tuile_de_secours() {
        assert_eq!(fallback_tile("  élan").letter, 'É');
        assert_eq!(fallback_tile("***").letter, '?');
        assert_eq!(fallback_tile("Riot"), fallback_tile("Riot"));
        assert!(fallback_tile("\u{10FFFF}long nom").hue < 360);
    }
}
