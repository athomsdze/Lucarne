//! Fenêtres ouvertes, telles que la barre des tâches les montrerait.

use crate::screen::{Bounds, bounds};
use crate::take_string;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow,
    GetShellWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, PostMessageW,
    SC_CLOSE, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, ShowWindowAsync, WM_SYSCOMMAND,
    WS_CAPTION, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

/// Numéro de fenêtre. Peut désigner une fenêtre déjà fermée : tous les appels le tolèrent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Window(isize);

impl Window {
    pub(crate) fn from_raw(h: HWND) -> Self {
        Self(h.0 as isize)
    }

    pub(crate) fn raw(self) -> HWND {
        HWND(self.0 as *mut _)
    }

    /// Titre, pour l'affichage seulement ; jamais journalisé.
    pub fn title(self) -> String {
        let mut text = [0u16; 128];
        // SAFETY: Windows borne l'écriture à la taille du tampon.
        let n = unsafe { GetWindowTextW(self.raw(), &mut text) };
        String::from_utf16_lossy(&text[..n.max(0) as usize])
    }

    pub fn minimized(self) -> bool {
        // SAFETY: tolère une fenêtre disparue.
        unsafe { IsIconic(self.raw()) }.as_bool()
    }

    /// Agrandie avec sa barre de titre : elle remplit l'écran sans être en plein écran.
    pub fn maximized(self) -> bool {
        // SAFETY: simples lectures, qui tolèrent une fenêtre disparue.
        unsafe {
            IsZoomed(self.raw()).as_bool()
                && GetWindowLongPtrW(self.raw(), GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0
        }
    }

    /// Cadre visible, sans l'ombre.
    pub fn frame(self) -> Option<Bounds> {
        let mut r = RECT::default();
        // SAFETY: l'attribut demandé est un RECT, et la taille annoncée est la sienne.
        unsafe {
            DwmGetWindowAttribute(
                self.raw(),
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut r).cast(),
                size_of::<RECT>() as u32,
            )
        }
        .ok()?;
        Some(bounds(r))
    }

    /// Une application remplit tout l'écran : jeu, vidéo, diaporama.
    /// `spared` : la barre du haut réserve sa place, donc une fenêtre agrandie ne va pas jusque-là.
    pub fn fullscreen(self, full: Bounds, spared: bool) -> bool {
        // Certains jeux coupent la composition : leur cadre n'est alors plus lisible par DWM.
        let frame = self.frame().or_else(|| {
            let mut r = RECT::default();
            // SAFETY: écrit dans une variable locale ; tolère une fenêtre disparue.
            unsafe { GetWindowRect(self.raw(), &mut r) }.ok()?;
            Some(bounds(r))
        });
        let fills = frame.is_some_and(|f| {
            // Certains jeux sans bord laissent un ou deux pixels libres.
            f[0] <= full[0] + 2 && f[1] <= full[1] + 2 && f[2] >= full[2] - 2 && f[3] >= full[3] - 2
        });
        fills
            && !self.minimized()
            && (spared || !self.maximized())
            && self.process() != std::process::id()
            && (self.belongs_in_dock() || !self.of_windows())
    }

    /// Bureau, menu Démarrer, vue des tâches : ils couvrent l'écran sans être une application.
    pub fn of_windows(self) -> bool {
        let exe = process_identity(self.process()).1.to_lowercase();
        // Sans droits pour lire le programme, son nom est vide : c'est sûrement un jeu protégé.
        exe.ends_with(r"\explorer.exe") || exe.contains(r"\windows\systemapps\")
    }

    pub fn activate(self) {
        // SAFETY: tolère une fenêtre disparue. Asynchrone : une application figée ne nous bloque pas.
        unsafe {
            if self.minimized() {
                let _ = ShowWindowAsync(self.raw(), SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.raw());
        }
    }

    pub fn minimize(self) {
        // SAFETY: tolère une fenêtre disparue.
        let _ = unsafe { ShowWindowAsync(self.raw(), SW_MINIMIZE) };
    }

    /// Demande la fermeture, comme la croix : l'application peut proposer d'enregistrer.
    pub fn close(self) {
        // SAFETY: message sans pointeur ; tolère une fenêtre disparue.
        let _ = unsafe {
            PostMessageW(
                Some(self.raw()),
                WM_SYSCOMMAND,
                WPARAM(SC_CLOSE as usize),
                LPARAM(0),
            )
        };
    }

    pub fn process(self) -> u32 {
        let mut pid = 0;
        // SAFETY: écrit dans une variable locale.
        unsafe { GetWindowThreadProcessId(self.raw(), Some(&mut pid)) };
        pid
    }

    /// Identité déclarée (si elle existe) et chemin du programme.
    pub fn owner(self) -> (Option<String>, String) {
        let (packaged, exe) = process_identity(self.process());
        let declared = self.declared_id().or(packaged);
        let explorer = exe.to_lowercase().ends_with(r"\explorer.exe");
        let id = declared.or_else(|| explorer.then(|| "Microsoft.Windows.Explorer".into()));
        (id, exe)
    }

    fn declared_id(self) -> Option<String> {
        // SAFETY: COM est actif sur le fil du dock ; la chaîne rendue nous appartient.
        let id = unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(self.raw()).ok()?;
            let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
            take_string(PropVariantToStringAlloc(&value).ok()?)?
        };
        (!id.is_empty()).then_some(id)
    }

    fn belongs_in_dock(self) -> bool {
        let h = self.raw();
        // SAFETY: simples lectures, qui tolèrent une fenêtre disparue.
        unsafe {
            if !IsWindowVisible(h).as_bool()
                || h == GetShellWindow()
                || GetWindowTextLengthW(h) == 0
            {
                return false;
            }
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if style & WS_EX_APPWINDOW.0 == 0
                && (owned || style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0)
            {
                return false;
            }
            let mut cloaked = 0u32;
            let read = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            read.is_err() || cloaked == 0
        }
    }
}

pub(crate) fn process_identity(pid: u32) -> (Option<String>, String) {
    let (mut path, mut id) = ([0u16; 1024], [0u16; 256]);
    let (mut path_len, mut id_len) = (path.len() as u32, id.len() as u32);
    // SAFETY: tailles annoncées égales à celles des tampons ; la poignée est refermée.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, String::new());
        };
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut path_len,
        );
        let packaged =
            GetApplicationUserModelId(process, &mut id_len, Some(PWSTR(id.as_mut_ptr()))).is_ok();
        let _ = CloseHandle(process);
        let exe = if named.is_ok() {
            &path[..path_len as usize]
        } else {
            &[]
        };
        let id = packaged.then(|| String::from_utf16_lossy(&id[..(id_len.max(1) - 1) as usize]));
        (id, String::from_utf16_lossy(exe))
    }
}

/// Fenêtres d'applications, de la plus proche à la plus lointaine.
pub fn open_windows() -> Vec<Window> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` est le vecteur ci-dessous, vivant et non partagé pendant l'énumération.
        let list = unsafe { &mut *(data.0 as *mut Vec<Window>) };
        let w = Window(h.0 as isize);
        if w.belongs_in_dock() {
            list.push(w);
        }
        BOOL(1)
    }
    let mut list: Vec<Window> = Vec::new();
    // SAFETY: l'énumération est synchrone ; le pointeur ne lui survit pas.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut list as isize)) };
    list
}

pub fn foreground() -> Window {
    // SAFETY: aucun paramètre.
    Window(unsafe { GetForegroundWindow() }.0 as isize)
}

/// Le bureau, quand il est la fenêtre active. Il peut alors être devant toutes les autres.
pub fn active_desktop(front: Window) -> Option<Window> {
    // SAFETY: tampon local dont la taille est transmise ; tolère une fenêtre disparue.
    let class = |h: HWND| unsafe {
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, &mut name).max(0) as usize;
        String::from_utf16_lossy(&name[..n])
    };
    ["Progman", "WorkerW"]
        .contains(&class(front.raw()).as_str())
        .then_some(front)
}
