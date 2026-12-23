//! Bande réservée en haut de l'écran par le moyen officiel (`SHAppBarMessage`).

use crate::popup::Popup;
use crate::screen::{Bounds, bounds};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

/// Annonces de Windows aux barres, dont le plein écran.
pub(crate) const NOTICE: u32 = WM_APP + 9;

/// Réservation rendue à Windows dès que cette valeur disparaît.
pub struct Strip(APPBARDATA);

impl Strip {
    pub fn new(popup: &Popup) -> Self {
        let mut d = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: popup.raw(),
            uCallbackMessage: NOTICE,
            uEdge: ABE_TOP,
            ..Default::default()
        };
        // SAFETY: structure complète, vivante pendant l'appel.
        unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
        Self(d)
    }

    /// Réserve `height` pixels et rend la place accordée par Windows.
    pub fn reserve(&mut self, screen: Bounds, height: i32) -> Bounds {
        self.0.rc = RECT {
            left: screen[0],
            top: screen[1],
            right: screen[2],
            bottom: screen[1] + height,
        };
        // SAFETY: structure complète, vivante pendant les appels.
        unsafe {
            SHAppBarMessage(ABM_QUERYPOS, &mut self.0);
            self.0.rc.bottom = self.0.rc.top + height;
            SHAppBarMessage(ABM_SETPOS, &mut self.0);
        }
        bounds(self.0.rc)
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        // SAFETY: réservation prise par `new`, rendue une seule fois.
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut self.0) };
    }
}
