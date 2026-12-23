//! Texte dessiné par Windows avec ses propres polices, rendu en transparence.

use crate::icons::bitmap_info;
use core_portable::paint::Mask;
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Globalization::{
    ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS,
};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_NOCLIP, DT_NOPREFIX, DT_SINGLELINE, DeleteDC, DeleteObject,
    DrawTextW, GdiFlush, GetTextExtentPoint32W, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::core::{PCWSTR, w};

const MAX_CHARS: usize = 80;
/// Le texte est écrit quatre fois plus grand puis réduit : les courbes et les espaces restent
/// justes, là où Windows cale les petites lettres sur la grille des pixels.
const FINE: usize = 4;

/// Dessin de la police prévu pour chaque taille ; le gras a sa propre famille.
fn family(height: i32, bold: bool) -> PCWSTR {
    match (height, bold) {
        (..=11, false) => w!("Segoe UI Variable Small"),
        (..=11, true) => w!("Segoe UI Variable Small Semibol"),
        (12..=22, false) => w!("Segoe UI Variable Text"),
        (12..=22, true) => w!("Segoe UI Variable Text Semibold"),
        (23..=27, false) => w!("Segoe UI Variable Display"),
        // Grands chiffres : un trait fin suffit à cette taille.
        (_, false) => w!("Segoe UI Variable Display Semil"),
        (_, true) => w!("Segoe UI Variable Display Semib"),
    }
}

/// Moyenne de chaque carré de `FINE` pixels, un peu renforcée : les traits fins restent lisibles.
fn reduce(px: &[u32], w: usize, h: usize) -> Mask {
    let (small_w, small_h) = (w / FINE, h / FINE);
    let mut a = Vec::with_capacity(small_w * small_h);
    for y in 0..small_h {
        for x in 0..small_w {
            let sum: u32 = (0..FINE)
                .flat_map(|j| &px[(y * FINE + j) * w + x * FINE..][..FINE])
                .map(|p| p >> 8 & 255)
                .sum();
            let v = sum as f32 / (FINE * FINE * 255) as f32;
            a.push((v.powf(0.82) * 255.0 + 0.5) as u8);
        }
    }
    Mask {
        w: small_w,
        h: small_h,
        a,
    }
}

/// `height` est la taille de police en pixels.
pub fn mask(text: &str, height: i32, bold: bool) -> Mask {
    let mut wide: Vec<u16> = text.encode_utf16().take(MAX_CHARS).collect();
    if wide.is_empty() || height <= 0 {
        return Mask::default();
    }
    // SAFETY: chaque objet GDI est créé, désélectionné et détruit ici. Le tampon de pixels
    // appartient au bitmap et n'est lu qu'avant sa destruction, sur w * h pixels.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -height * FINE as i32,
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            family(height, bold),
        );
        let old_font = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        let even = |v: i32| (v.max(1) as usize).next_multiple_of(FINE);
        let (w, h) = (even(size.cx), even(size.cy));
        let mut bits = std::ptr::null_mut();
        let mut out = Mask::default();
        if let Ok(bitmap) = CreateDIBSection(
            Some(dc),
            &bitmap_info(w, h),
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        ) {
            let old = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let mut area = RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            };
            DrawTextW(
                dc,
                &mut wide,
                &mut area,
                DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP,
            );
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(bits.cast::<u32>(), w * h);
            out = reduce(px, w, h);
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
        }
        SelectObject(dc, old_font);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        out
    }
}

/// Comme `mask`, mais coupe le texte par « … » au-delà de `max` pixels de large.
pub fn mask_within(text: &str, height: i32, bold: bool, max: usize) -> Mask {
    let full = mask(text, height, bold);
    if full.w <= max {
        return full;
    }
    let mut keep = text.chars().count().min(MAX_CHARS) * max / full.w;
    while keep > 0 {
        let short: String = text.chars().take(keep).collect();
        let m = mask(&format!("{}…", short.trim_end()), height, bold);
        if m.w <= max {
            return m;
        }
        keep -= 1;
    }
    Mask::default()
}

/// Heure et date courtes, selon les formats régionaux de Windows.
pub fn clock() -> (String, String) {
    let (mut time, mut date) = ([0u16; 32], [0u16; 64]);
    // SAFETY: tampons locaux ; Windows rend le nombre de caractères écrits, zéro final compris.
    let (t, d) = unsafe {
        (
            GetTimeFormatEx(
                PCWSTR::null(),
                TIME_NOSECONDS,
                None,
                PCWSTR::null(),
                Some(&mut time),
            ),
            GetDateFormatEx(
                PCWSTR::null(),
                ENUM_DATE_FORMATS_FLAGS(0),
                None,
                w!("ddd d MMM"),
                Some(&mut date),
                PCWSTR::null(),
            ),
        )
    };
    let read = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    (read(&time, t), read(&date, d))
}
