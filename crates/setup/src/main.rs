//! Installateur de Lucarne : un seul fichier, sans droits administrateur, sans téléchargement.
//!
//! Sans option, il montre sa fenêtre. `--uninstall` retire Lucarne, `--quiet` n'affiche rien,
//! `--erase` efface aussi les réglages.
#![windows_subsystem = "windows"]

mod steps;
mod view;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use steps::{Options, Places};
use sys_windows::process::attach_console;

/// Début du nom de la copie temporaire créée par `leave`, la seule que nous effaçons.
const COPY: &str = "lucarne-retrait-";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let (remove, quiet) = (has("--uninstall"), has("--quiet"));
    let Some(places) = Places::find() else {
        return ExitCode::FAILURE;
    };
    if remove && let Some(copy) = leave(&places, &args) {
        return copy;
    }
    #[cfg(feature = "snapshot")]
    if let Some(i) = args.iter().position(|a| a == "--snapshot") {
        return done(view::snapshot(&places, &args[i + 1..]).map_err(|e| e.to_string()));
    }
    let result = if !quiet {
        view::run(places, remove).map_err(|e| e.to_string())
    } else if remove {
        steps::uninstall(&places, has("--erase"))
    } else {
        let options = Options::current(&places);
        let result = steps::install(&places, options);
        // Même après un échec, l'ancienne version doit revenir.
        if places.installed() {
            steps::launch(&places);
        }
        result
    };
    if let Ok(me) = std::env::current_exe()
        && me.starts_with(std::env::temp_dir())
        && me
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(COPY))
    {
        sys_windows::install::erase_later(&me);
    }
    done(result)
}

fn done(result: Result<(), String>) -> ExitCode {
    let Err(e) = result else {
        return ExitCode::SUCCESS;
    };
    attach_console();
    eprintln!("{e}");
    ExitCode::FAILURE
}

/// Un programme ouvert ne peut pas être effacé : la suite se passe dans une copie temporaire.
/// `None` : nous sommes déjà cette copie, ou le fichier d'installation d'origine.
fn leave(places: &Places, args: &[String]) -> Option<ExitCode> {
    let me = std::env::current_exe().ok()?;
    if !me.starts_with(&places.programs) {
        return None;
    }
    let name = format!("{COPY}{}.exe", std::process::id());
    let copy: PathBuf = std::env::temp_dir().join(name);
    std::fs::copy(&me, &copy).ok()?;
    // Hors du dossier à retirer, que Windows garderait sinon occupé.
    let mut c = Command::new(&copy);
    c.args(args)
        .current_dir(copy.parent().unwrap_or(Path::new(r"C:\")));
    Some(if c.spawn().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
