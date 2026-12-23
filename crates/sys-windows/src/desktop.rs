//! Surface du visualiseur : derrière les icônes du bureau, ou en plein écran.
//!
//! La fenêtre vit sur son propre fil : un ralentissement du dessin ne touche pas le dock.

use crate::icons::bitmap_info;
use crate::screen::Bounds;
use core_portable::paint::Image;
use std::cell::Cell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLORONCOLOR, DIB_RGB_COLORS, EndPaint, GetDC, HALFTONE, PAINTSTRUCT, ReleaseDC,
    SRCCOPY, SetStretchBltMode, StretchDIBits,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW,
    HWND_TOPMOST, IsWindow, LWA_ALPHA, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SMTO_NORMAL,
    SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageTimeoutW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, TranslateMessage,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_PAINT, WNDCLASSW, WS_CHILD, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Result, w};

thread_local! {
    static LEFT: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            // L'image suivante recouvrira tout ; rien n'est dessiné ici. `ValidateRect` ne
            // suffit pas sous le bureau : Windows redemanderait le dessin sans fin.
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: notre propre fenêtre ; début et fin vont ensemble.
            unsafe {
                BeginPaint(h, &mut paint);
                let _ = EndPaint(h, &paint);
            }
            LRESULT(0)
        }
        // Échap ou un clic quitte la vue plein écran.
        WM_KEYDOWN if wp.0 == 0x1B => {
            LEFT.set(true);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            LEFT.set(true);
            LRESULT(0)
        }
        // SAFETY: paramètres transmis tels quels à Windows.
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

pub struct Backdrop {
    hwnd: HWND,
    size: (i32, i32),
}

impl Backdrop {
    /// `full` : devant tout, avec le clavier. Sinon sous les icônes du bureau.
    pub fn new(screen: Bounds, full: bool) -> Result<Self> {
        let size = (screen[2] - screen[0], screen[3] - screen[1]);
        // SAFETY: `proc` reste valide ; les fenêtres de l'Explorateur sont seulement cherchées,
        // et la nôtre en devient l'enfant par le moyen prévu, sans rien y injecter.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: w!("LucarneScene"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let (parent, above) = if full { (None, None) } else { host()? };
            let style = if full { WS_POPUP } else { WS_CHILD };
            let extra = if full {
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW
            } else {
                WS_EX_LAYERED
            };
            let hwnd = CreateWindowExW(
                extra,
                class.lpszClassName,
                w!("Lucarne"),
                style,
                screen[0],
                screen[1],
                size.0,
                size.1,
                parent,
                None,
                Some(instance),
                None,
            )?;
            if !full {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            let place = if full { Some(HWND_TOPMOST) } else { above };
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(hwnd, place, 0, 0, 0, 0, flags);
            LEFT.set(false);
            Ok(Self { hwnd, size })
        }
    }

    /// Montre l'image, agrandie à tout l'écran. `top` : première ligne qui a changé.
    pub fn present(&self, image: &Image, top: usize) {
        let same = (image.w as i32, image.h as i32) == self.size;
        // À taille égale, seul le bas modifié est envoyé.
        let top = if same { top } else { 0 };
        if top >= image.h {
            return;
        }
        let px = &image.px[top * image.w..];
        // SAFETY: le tampon contient w * (h - top) pixels comme annoncé ; le contexte est rendu.
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            SetStretchBltMode(dc, if same { COLORONCOLOR } else { HALFTONE });
            StretchDIBits(
                dc,
                0,
                top as i32,
                self.size.0,
                self.size.1 - top as i32,
                0,
                0,
                image.w as i32,
                (image.h - top) as i32,
                Some(px.as_ptr().cast()),
                &bitmap_info(image.w, image.h - top),
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ReleaseDC(Some(self.hwnd), dc);
        }
    }

    pub fn hide(&self) {
        // SAFETY: notre propre fenêtre.
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    pub fn show(&self, full: bool) {
        // SAFETY: notre propre fenêtre.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            if full {
                let _ = SetForegroundWindow(self.hwnd);
            }
        }
    }

    /// Traite les messages en attente. `false` : l'utilisateur quitte, ou le bureau a disparu.
    pub fn pump(&self) -> bool {
        let mut msg = MSG::default();
        // SAFETY: boucle de messages standard du fil qui a créé la fenêtre.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            !LEFT.get() && IsWindow(Some(self.hwnd)).as_bool()
        }
    }
}

impl Drop for Backdrop {
    fn drop(&mut self) {
        // SAFETY: fenêtre créée par `new` ; la détruire deux fois échoue sans danger.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Parent de la surface, et fenêtre des icônes juste devant laquelle elle ne doit pas passer.
///
/// # Safety
/// Aucune condition : simples recherches de fenêtres.
unsafe fn host() -> Result<(Option<HWND>, Option<HWND>)> {
    // SAFETY: recherches et message documentés ; l'attente est limitée à une seconde.
    unsafe {
        let desktop = FindWindowW(w!("Progman"), None)?;
        // Demande à l'Explorateur de séparer le fond d'écran des icônes.
        SendMessageTimeoutW(
            desktop,
            0x052C,
            WPARAM(0xD),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            None,
        );
        // Windows 11 récent : icônes et fond sont tous deux dans `Progman`.
        if let Ok(icons) = FindWindowExW(Some(desktop), None, w!("SHELLDLL_DefView"), None) {
            return Ok((Some(desktop), Some(icons)));
        }
        // Avant : le fond est dans la fenêtre `WorkerW` qui suit celle des icônes.
        let mut worker = None;
        while let Ok(w) = FindWindowExW(None, worker, w!("WorkerW"), None) {
            if FindWindowExW(Some(w), None, w!("SHELLDLL_DefView"), None).is_ok() {
                let back = FindWindowExW(None, Some(w), w!("WorkerW"), None)?;
                return Ok((Some(back), None));
            }
            worker = Some(w);
        }
        Err(windows::core::Error::from_thread())
    }
}
