//! Barre des tâches de Windows : état officiel (`SHAppBarMessage`) et visibilité.
//!
//! Le masquage automatique libère la place à l'écran, mais la barre revient sous la souris.
//! Sa fenêtre est donc aussi cachée ; `show_taskbar` la remet, depuis n'importe quel programme.

use crate::window::WM_RELEASE;
use core_portable::restore::Desktop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABM_SETSTATE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetClassNameW, IsWindowVisible, SMTO_ABORTIFHUNG, SW_HIDE,
    SW_SHOWNA, SendMessageTimeoutW, ShowWindowAsync,
};
use windows::core::{PCWSTR, w};

/// Première classe : barre de l'écran principal. Seconde : celles des autres écrans.
const CLASSES: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];
const AUTO_HIDE: u32 = 1;

/// Vrai tant que ce programme garde la barre cachée.
static HIDDEN: AtomicBool = AtomicBool::new(false);

pub struct WindowsDesktop;

fn data() -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    }
}

fn bars() -> Vec<HWND> {
    let mut all = Vec::new();
    for class in CLASSES {
        let mut last = None;
        // SAFETY: simple recherche de fenêtres de premier niveau.
        while let Ok(h) = unsafe { FindWindowExW(None, last, class, None) } {
            all.push(h);
            last = Some(h);
            if all.len() > 16 {
                break;
            }
        }
    }
    all
}

fn show(h: HWND, on: bool) {
    // SAFETY: demande sans attente : un Explorateur figé ne nous bloque pas.
    let _ = unsafe { ShowWindowAsync(h, if on { SW_SHOWNA } else { SW_HIDE }) };
}

fn visible(h: HWND) -> bool {
    // SAFETY: simple lecture ; une fenêtre disparue rend faux.
    unsafe { IsWindowVisible(h) }.as_bool()
}

/// Cache la barre. Le marqueur de restauration doit déjà être écrit.
pub fn hide() {
    HIDDEN.store(true, Ordering::Relaxed);
    WindowsDesktop.set_taskbar_state(WindowsDesktop.taskbar_state() | AUTO_HIDE);
    bars().into_iter().for_each(|h| show(h, false));
}

/// Remet la barre de Windows un moment, avec ses icônes ; `hide` la recache.
pub fn peek() {
    release();
    WindowsDesktop.set_taskbar_state(WindowsDesktop.taskbar_state() & !AUTO_HIDE);
    bars().into_iter().for_each(|h| show(h, true));
}

/// Ne recache plus la barre : une restauration est en cours, ici ou dans un autre programme.
pub(crate) fn release() {
    HIDDEN.store(false, Ordering::Relaxed);
}

/// Une fenêtre vient d'apparaître : si l'Explorateur a remis sa barre, elle repart aussitôt.
pub(crate) fn appeared(h: HWND) {
    if !HIDDEN.load(Ordering::Relaxed) {
        return;
    }
    let mut name = [0u16; 32];
    // SAFETY: tampon local dont la taille est transmise.
    let n = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
    // SAFETY: les deux classes sont des chaînes constantes terminées par zéro.
    if CLASSES.iter().any(|c| unsafe { c.as_wide() } == &name[..n]) {
        show(h, false);
    }
}

impl Desktop for WindowsDesktop {
    fn taskbar_state(&self) -> u32 {
        let mut d = data();
        // SAFETY: `d` est initialisée, porte sa taille et vit pendant tout l'appel.
        unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 }
    }

    fn set_taskbar_state(&self, state: u32) {
        let mut d = data();
        d.lParam = LPARAM(state as isize);
        // SAFETY: `d` est initialisée, porte sa taille et vit pendant tout l'appel.
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
    }

    fn show_taskbar(&self) -> bool {
        release();
        // Le dock d'un autre programme Lucarne la recacherait aussitôt : il est prévenu d'abord.
        // SAFETY: message sans pointeur, avec un délai : un dock figé ne nous bloque pas.
        unsafe {
            if let Ok(h) = FindWindowW(w!("LucarneDock"), None) {
                SendMessageTimeoutW(
                    h,
                    WM_RELEASE,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    500,
                    None,
                );
            }
        }
        let all = bars();
        all.iter().for_each(|h| show(*h, true));
        for _ in 0..50 {
            if !all.is_empty() && all.iter().all(|h| visible(*h)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
}
