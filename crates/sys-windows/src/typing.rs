//! Écrire sur le bureau vide pour chercher.
//!
//! Aucune écoute du clavier : les lettres sont des raccourcis pris à Windows seulement pendant que
//! le bureau est la fenêtre active, puis rendus. Ailleurs, rien ne passe par ici.

use crate::window::dock;
use std::cell::Cell;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_FOCUS, GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowThreadProcessId,
};

/// Les numéros plus petits sont ceux des raccourcis fixes.
const FIRST: usize = 0x100;
const WITH_SHIFT: usize = 0x100;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static TAKEN: Cell<bool> = const { Cell::new(false) };
    /// Suivi du clavier dans le bureau : renommer une icône doit rester possible.
    static WATCH: Cell<Option<(u32, HWINEVENTHOOK)>> = const { Cell::new(None) };
}

pub fn enable(on: bool) {
    ENABLED.set(on);
    refresh();
}

/// Lettre d'un raccourci pris par `refresh`.
pub(crate) fn letter(id: usize) -> Option<char> {
    let code = id.checked_sub(FIRST)? % WITH_SHIFT;
    match code as u8 {
        c @ b'A'..=b'Z' => Some(c.to_ascii_lowercase() as char),
        c @ 0x60..=0x69 => Some((b'0' + c - 0x60) as char),
        _ => None,
    }
}

fn class(h: HWND) -> String {
    let mut name = [0u16; 32];
    // SAFETY: tampon local.
    let n = unsafe { GetClassNameW(h, &mut name) };
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}

/// Prend ou rend les lettres selon la fenêtre active. À appeler à chaque changement.
pub(crate) fn refresh() {
    // SAFETY: simples lectures ; structure locale dont la taille est annoncée.
    let (thread, free) = unsafe {
        let front = GetForegroundWindow();
        let desktop = ENABLED.get() && ["Progman", "WorkerW"].contains(&class(front).as_str());
        let thread = GetWindowThreadProcessId(front, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let read = desktop && GetGUIThreadInfo(thread, &mut info).is_ok();
        // Un champ de texte actif : l'utilisateur renomme une icône.
        (
            desktop.then_some(thread),
            read && class(info.hwndFocus) != "Edit",
        )
    };
    if WATCH.get().map(|w| w.0) != thread {
        if let Some((_, old)) = WATCH.take() {
            // SAFETY: suivi créé ici, retiré une seule fois.
            let _ = unsafe { UnhookWinEvent(old) };
        }
        let e = EVENT_OBJECT_FOCUS;
        WATCH.set(thread.map(|t| (t, crate::window::hook(e, e, t))));
    }
    if TAKEN.replace(free) == free {
        return;
    }
    for code in (b'A'..=b'Z').chain(0x60..=0x69) {
        for (shift, more) in [(HOT_KEY_MODIFIERS(0), 0), (MOD_SHIFT, WITH_SHIFT)] {
            let id = (FIRST + more + usize::from(code)) as i32;
            // SAFETY: raccourcis liés à notre propre fenêtre. Un refus laisse la lettre à Windows.
            unsafe {
                if free {
                    let _ = RegisterHotKey(Some(dock()), id, shift, u32::from(code));
                } else {
                    let _ = UnregisterHotKey(Some(dock()), id);
                }
            }
        }
    }
}
