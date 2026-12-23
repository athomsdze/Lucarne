//! Ouverture d'applications et de dossiers.
//!
//! Tout passe par l'Explorateur : l'application ouverte dépend alors de lui et non du dock,
//! et n'hérite d'aucun réglage particulier du dock.

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

fn explorer(arguments: &str) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let program = HSTRING::from(format!(r"{root}\explorer.exe"));
    // SAFETY: chaînes terminées par zéro, vivantes pendant l'appel.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &program,
            &HSTRING::from(arguments),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
}

/// `name` : `shell:…` ou chemin complet. Un guillemet n'est jamais valide dans ces noms.
pub fn open(name: &str) {
    if !name.contains('"') {
        explorer(&format!("\"{name}\""));
    }
}

/// Page web, dans le navigateur choisi dans Windows.
pub fn browse(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    // SAFETY: chaînes terminées par zéro, vivantes pendant l'appel.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
}

pub fn reveal(path: &str) {
    if !path.contains('"') {
        explorer(&format!("/select,\"{path}\""));
    }
}
