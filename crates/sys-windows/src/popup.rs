//! Fenêtres passagères : menu, grille, aperçus. Détruites dès leur fermeture.

use crate::screen::Bounds;
use crate::window::{Event, Surface, on_screen, present, push};
use crate::windows_list::Window;
use std::cell::Cell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::POINTL;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
    DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{ABN_FULLSCREENAPP, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GWL_EXSTYLE, GWLP_USERDATA,
    GetForegroundWindow, GetWindow, GetWindowLongPtrW, HWND_BOTTOM, HWND_TOP, HWND_TOPMOST,
    IDC_ARROW, LWA_ALPHA, LoadCursorW, LoadIconW, MA_NOACTIVATE, RegisterClassW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE,
    WINDOWPOS, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_WINDOWPOSCHANGING, WNDCLASSW,
    WS_DISABLED, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, Ref, Result, w};
use windows_core::implement;

const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Enter,
    Escape,
    Backspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Positions en pixels à l'écran.
    Move(i32, i32),
    Leave,
    Press(i32, i32),
    Release(i32, i32),
    Menu(i32, i32),
    /// 120 par cran, positif vers le haut.
    Wheel(i32),
    Key(Key),
    Char(char),
    /// Des fichiers passent au-dessus, puis repartent.
    Over(i32, i32),
    Out,
    /// Des fichiers viennent d'être lâchés ici : voir `dropped`.
    Drop(i32, i32),
    /// L'utilisateur est passé à autre chose.
    Blur,
}

thread_local! {
    /// La fenêtre du bureau remonte volontairement.
    static RAISING: Cell<bool> = const { Cell::new(false) };
    static NEXT: Cell<u32> = const { Cell::new(1) };
    static DROPPED: Cell<Vec<PathBuf>> = const { Cell::new(vec![]) };
}

/// Fichiers lâchés, rendus une seule fois.
pub fn dropped() -> Vec<PathBuf> {
    DROPPED.take()
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: lit un entier posé par `Popup::new` sur cette même fenêtre.
    let id = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as u32;
    let (x, y) = on_screen(h, lp);
    let input = match msg {
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            // SAFETY: structure locale complète.
            let _ = unsafe { TrackMouseEvent(&mut t) };
            Input::Move(x, y)
        }
        crate::appbar::NOTICE => {
            if wp.0 as u32 == ABN_FULLSCREENAPP {
                crate::window::push(crate::window::Event::Fullscreen(lp.0 != 0));
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => Input::Leave,
        WM_LBUTTONDOWN => {
            // SAFETY: capture la souris pour notre propre fenêtre, rendue au relâchement.
            unsafe { SetCapture(h) };
            Input::Press(x, y)
        }
        WM_LBUTTONUP => {
            // SAFETY: rend la capture prise à l'appui.
            let _ = unsafe { ReleaseCapture() };
            Input::Release(x, y)
        }
        WM_WINDOWPOSCHANGING => {
            // SAFETY: Windows fournit une structure valide et modifiable pour ce message ;
            // le style est celui de notre propre fenêtre.
            unsafe {
                let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
                if style & WS_EX_TOPMOST.0 == 0 && !RAISING.get() {
                    (*(lp.0 as *mut WINDOWPOS)).hwndInsertAfter = HWND_BOTTOM;
                }
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => Input::Menu(x, y),
        WM_MOUSEWHEEL => Input::Wheel(i32::from((wp.0 >> 16) as i16)),
        WM_KEYDOWN => Input::Key(match wp.0 {
            0x25 => Key::Left,
            0x26 => Key::Up,
            0x27 => Key::Right,
            0x28 => Key::Down,
            0x0D => Key::Enter,
            0x1B => Key::Escape,
            0x08 => Key::Backspace,
            _ => return LRESULT(0),
        }),
        WM_CHAR => match char::from_u32(wp.0 as u32).filter(|c| !c.is_control()) {
            Some(c) => Input::Char(c),
            None => return LRESULT(0),
        },
        WM_ACTIVATE if wp.0 as u32 & 0xFFFF == WA_INACTIVE => Input::Blur,
        WM_ACTIVATE => {
            // Le bureau n'est plus actif : ses lettres sont rendues.
            crate::typing::refresh();
            // SAFETY: paramètres transmis tels quels à Windows.
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        WM_CLOSE => Input::Key(Key::Escape),
        WM_MOUSEACTIVATE => {
            // SAFETY: lecture du style de notre propre fenêtre.
            let style = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
            if style & WS_EX_NOACTIVATE.0 != 0 {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            // SAFETY: paramètres transmis tels quels à Windows.
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        // SAFETY: paramètres transmis tels quels à Windows.
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    };
    push(Event::Popup(id, input));
    LRESULT(0)
}

/// Reçoit les fichiers glissés au-dessus d'une de nos fenêtres.
#[implement(IDropTarget)]
struct Landing {
    id: u32,
    /// Ce qui passe est bien une liste de fichiers.
    files: AtomicBool,
    last: Mutex<(i32, i32)>,
}

/// Liste de fichiers, telle que l'Explorateur la donne.
const FILES: FORMATETC = FORMATETC {
    cfFormat: 15, // CF_HDROP
    ptd: std::ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};

fn files_of(data: &IDataObject) -> Vec<PathBuf> {
    let mut all = vec![];
    // SAFETY: Windows remplit une liste valide, rendue une seule fois ; chaque tampon a la taille
    // annoncée par Windows.
    unsafe {
        let Ok(mut m) = data.GetData(&FILES) else {
            return all;
        };
        let list = HDROP(m.u.hGlobal.0);
        for i in 0..DragQueryFileW(list, u32::MAX, None) {
            let mut room = vec![0u16; DragQueryFileW(list, i, None) as usize + 1];
            let n = DragQueryFileW(list, i, Some(&mut room)) as usize;
            all.push(PathBuf::from(OsString::from_wide(&room[..n])));
        }
        ReleaseStgMedium(&mut m);
    }
    all
}

impl Landing {
    fn answer(&self, effect: *mut DROPEFFECT) {
        let e = if self.files.load(Ordering::Relaxed) {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        };
        // SAFETY: Windows fournit une case valide pour la réponse, pendant cet appel.
        unsafe { *effect = e };
    }

    /// Retient l'endroit ; rend vrai s'il a changé.
    fn moved(&self, p: &POINTL) -> bool {
        let at = (p.x, p.y);
        self.last
            .lock()
            .is_ok_and(|mut l| std::mem::replace(&mut *l, at) != at)
    }

    fn say(&self, i: Input) {
        push(Event::Popup(self.id, i));
    }
}

impl IDropTarget_Impl for Landing_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: objet et description valides pendant l'appel.
        let files = data
            .as_ref()
            .is_some_and(|d| unsafe { d.QueryGetData(&FILES) }.is_ok());
        self.files.store(files, Ordering::Relaxed);
        self.moved(p);
        if files {
            self.say(Input::Over(p.x, p.y));
        }
        self.answer(effect);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // Windows rappelle sans cesse, même souris immobile.
        if self.moved(p) && self.files.load(Ordering::Relaxed) {
            self.say(Input::Over(p.x, p.y));
        }
        self.answer(effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.files.swap(false, Ordering::Relaxed) {
            self.say(Input::Out);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.answer(effect);
        if self.files.swap(false, Ordering::Relaxed) {
            let all = data.as_ref().map(files_of).unwrap_or_default();
            if all.is_empty() {
                self.say(Input::Out);
            } else {
                DROPPED.set(all);
                self.say(Input::Drop(p.x, p.y));
            }
        }
        Ok(())
    }
}

pub struct Popup {
    hwnd: HWND,
    id: u32,
    layer: Layer,
    shown: Cell<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// Devant tout, reçoit le clavier et signale `Blur` quand on clique ailleurs.
    Focus,
    /// Devant tout, sans prendre la main à l'application en cours.
    Top,
    /// Au ras du bureau, derrière toutes les fenêtres.
    Desktop,
    /// Devant tout, invisible pour la souris.
    Effect,
    /// Fenêtre ordinaire, avec sa place dans la barre des tâches et Alt+Tab.
    Window,
}

impl Popup {
    pub fn new(layer: Layer) -> Result<Self> {
        let tool = WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        let style = match layer {
            Layer::Focus => tool | WS_EX_TOPMOST,
            Layer::Top => tool | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            Layer::Desktop => tool | WS_EX_NOACTIVATE,
            Layer::Effect => tool | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            Layer::Window => WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_APPWINDOW,
        };
        let id = NEXT.replace(NEXT.get().wrapping_add(1));
        // SAFETY: classe et fenêtre utilisent `proc`, valide pendant toute la vie du programme.
        // Enregistrer deux fois la classe échoue sans effet.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                // Icône numéro 1 du programme ; sans elle, Windows met la sienne.
                hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))
                    .unwrap_or_default(),
                lpszClassName: w!("LucarnePopup"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let name = class.lpszClassName;
            let app = Some(instance);
            let h = CreateWindowExW(
                style,
                name,
                w!("Lucarne"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                app,
                None,
            )?;
            SetWindowLongPtrW(h, GWLP_USERDATA, id as isize);
            h
        };
        Ok(Self {
            hwnd,
            id,
            layer,
            shown: Cell::new(false),
        })
    }

    /// Des fichiers peuvent être lâchés sur cette fenêtre.
    pub fn accept_files(&self) {
        let landing: IDropTarget = Landing {
            id: self.id,
            files: AtomicBool::new(false),
            last: Mutex::default(),
        }
        .into();
        // SAFETY: notre propre fenêtre, sur le fil qui la fait vivre. Un refus laisse seulement
        // la fenêtre sans dépôt ; elle rend `landing` à sa fermeture.
        unsafe {
            let _ = OleInitialize(None);
            let _ = RegisterDragDrop(self.hwnd, &landing);
        }
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    /// Envoie toute la surface à l'écran ; la fenêtre apparaît au premier envoi.
    pub fn present(&self, s: &Surface, at: (i32, i32), alpha: f32) {
        let all = (0, 0, s.w as i32, s.h as i32);
        present(self.hwnd, s, all, at, (alpha.clamp(0.0, 1.0) * 255.0) as u8);
        if !self.shown.replace(true) {
            // SAFETY: notre propre fenêtre.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let place = if self.layer == Layer::Desktop {
                    HWND_BOTTOM
                } else {
                    HWND_TOPMOST
                };
                let _ = SetWindowPos(self.hwnd, Some(place), 0, 0, 0, 0, flags);
            }
            if matches!(self.layer, Layer::Focus | Layer::Window) {
                self.focus();
            }
        }
    }

    pub fn hide(&self) {
        if self.shown.replace(false) {
            // SAFETY: notre propre fenêtre.
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    pub(crate) fn raw(&self) -> HWND {
        self.hwnd
    }

    pub fn shown(&self) -> bool {
        self.shown.get()
    }

    /// « Afficher le bureau » place celui-ci devant tout : la fenêtre se remet juste au-dessus.
    /// Sinon elle retourne derrière les applications.
    pub fn over_desktop(&self, desktop: Option<Window>) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: déplace seulement notre fenêtre dans l'ordre d'affichage.
        unsafe {
            let place = match desktop {
                Some(d) => GetWindow(d.raw(), GW_HWNDPREV).unwrap_or(HWND_TOP),
                None => HWND_BOTTOM,
            };
            RAISING.set(desktop.is_some());
            let _ = SetWindowPos(self.hwnd, Some(place), 0, 0, 0, 0, flags);
            RAISING.set(false);
        }
    }

    pub fn focus(&self) {
        // SAFETY: notre propre fenêtre ; un refus de Windows est sans danger.
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
        crate::typing::refresh();
    }

    pub fn has_focus(&self) -> bool {
        // SAFETY: aucun paramètre.
        unsafe { GetForegroundWindow() == self.hwnd }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: fenêtre créée par `new`, détruite une seule fois. Sans dépôt accepté, le
        // premier appel échoue sans effet.
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Image vivante d'une autre fenêtre, dessinée par Windows sans aucune copie chez nous.
pub struct Thumbnail(isize);

/// Toute la surface d'un écran, sans image à nous : seules les miniatures s'y voient.
pub struct Stage(HWND);

impl Thumbnail {
    /// `area` : position dans la bulle.
    pub fn new(popup: &Popup, source: Window, area: Bounds) -> Option<Self> {
        // SAFETY: deux fenêtres de premier niveau ; une source disparue donne une erreur.
        let thumb = Self(unsafe { DwmRegisterThumbnail(popup.hwnd, source.raw()) }.ok()?);
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: RECT {
                left: area[0],
                top: area[1],
                right: area[2],
                bottom: area[3],
            },
            opacity: 255,
            fVisible: true.into(),
            ..Default::default()
        };
        // SAFETY: structure locale, copiée pendant l'appel.
        unsafe { DwmUpdateThumbnailProperties(thumb.0, &properties) }.ok()?;
        Some(thumb)
    }
}

impl Stage {
    pub fn new(area: Bounds) -> Result<Self> {
        let style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_NOACTIVATE
            | WS_EX_TRANSPARENT
            | WS_EX_LAYERED;
        // SAFETY: classe système, aucune donnée transmise ; fenêtre détruite par `Drop`.
        unsafe {
            let h = CreateWindowExW(
                style,
                w!("Static"),
                w!("Lucarne"),
                WS_POPUP | WS_DISABLED,
                area[0],
                area[1],
                area[2] - area[0],
                area[3] - area[1],
                None,
                None,
                None,
                None,
            )?;
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            Ok(Self(h))
        }
    }

    /// Bande horizontale d'une fenêtre, à placer ensuite.
    pub fn strip(&self, source: Window) -> Option<Thumbnail> {
        // SAFETY: deux fenêtres de premier niveau ; une source disparue donne une erreur.
        unsafe { DwmRegisterThumbnail(self.0, source.raw()) }
            .ok()
            .map(Thumbnail)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // SAFETY: fenêtre créée par `new`, détruite une seule fois.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl Thumbnail {
    /// Largeur et hauteur de la fenêtre source, en pixels.
    pub fn source_size(&self) -> Option<(i32, i32)> {
        // SAFETY: miniature valide tant que `self` existe.
        let s = unsafe { DwmQueryThumbnailSourceSize(self.0) }.ok()?;
        (s.cx > 0 && s.cy > 0).then_some((s.cx, s.cy))
    }

    pub fn place(&self, from: Bounds, to: Bounds, alpha: f32) {
        let r = |b: Bounds| RECT {
            left: b[0],
            top: b[1],
            right: b[2],
            bottom: b[3],
        };
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_RECTSOURCE
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY,
            rcDestination: r(to),
            rcSource: r(from),
            opacity: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            fVisible: (to[3] > to[1] && to[2] > to[0]).into(),
            ..Default::default()
        };
        // SAFETY: structure locale, copiée pendant l'appel.
        let _ = unsafe { DwmUpdateThumbnailProperties(self.0, &p) };
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: identifiant reçu de `DwmRegisterThumbnail`, rendu une seule fois.
        let _ = unsafe { DwmUnregisterThumbnail(self.0) };
    }
}
