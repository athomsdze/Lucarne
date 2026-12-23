//! Étapes de l'installation et de la désinstallation. Tout reste dans le profil de l'utilisateur.

use core_portable::DATA_DIR;
use core_portable::settings::Settings;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use sys_windows::apps::Com;
use sys_windows::install::{self, Place};
use sys_windows::{page, personal, wallpaper};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LUCARNE: &str = "lucarne.exe";
const GUARDIAN: &str = "guardian.exe";
const REMOVER: &str = "desinstaller.exe";
const PROGRAMS: [(&str, &[u8]); 2] = [
    (
        LUCARNE,
        include_bytes!(concat!(env!("OUT_DIR"), "/lucarne.exe")),
    ),
    (
        GUARDIAN,
        include_bytes!(concat!(env!("OUT_DIR"), "/guardian.exe")),
    ),
];

/// Message montré tel quel à l'utilisateur.
pub type Outcome = Result<(), String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub startup: bool,
    pub desktop: bool,
}

pub struct Places {
    pub programs: PathBuf,
    pub data: PathBuf,
}

impl Places {
    pub fn find() -> Option<Self> {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        base.is_absolute().then(|| Self {
            programs: base.join("Programs").join(DATA_DIR),
            data: base.join(DATA_DIR),
        })
    }

    pub fn installed(&self) -> bool {
        self.programs.join(LUCARNE).exists()
    }
}

impl Options {
    /// Ce qui est déjà en place, ou le choix proposé la première fois.
    pub fn current(places: &Places) -> Self {
        Self {
            startup: !places.installed() || personal::starts_with_windows(),
            desktop: install::has_link(Place::Desktop),
        }
    }
}

const STILL_OPEN: &str = "Lucarne est encore ouvert. Ferme-le avec Ctrl+Alt+Q, puis recommence.";

pub fn install(places: &Places, options: Options) -> Outcome {
    if PROGRAMS.iter().any(|p| p.1.is_empty()) {
        return Err("Cet installateur est incomplet.".into());
    }
    let com = Com::new().map_err(|_| "Windows ne répond pas. Redémarre le PC.")?;
    // Un mail en cours d'écriture est d'abord proposé en brouillon.
    page::close_all(20_000);
    let running = install::close_running(12_000).map_err(|_| STILL_OPEN)?;
    // Le gardien s'arrête de lui-même juste après.
    install::wait_for_exit(&places.programs.join(GUARDIAN), 5_000);

    let failed = |what: &str| {
        let what = what.to_owned();
        move |e: io::Error| format!("{what} : {e}")
    };
    fs::create_dir_all(&places.programs).map_err(failed("Dossier impossible à créer"))?;
    fs::create_dir_all(&places.data).map_err(failed("Dossier impossible à créer"))?;
    let me = std::env::current_exe().map_err(failed("Installateur illisible"))?;
    let beside = |p: &Path| p.with_file_name("data");
    for old in running.iter().chain([&me]).map(|p| beside(p)) {
        adopt(&old, &places.data).map_err(failed("Réglages impossibles à reprendre"))?;
    }
    let remover = fs::read(&me).map_err(failed("Installateur illisible"))?;
    let mut size = remover.len();
    for (name, bytes) in PROGRAMS {
        place(&places.programs.join(name), bytes).map_err(failed("Copie impossible"))?;
        size += bytes.len();
    }
    let exe = places.programs.join(LUCARNE);
    let remove = places.programs.join(REMOVER);
    if me != remove {
        place(&remove, &remover).map_err(failed("Copie impossible"))?;
    }
    install::add_link(&com, Place::StartMenu, &exe)
        .map_err(|e| format!("Raccourci impossible à créer : {}", e.message()))?;
    if options.desktop {
        // Un bureau protégé n'empêche pas d'utiliser Lucarne.
        let _ = install::add_link(&com, Place::Desktop, &exe);
    } else {
        install::remove_link(Place::Desktop);
    }
    if options.startup || personal::starts_with_windows() {
        personal::start_program(&exe, options.startup);
    }
    if !install::register(&places.programs, &exe, &remove, VERSION, size as u64) {
        return Err("Windows a refusé d'inscrire Lucarne dans ses applications.".into());
    }
    Ok(())
}

/// Reprend les réglages d'une version portable. Ceux déjà installés ne sont jamais remplacés.
fn adopt(old: &Path, data: &Path) -> io::Result<()> {
    if !old.is_dir() || old == data {
        return Ok(());
    }
    let (from, to) = (old.join("dock.json"), data.join("dock.json"));
    if from.exists() && !to.exists() {
        fs::copy(from, to)?;
    }
    // Un fond d'écran créé par Lucarne vit dans son dossier : il déménage avec lui.
    let Some(now) = wallpaper::path().map(PathBuf::from) else {
        return Ok(());
    };
    if now.parent() == Some(old)
        && let Some(name) = now.file_name()
    {
        let moved = data.join(name);
        fs::copy(&now, &moved)?;
        wallpaper::set(&moved.to_string_lossy());
    }
    Ok(())
}

/// Remplace un programme sans jamais laisser de fichier à moitié écrit.
fn place(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (new, old) = (path.with_extension("new"), path.with_extension("old"));
    fs::write(&new, bytes)?;
    let _ = fs::remove_file(&old);
    // Un programme ouvert peut changer de nom, pas être écrasé.
    let had = path.exists();
    if had {
        fs::rename(path, &old)?;
    }
    if let Err(e) = fs::rename(&new, path) {
        if had {
            fs::rename(&old, path)?;
        }
        return Err(e);
    }
    let _ = fs::remove_file(&old);
    Ok(())
}

pub fn launch(places: &Places) {
    // Par l'Explorateur : même si l'installateur est administrateur, Lucarne ne l'est jamais.
    sys_windows::launch::open(&places.programs.join(LUCARNE).display().to_string());
}

/// Rétablit Windows d'abord : si cela échoue, rien n'est retiré.
pub fn uninstall(places: &Places, erase: bool) -> Outcome {
    let _com = Com::new().map_err(|_| "Windows ne répond pas. Redémarre le PC.")?;
    page::close_all(20_000);
    install::close_running(12_000).map_err(|_| STILL_OPEN)?;
    install::wait_for_exit(&places.programs.join(GUARDIAN), 5_000);
    let exe = places.programs.join(LUCARNE);
    if exe.exists() {
        let done = Command::new(&exe).arg("--restore-system").status();
        if !done.is_ok_and(|s| s.success()) {
            return Err("La barre de Windows n'a pas pu être rétablie. Rien n'est retiré.".into());
        }
    }
    personal::start_program(&exe, false);
    install::remove_link(Place::StartMenu);
    install::remove_link(Place::Desktop);
    for name in [LUCARNE, GUARDIAN, REMOVER] {
        let path = places.programs.join(name);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("{name} ne peut pas être retiré : {e}"));
            }
            _ => {}
        }
        let _ = fs::remove_file(path.with_extension("old"));
    }
    // Refusé par Windows si le dossier contient autre chose : ce fichier-là reste.
    let _ = fs::remove_dir(&places.programs);
    if erase {
        erase_data(&places.data)?;
    }
    install::unregister();
    Ok(())
}

fn erase_data(data: &Path) -> Outcome {
    let Ok(all) = fs::read_dir(data) else {
        return Ok(());
    };
    let mut used = wallpaper::path().map(PathBuf::from);
    if used.as_ref().is_some_and(|p| p.parent() == Some(data)) {
        // Le fond créé par Lucarne laisse la place à celui d'avant, s'il existe encore.
        let settings = Settings::load(&data.join("dock.json")).ok().flatten();
        let before = settings.and_then(|s| s.wallpaper_before);
        if before.is_some_and(|b| Path::new(&b).is_file() && wallpaper::set(&b)) {
            used = None;
        }
    }
    for path in all.flatten().map(|f| f.path()) {
        // Sinon le bureau deviendrait noir : ce fichier reste.
        if used.as_ref() == Some(&path) {
            continue;
        }
        let done = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        done.map_err(|e| format!("Réglages impossibles à effacer : {e}"))?;
    }
    let _ = fs::remove_dir(data);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lucarne-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn remplacement_du_programme() {
        let dir = folder("place");
        let file = dir.join("a.exe");
        place(&file, b"un").unwrap();
        place(&file, b"deux").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"deux");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reglages_repris_sans_ecraser() {
        let dir = folder("adopt");
        let (old, data) = (dir.join("data"), dir.join("profil"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(old.join("dock.json"), "ancien").unwrap();
        adopt(&old, &data).unwrap();
        assert_eq!(fs::read(data.join("dock.json")).unwrap(), b"ancien");
        fs::write(data.join("dock.json"), "choisi").unwrap();
        adopt(&old, &data).unwrap();
        assert_eq!(fs::read(data.join("dock.json")).unwrap(), b"choisi");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn effacement_des_seuls_reglages() {
        let dir = folder("erase");
        fs::create_dir_all(dir.join("state")).unwrap();
        fs::write(dir.join("dock.json"), "{}").unwrap();
        erase_data(&dir).unwrap();
        assert!(!dir.exists());
        assert_eq!(erase_data(&dir), Ok(()));
    }
}
