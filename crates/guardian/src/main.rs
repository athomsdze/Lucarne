//! Gardien : attend la fin du programme résident, rétablit Windows, puis le relance.
//!
//! Usage : `guardian <pid> <dossier d'état> [programme à relancer]`
//! Un arrêt voulu retire le marqueur avant de quitter ; le gardien s'arrête alors avec lui.
#![windows_subsystem = "windows"]

use core_portable::{
    restart::RestartPolicy,
    restore::{Outcome, restore},
};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::thread::sleep;
use std::time::{Duration, Instant};
use sys_windows::{process::Watched, taskbar::WindowsDesktop};

const RESTART_DELAY: Duration = Duration::from_secs(15);
const RETRY_DELAY: Duration = Duration::from_secs(2);
const RETRIES: u32 = 30;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let pid = args.next().and_then(|a| a.to_str()?.parse::<u32>().ok());
    let (Some(mut pid), Some(dir)) = (pid, args.next().map(PathBuf::from)) else {
        return ExitCode::from(2);
    };
    let program = args.next();
    let start = Instant::now();
    let mut policy = RestartPolicy::default();
    loop {
        // Si l'ouverture échoue, le programme est déjà terminé : on passe à la restauration.
        if let Ok(app) = Watched::open(pid)
            && !app.wait()
        {
            return ExitCode::FAILURE;
        }
        match restore_with_retries(&dir) {
            None => return ExitCode::FAILURE,
            Some(Outcome::Nothing) => return ExitCode::SUCCESS,
            Some(_) => {}
        }
        let Some(program) = &program else {
            return ExitCode::SUCCESS;
        };
        if !policy.allow(start.elapsed()) {
            return ExitCode::SUCCESS;
        }
        sleep(RESTART_DELAY);
        match Command::new(program).arg("--guarded").spawn() {
            Ok(child) => pid = child.id(),
            Err(_) => return ExitCode::FAILURE,
        }
    }
}

/// L'Explorateur peut être en train de redémarrer : on insiste pendant une minute.
fn restore_with_retries(dir: &std::path::Path) -> Option<Outcome> {
    for attempt in 0..RETRIES {
        if attempt > 0 {
            sleep(RETRY_DELAY);
        }
        if let Ok(outcome) = restore(&WindowsDesktop, dir) {
            return Some(outcome);
        }
    }
    None
}
