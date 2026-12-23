//! Écran principal, thème et préférences de Windows.

use core_portable::theme::Rgb;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, HSTRING};

/// Rectangle d'écran en pixels réels : gauche, haut, droite, bas.
pub type Bounds = [i32; 4];

pub(crate) fn bounds(r: RECT) -> Bounds {
    [r.left, r.top, r.right, r.bottom]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub full: Bounds,
    /// Partie laissée libre par la barre des tâches.
    pub work: Bounds,
    pub scale: f32,
}

/// À appeler une fois, avant toute fenêtre.
pub fn use_real_pixels() {
    // SAFETY: aucun pointeur. L'échec signifie seulement que le réglage est déjà fait.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn primary() -> Screen {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut x, mut y) = (96, 96);
    // SAFETY: structures locales de la bonne taille ; l'écran principal existe toujours.
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    Screen {
        full: bounds(info.rcMonitor),
        work: bounds(info.rcWork),
        scale: x as f32 / 96.0,
    }
}

fn dword(key: &str, value: &str) -> Option<u32> {
    let (mut data, mut size) = (0u32, 4u32);
    // SAFETY: le tampon fait 4 octets, comme annoncé, et seul un DWORD est accepté.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

pub fn light_theme() -> bool {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    dword(key, "SystemUsesLightTheme") == Some(1)
}

/// Couleur d'accent choisie dans Windows.
pub fn accent() -> Rgb {
    let v = dword(r"Software\Microsoft\Windows\DWM", "AccentColor").unwrap_or(0xFFD4_7800);
    [v as u8, (v >> 8) as u8, (v >> 16) as u8]
}

pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows écrit un BOOL dans une variable locale de ce type.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

/// Place de la souris à l'écran.
pub fn cursor() -> (i32, i32) {
    let mut p = windows::Win32::Foundation::POINT::default();
    // SAFETY: écrit dans une variable locale.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) };
    (p.x, p.y)
}
