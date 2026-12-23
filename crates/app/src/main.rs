//! Programme résident : le bureau Lucarne, et les commandes de secours et de diagnostic.
#![windows_subsystem = "windows"]

mod bar;
mod control;
mod desk;
mod dock;
mod draw;
mod finder;
mod genie;
mod google;
mod grid;
mod island;
mod menu;
mod options;
mod page;
mod preview;
mod toast;
mod ui;
mod visual;
mod widgets;
mod world;

use core_portable::{catalog::Catalog, restore, search};
use std::process::ExitCode;
use sys_windows::{apps, data_dir, process::attach_console, taskbar::WindowsDesktop};

const USAGE: &str = "Sans option : lance Lucarne. Commandes : --mails | --drive | --restore-system | --list-apps [recherche]";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if first.as_deref().is_some_and(|a| a != "--guarded") {
        attach_console();
    }
    match first.as_deref() {
        None | Some("--guarded") => report(dock::run()),
        Some(mode @ ("--mails" | "--drive")) => {
            report(page::run(mode == "--drive", args.next().as_deref()))
        }
        Some("--restore-system") => restore_system(),
        Some("--list-apps") => list_apps(args.next().as_deref()),
        #[cfg(feature = "snapshot")]
        Some("--snapshot") => {
            let path = args.next().unwrap_or_default();
            report(dock::snapshot(&path, &args.next().unwrap_or_default()))
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn report(result: Result<(), Box<dyn std::error::Error>>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            attach_console();
            eprintln!("Lucarne s'est arrêté : {e}");
            ExitCode::FAILURE
        }
    }
}

fn restore_system() -> ExitCode {
    let Some(dir) = data_dir() else {
        eprintln!("Dossier de données introuvable.");
        return ExitCode::FAILURE;
    };
    match restore::restore(&WindowsDesktop, &dir.join("state")) {
        Ok(restore::Outcome::Nothing) => println!("Rien à rétablir."),
        Ok(restore::Outcome::Restored) => println!("Windows est revenu à son état d'origine."),
        Ok(restore::Outcome::Fallback) => {
            println!("État d'origine illisible : barre remise visible.")
        }
        Err(e) => {
            eprintln!("Restauration impossible : {e}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn list_apps(query: Option<&str>) -> ExitCode {
    let found = apps::Com::new().and_then(|com| apps::installed(&com));
    let mut catalog = Catalog::default();
    match found {
        Ok(list) => catalog.refresh(list),
        Err(e) => {
            eprintln!("Liste des applications illisible : {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(q) = query {
        for id in search::best(q, catalog.iter(), 5) {
            println!("{}\t{id}", catalog.name(id).unwrap_or(id));
        }
    } else {
        println!("{} applications", catalog.len());
    }
    ExitCode::SUCCESS
}
