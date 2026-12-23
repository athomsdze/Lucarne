//! Seul endroit du produit qui appelle Windows et contient du `unsafe`.
#![cfg(windows)]

pub mod appbar;
pub mod apps;
pub mod background;
pub mod capture;
pub mod clean;
pub mod desktop;
pub mod google;
pub mod history;
pub mod icons;
pub mod install;
pub mod launch;
pub mod media;
pub mod memory;
pub mod page;
pub mod personal;
pub mod popup;
pub mod process;
pub mod screen;
pub mod shell;
pub mod sound;
pub mod system;
pub mod taskbar;
pub mod text;
pub mod typing;
pub mod update;
pub mod wallpaper;
pub mod web;
pub mod wic;
pub mod window;
pub mod windows_list;

use std::path::PathBuf;
use windows::core::PWSTR;
pub use windows::core::Result;

/// Dossier de données : `data` à côté du programme (version portable), sinon le profil Windows.
pub fn data_dir() -> Option<PathBuf> {
    let portable = std::env::current_exe().ok()?.with_file_name("data");
    if portable.is_dir() {
        return Some(portable);
    }
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    base.is_absolute()
        .then(|| base.join(core_portable::DATA_DIR))
}

/// Copie une chaîne allouée par COM, puis la libère.
///
/// # Safety
/// `raw` doit venir d'une fonction COM qui en cède la propriété.
unsafe fn take_string(raw: PWSTR) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    // SAFETY: chaîne terminée par zéro selon le contrat ci-dessus, libérée une seule fois.
    unsafe {
        let copy = raw.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as *const _));
        copy
    }
}
