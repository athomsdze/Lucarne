//! Fenêtre transparente du dock, événements et boucle de messages.
//!
//! La procédure de fenêtre ne fait que noter des événements ; le dock les traite ensuite.
//! Aucun code du dock n'est donc jamais rappelé pendant qu'il travaille déjà.

use crate::apps::Com;
use crate::icons::bitmap_info;
use crate::popup::Input;
use crate::windows_list::Window;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    COLORREF, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, SIZE,
    WPARAM,
};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, ReleaseCapture, SetCapture, TME_LEAVE,
    TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_AppsFolder, FOLDERID_CommonPrograms, FOLDERID_Programs, IShellItem, KF_FLAG_DEFAULT,
    SHCNE_ASSOCCHANGED, SHCNE_CREATE, SHCNE_DELETE, SHCNE_RENAMEITEM, SHCNE_UPDATEDIR,
    SHCNE_UPDATEITEM, SHCNRF_InterruptLevel, SHCNRF_ShellLevel, SHChangeNotifyDeregister,
    SHChangeNotifyEntry, SHChangeNotifyRegister, SHGetIDListFromObject, SHGetKnownFolderItem,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EVENT_OBJECT_CLOAKED,
    EVENT_OBJECT_CREATE, EVENT_OBJECT_FOCUS, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, FindWindowW, GW_HWNDPREV, GWL_EXSTYLE, GetForegroundWindow,
    GetMessageW, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOPMOST, IDC_ARROW,
    IsWindowVisible, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterShellHookWindow, RegisterWindowMessageW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowPos,
    ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Result, w};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APPS: u32 = WM_APP + 1;
const WM_WAKE: u32 = WM_APP + 2;
/// Envoyé avant toute restauration de la barre de Windows, même par un autre programme.
pub(crate) const WM_RELEASE: u32 = WM_APP + 3;
const OBJID_WINDOW: i32 = 0;
const TIMER_WINDOWS: usize = 1;
const TIMER_APPS: usize = 2;
const TIMER_SCREEN: usize = 3;
pub const TIMER_CLOCK: usize = 4;
pub const TIMER_HIDE: usize = 5;
pub const TIMER_PREVIEW: usize = 6;
pub const TIMER_PREVIEW_END: usize = 7;
pub const TIMER_TICK: usize = 8;
pub const TIMER_TOAST: usize = 9;
pub const TIMER_ANIM: usize = 10;
pub const TIMER_SAVE: usize = 11;
pub const TIMER_CITY: usize = 12;
pub const TIMER_PEEK: usize = 13;
pub const TIMER_LATE: usize = 14;
/// Message que Windows envoie aux programmes à l'écoute des fenêtres : une application clignote.
const HSHELL_FLASH: usize = 0x8006;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Positions en pixels à l'écran : la fenêtre du dock change de taille, pas l'écran.
    Move(i32, i32),
    Leave,
    Press(i32, i32),
    Release(i32, i32),
    Middle(i32, i32),
    Menu(i32, i32),
    /// Le glissement a été interrompu par Windows.
    Interrupted,
    /// Des fenêtres ont changé ; signalé une fois par rafale.
    Windows,
    /// Des applications ont été installées, retirées ou renommées.
    Apps,
    /// Écran, thème ou fond d'écran différent.
    Screen,
    Timer(usize),
    /// Action dans une fenêtre passagère, désignée par son numéro.
    Popup(u32, Input),
    /// Un autre fil a du nouveau.
    Wake(Wake),
    Hotkey(Hotkey),
    /// Lettre tapée alors que le bureau est actif.
    Typed(char),
    /// Fenêtre réduite (`true`) ou rétablie, quelle que soit la façon.
    Minimized(Window, bool),
    /// L'Explorateur vient de redémarrer.
    Explorer,
    /// Windows annonce qu'une application passe en plein écran, ou en sort.
    Fullscreen(bool),
    /// Une fenêtre demande l'attention.
    Flash(Window),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Wake {
    Media,
    Volume,
    Device,
    Network,
    Privacy,
    /// Les applications épinglées à la barre de Windows ont changé.
    Pins,
    /// Résultat d'un travail demandé par l'application.
    Job,
    /// La fenêtre Mails ou Drive a changé quelque chose.
    Google,
}

const WAKES: [Wake; 8] = [
    Wake::Media,
    Wake::Volume,
    Wake::Device,
    Wake::Network,
    Wake::Privacy,
    Wake::Pins,
    Wake::Job,
    Wake::Google,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Hotkey {
    Finder = 1,
    /// Arrêt d'urgence : tout est rétabli.
    Panic = 2,
}

/// Fenêtre principale, pour les signaux venus d'autres fils.
static MAIN: AtomicIsize = AtomicIsize::new(0);

/// Réveille le fil principal. Utilisable depuis n'importe quel fil.
pub fn wake(kind: Wake) {
    let h = HWND(MAIN.load(Ordering::Relaxed) as *mut _);
    if !h.is_invalid() {
        // SAFETY: message sans pointeur ; une fenêtre disparue donne une erreur sans danger.
        let _ = unsafe { PostMessageW(Some(h), WM_WAKE, WPARAM(kind as usize), LPARAM(0)) };
    }
}

/// Réveille Lucarne depuis un autre programme de Lucarne.
pub fn tell_main(kind: Wake) {
    // SAFETY: nom constant ; message sans pointeur.
    unsafe {
        if let Ok(h) = FindWindowW(w!("LucarneDock"), None) {
            let _ = PostMessageW(Some(h), WM_WAKE, WPARAM(kind as usize), LPARAM(0));
        }
    }
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static DOCK: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static HOVER: Cell<bool> = const { Cell::new(false) };
    static EXPLORER: Cell<u32> = const { Cell::new(0) };
    /// Première annonce de fenêtre pas encore lue.
    static WAITING: Cell<Option<Instant>> = const { Cell::new(None) };
    static SHELL: Cell<u32> = const { Cell::new(0) };
    static AT_END: Cell<Option<fn()>> = const { Cell::new(None) };
}

/// Fenêtre du dock, qui reçoit les raccourcis. Sur le fil principal seulement.
pub(crate) fn dock() -> HWND {
    DOCK.get()
}

pub(crate) fn push(e: Event) {
    // Seule la dernière position du curseur compte.
    let replaces = |old: &Event| match (old, &e) {
        (Event::Move(..), Event::Move(..)) => true,
        (Event::Popup(a, Input::Move(..)), Event::Popup(b, Input::Move(..))) => a == b,
        (Event::Wake(a), Event::Wake(b)) => a == b,
        _ => false,
    };
    EVENTS.with_borrow_mut(|q| {
        if q.back().is_some_and(replaces) {
            q.pop_back();
        }
        if q.len() < 256 {
            q.push_back(e);
        }
    });
}

/// Regroupe une rafale : l'événement ne part qu'après `ms` sans nouveau signal.
fn later(id: usize, ms: u32) {
    // SAFETY: minuterie de notre propre fenêtre, sans fonction de rappel.
    unsafe { SetTimer(Some(DOCK.get()), id, ms, None) };
}

pub(crate) fn on_screen(h: HWND, lp: LPARAM) -> (i32, i32) {
    let mut p = POINT {
        x: (lp.0 & 0xFFFF) as i16 as i32,
        y: (lp.0 >> 16 & 0xFFFF) as i16 as i32,
    };
    // SAFETY: écrit dans une variable locale.
    let _ = unsafe { ClientToScreen(h, &mut p) };
    (p.x, p.y)
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = on_screen(h, lp);
    match msg {
        WM_MOUSEMOVE => {
            if !HOVER.replace(true) {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                // SAFETY: structure locale complète.
                let _ = unsafe { TrackMouseEvent(&mut t) };
            }
            push(Event::Move(x, y));
        }
        WM_MOUSELEAVE => {
            HOVER.set(false);
            push(Event::Leave);
        }
        WM_LBUTTONDOWN => {
            // SAFETY: capture la souris pour notre propre fenêtre.
            unsafe { SetCapture(h) };
            push(Event::Press(x, y));
        }
        WM_LBUTTONUP => {
            push(Event::Release(x, y));
            // SAFETY: rend la capture prise à l'appui.
            let _ = unsafe { ReleaseCapture() };
        }
        WM_RELEASE => crate::taskbar::release(),
        WM_CAPTURECHANGED => push(Event::Interrupted),
        WM_MBUTTONUP => push(Event::Middle(x, y)),
        WM_RBUTTONUP => push(Event::Menu(x, y)),
        // Cliquer le dock ne doit pas retirer la main à l'application en cours.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_APPS => later(TIMER_APPS, 2000),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => later(TIMER_SCREEN, 300),
        WM_TIMER => {
            // SAFETY: minuterie de notre propre fenêtre ; toutes ne servent qu'une fois.
            let _ = unsafe { KillTimer(Some(h), wp.0) };
            push(match wp.0 {
                TIMER_WINDOWS => {
                    WAITING.set(None);
                    Event::Windows
                }
                TIMER_APPS => Event::Apps,
                TIMER_SCREEN => Event::Screen,
                id => Event::Timer(id),
            });
        }
        WM_WAKE => {
            if let Some(w) = WAKES.get(wp.0) {
                push(Event::Wake(*w));
            }
        }
        WM_HOTKEY if wp.0 == Hotkey::Finder as usize => push(Event::Hotkey(Hotkey::Finder)),
        WM_HOTKEY if wp.0 == Hotkey::Panic as usize => push(Event::Hotkey(Hotkey::Panic)),
        WM_HOTKEY => {
            if let Some(c) = crate::typing::letter(wp.0) {
                push(Event::Typed(c));
            }
        }
        WM_ENDSESSION if wp.0 != 0 => {
            // Windows s'arrête dès le retour : la restauration a lieu ici, tout de suite.
            if let Some(f) = AT_END.get() {
                f();
            }
        }
        m if m != 0 && m == EXPLORER.get() => push(Event::Explorer),
        m if m != 0 && m == SHELL.get() => {
            if wp.0 == HSHELL_FLASH {
                push(Event::Flash(Window::from_raw(HWND(lp.0 as *mut _))));
            }
        }
        WM_CLOSE => {
            // SAFETY: détruit notre propre fenêtre.
            let _ = unsafe { DestroyWindow(h) };
        }
        WM_DESTROY => {
            // SAFETY: termine la boucle de messages de ce fil.
            unsafe { PostQuitMessage(0) };
        }
        // SAFETY: paramètres transmis tels quels à Windows.
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    kind: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if kind == EVENT_SYSTEM_FOREGROUND || kind == EVENT_OBJECT_FOCUS {
        crate::typing::refresh();
        if kind == EVENT_OBJECT_FOCUS {
            return;
        }
    }
    // Seules les fenêtres comptent, pas les boutons, curseurs ou textes.
    if object == OBJID_WINDOW && child == 0 && !h.is_invalid() {
        if kind == EVENT_OBJECT_SHOW {
            crate::taskbar::appeared(h);
        }
        if kind == EVENT_SYSTEM_MINIMIZESTART || kind == EVENT_SYSTEM_MINIMIZEEND {
            push(Event::Minimized(
                Window::from_raw(h),
                kind == EVENT_SYSTEM_MINIMIZESTART,
            ));
        }
        // Regroupe les annonces, sans qu'un programme bavard repousse la lecture sans fin.
        let first = WAITING.get().unwrap_or_else(Instant::now);
        WAITING.set(Some(first));
        if first.elapsed() < Duration::from_millis(250) {
            later(TIMER_WINDOWS, 60);
        }
    }
}

pub struct DockWindow {
    hwnd: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    /// Suivi des déplacements de la seule fenêtre active.
    moves: Option<(u32, HWINEVENTHOOK)>,
    shell: u32,
}

impl DockWindow {
    /// À créer une seule fois. `Com` garantit que COM est actif sur ce fil.
    pub fn new(_com: &Com) -> Result<Self> {
        // SAFETY: classe et fenêtre utilisent `proc`, valide pendant toute la vie du programme.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: w!("LucarneDock"),
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class.lpszClassName,
                w!("Dock"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        DOCK.set(hwnd);
        MAIN.store(hwnd.0 as isize, Ordering::Relaxed);
        // SAFETY: nom constant.
        EXPLORER.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        // SAFETY: nom constant ; notre propre fenêtre reçoit les annonces jusqu'à sa fin.
        unsafe {
            SHELL.set(RegisterWindowMessageW(w!("SHELLHOOK")));
            let _ = RegisterShellHookWindow(hwnd);
        }
        let mut window = Self {
            hwnd,
            hooks: vec![],
            moves: None,
            shell: 0,
        };
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            window.hooks.push(hook(from, to, 0));
        }
        window.shell = watch_apps(hwnd)?;
        Ok(window)
    }

    pub fn show(&self) {
        // SAFETY: notre propre fenêtre.
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        self.raise();
    }

    fn raise(&self) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: notre propre fenêtre.
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
    }

    /// Après un plein écran, Windows laisse parfois la barre derrière les fenêtres ordinaires.
    pub fn keep_above(&self) {
        let mut at = self.hwnd;
        // La limite protège d'un ordre qui changerait pendant le parcours.
        for _ in 0..500 {
            // SAFETY: simples lectures, qui tolèrent une fenêtre disparue.
            let ordinary = unsafe {
                let Ok(above) = GetWindow(at, GW_HWNDPREV) else {
                    return;
                };
                at = above;
                IsWindowVisible(at).as_bool()
                    && GetWindowLongPtrW(at, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0
            };
            if ordinary {
                return self.raise();
            }
        }
    }

    /// Appelée si Windows se ferme sans laisser au programme le temps de finir.
    pub fn at_session_end(&self, f: fn()) {
        AT_END.set(Some(f));
    }

    /// Prend ou rend un raccourci. `false` : il est déjà utilisé par un autre programme.
    pub fn hotkey(&self, key: Hotkey, on: bool) -> bool {
        let (modifiers, code) = match key {
            Hotkey::Finder => (MOD_ALT, VK_SPACE.0),
            Hotkey::Panic => (MOD_CONTROL | MOD_ALT, u16::from(b'Q')),
        };
        // SAFETY: raccourci lié à notre propre fenêtre ; le rendre deux fois échoue sans effet.
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), key as i32);
            !on || RegisterHotKey(
                Some(self.hwnd),
                key as i32,
                modifiers | MOD_NOREPEAT,
                u32::from(code),
            )
            .is_ok()
        }
    }

    pub fn hide(&self) {
        // SAFETY: notre propre fenêtre.
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    pub fn set_timer(&self, id: usize, ms: u32) {
        later(id, ms);
    }

    /// Suit les déplacements de la fenêtre active, sans écouter toutes les autres.
    pub fn follow_foreground(&mut self) {
        // SAFETY: lectures simples ; l'ancien suivi est retiré une seule fois.
        unsafe {
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
            if self.moves.is_some_and(|(t, _)| t == thread) {
                return;
            }
            if let Some((_, old)) = self.moves.take() {
                let _ = UnhookWinEvent(old);
            }
            if thread != 0 {
                let e = EVENT_OBJECT_LOCATIONCHANGE;
                self.moves = Some((thread, hook(e, e, thread)));
            }
        }
    }

    /// Envoie à l'écran la partie `(x, y, w, h)` de la surface, posée en `at`.
    pub fn present(&self, s: &Surface, part: (i32, i32, i32, i32), at: (i32, i32)) {
        present(self.hwnd, s, part, at, 255);
    }
}

pub(crate) fn present(
    hwnd: HWND,
    s: &Surface,
    part: (i32, i32, i32, i32),
    at: (i32, i32),
    alpha: u8,
) {
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: pointeurs vers des valeurs locales ; la surface vit pendant l'appel.
    let _ = unsafe {
        let _ = GdiFlush();
        UpdateLayeredWindow(
            hwnd,
            None,
            Some(&POINT { x: at.0, y: at.1 }),
            Some(&SIZE {
                cx: part.2,
                cy: part.3,
            }),
            Some(s.dc),
            Some(&POINT {
                x: part.0,
                y: part.1,
            }),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    };
}

impl Drop for DockWindow {
    fn drop(&mut self) {
        // SAFETY: chaque suivi est retiré une seule fois ; détruire deux fois la fenêtre échoue
        // sans danger.
        unsafe {
            for h in self.hooks.drain(..).chain(self.moves.take().map(|m| m.1)) {
                let _ = UnhookWinEvent(h);
            }
            let _ = SHChangeNotifyDeregister(self.shell);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub(crate) fn hook(from: u32, to: u32, thread: u32) -> HWINEVENTHOOK {
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    // SAFETY: hors contexte, sans DLL injectée : `on_event` est appelée sur notre propre fil.
    unsafe { SetWinEventHook(from, to, None, Some(on_event), 0, thread, flags) }
}

/// Demande à Windows de signaler les installations et désinstallations.
fn watch_apps(hwnd: HWND) -> Result<u32> {
    let events = SHCNE_CREATE.0
        | SHCNE_DELETE.0
        | SHCNE_RENAMEITEM.0
        | SHCNE_UPDATEDIR.0
        | SHCNE_UPDATEITEM.0
        | SHCNE_ASSOCCHANGED.0;
    // SAFETY: Windows copie les identifiants pendant l'enregistrement ; ils sont ensuite libérés.
    unsafe {
        let mut entries = Vec::new();
        for folder in [
            &FOLDERID_AppsFolder,
            &FOLDERID_Programs,
            &FOLDERID_CommonPrograms,
        ] {
            let item: IShellItem = SHGetKnownFolderItem(folder, KF_FLAG_DEFAULT, None)?;
            entries.push(SHChangeNotifyEntry {
                pidl: SHGetIDListFromObject(&item)?,
                fRecursive: true.into(),
            });
        }
        let id = SHChangeNotifyRegister(
            hwnd,
            SHCNRF_ShellLevel | SHCNRF_InterruptLevel,
            events as i32,
            WM_APPS,
            entries.len() as i32,
            entries.as_ptr(),
        );
        for e in entries {
            windows::Win32::System::Com::CoTaskMemFree(Some(e.pidl as *const _));
        }
        Ok(id)
    }
}

/// Traite les messages en attente puis rend les événements. Avec `wait`, dort jusqu'au prochain.
/// `None` : le programme doit se terminer.
pub fn pump(wait: bool) -> Option<VecDeque<Event>> {
    let mut msg = MSG::default();
    let mut wait = wait && EVENTS.with_borrow(VecDeque::is_empty);
    loop {
        // SAFETY: `msg` est locale ; boucle de messages standard de ce fil.
        unsafe {
            if wait {
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    return None;
                }
                wait = false;
            } else if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            } else if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                return None;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Some(EVENTS.take())
}

/// Attend la prochaine image de l'écran.
pub fn wait_frame() {
    // SAFETY: aucun paramètre. En cas d'échec, une courte pause évite de tourner à vide.
    if unsafe { DwmFlush() }.is_err() {
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

/// Image dessinée par nous et lue par Windows.
pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: usize,
    pub h: usize,
}

impl Surface {
    pub fn new(w: usize, h: usize) -> Result<Self> {
        let mut bits = std::ptr::null_mut();
        // SAFETY: le bitmap reste sélectionné et vivant jusqu'à `Drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            match CreateDIBSection(
                Some(dc),
                &bitmap_info(w, h),
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            ) {
                Ok(bitmap) => {
                    let old = SelectObject(dc, bitmap.into());
                    Ok(Self {
                        dc,
                        bitmap,
                        old,
                        bits: bits.cast(),
                        w,
                        h,
                    })
                }
                Err(e) => {
                    let _ = DeleteDC(dc);
                    Err(e)
                }
            }
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: `bits` pointe w * h pixels tant que le bitmap vit, et `&mut self` est exclusif.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w * self.h) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: objets créés par `new`, libérés une seule fois.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Empêche deux docks à la fois ; garde la place tant que la valeur existe.
pub struct SingleInstance(#[allow(dead_code)] HANDLE);

impl SingleInstance {
    pub fn acquire() -> Option<Self> {
        // SAFETY: nom constant ; la poignée est gardée jusqu'à la fin du programme.
        unsafe {
            let h = CreateMutexW(None, true, w!("Local\\Lucarne")).ok()?;
            (GetLastError() != ERROR_ALREADY_EXISTS).then_some(Self(h))
        }
    }
}
