//! Temps de la lecture en cours, lu dans la fenêtre de l'application qui joue.
//!
//! Seulement quand cette application le tait. L'image de la fenêtre reste en
//! mémoire le temps de la lecture : elle n'est ni enregistrée ni envoyée.
use crate::windows_list::Window;
use core_portable::footage;
use core_portable::paint::Image;
use std::time::Instant;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result};

/// Inclut le contenu dessiné par la carte graphique (`PW_RENDERFULLCONTENT`).
const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
const BROWSERS: &str = r"Software\Clients\StartMenuInternet";

/// Position et durée écrites dans la fenêtre, et l'instant où elles l'étaient.
/// `sure` : le titre de la fenêtre a déjà confirmé que c'est la bonne vidéo.
/// Lent : à appeler hors du fil principal.
pub fn look(w: Window, title: &str, sure: bool) -> Option<(f64, f64, Instant)> {
    let m = shot(w)?;
    let at = Instant::now();
    study(&m, title, sure).map(|(a, b)| (a, b, at))
}

/// Position et durée écrites dans cette image de la fenêtre.
pub fn study(m: &Image, title: &str, sure: bool) -> Option<(f64, f64)> {
    let lines = read(m).unwrap_or_default();
    let text: Vec<&str> = lines.iter().flatten().map(|w| w.text.as_str()).collect();
    // Sans texte, c'est une vidéo seule dans sa fenêtre ; avec d'autres textes, une autre page.
    if !sure && text.len() >= 6 && !footage::mentions(&text.join(" "), title) {
        return None;
    }
    time(m, &lines).or_else(|| {
        // Texte clair posé sur la vidéo : seul, il redevient lisible.
        let clear = footage::bright(m);
        time(&clear, &read(&clear).ok()?)
    })
}
struct Word {
    text: String,
    /// Gauche, haut, droite, bas.
    area: [f32; 4],
}

/// Texte lisible dans l'image, ligne par ligne. Reconnaissance de Windows, sans réseau.
fn read(m: &Image) -> Result<Vec<Vec<Word>>> {
    let bytes: Vec<u8> = m.px.iter().flat_map(|p| p.to_le_bytes()).collect();
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bytes)?;
    drop(bytes);
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        m.w as i32,
        m.h as i32,
    )?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let mut all = Vec::new();
    for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
        let mut words = Vec::new();
        for w in line.Words()? {
            let r = w.BoundingRect()?;
            words.push(Word {
                text: w.Text()?.to_string_lossy(),
                area: [r.X, r.Y, r.X + r.Width, r.Y + r.Height],
            });
        }
        all.push(words);
    }
    Ok(all)
}

/// Position et durée. Un petit texte est relu agrandi, autour de chaque heure repérée.
fn time(m: &Image, lines: &[Vec<Word>]) -> Option<(f64, f64)> {
    let words = || lines.iter().flatten();
    let clue =
        words().filter(|w| w.text.contains(':') && w.text.contains(|c: char| c.is_ascii_digit()));
    clue.take(24).find_map(|w| {
        let tall = w.area[3] - w.area[1];
        let area = [
            w.area[0] - tall * 9.0,
            w.area[1] - tall * 0.8,
            w.area[2] + tall * 9.0,
            w.area[3] + tall * 0.8,
        ];
        let part = footage::cut(m, area.map(|v| v.max(0.0) as usize));
        let near = read(&footage::grow(&part, 3)).ok()?;
        near.iter().find_map(|line| {
            let text: Vec<&str> = line.iter().map(|w| w.text.as_str()).collect();
            footage::times(&text.join(" "))
        })
    })
}

fn shot(w: Window) -> Option<Image> {
    if w.minimized() {
        return None;
    }
    let f = w.frame()?;
    let (wide, tall) = (f[2] - f[0], f[3] - f[1]);
    if !(64..=8192).contains(&wide) || !(64..=8192).contains(&tall) {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: wide,
            biHeight: -tall,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let h: HWND = w.raw();
    // SAFETY: l'image fait `wide * tall` pixels de quatre octets, lus avant sa destruction ;
    // chaque objet créé ici est rendu une fois.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut out = None;
        if let Ok(bitmap) = bitmap {
            let old = SelectObject(dc, bitmap.into());
            if PrintWindow(h, dc, FULL_CONTENT).as_bool() && !bits.is_null() {
                let _ = GdiFlush();
                let mut m = Image::new(wide as usize, tall as usize);
                let n = m.px.len();
                m.px.copy_from_slice(std::slice::from_raw_parts(bits.cast::<u32>(), n));
                out = Some(m);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(dc);
        out
    }
}

/// Le programme est un navigateur déclaré à Windows : son onglet visible peut ne pas être
/// celui qui joue.
pub fn is_browser(exe: &str) -> bool {
    let name = exe.rsplit('\\').next().unwrap_or(exe).to_lowercase();
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .flat_map(browsers)
        .any(|c| c.contains(&name))
}

fn browsers(root: HKEY) -> Vec<String> {
    let mut all = Vec::new();
    let mut list = HKEY::default();
    // SAFETY: tampons locaux dont la taille est annoncée ; la clé ouverte est refermée.
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(BROWSERS), None, KEY_READ, &mut list) != ERROR_SUCCESS
        {
            return all;
        }
        for i in 0..64 {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            let p = PWSTR(name.as_mut_ptr());
            if RegEnumKeyExW(list, i, Some(p), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let key = String::from_utf16_lossy(&name[..n as usize]);
            let key = HSTRING::from(format!(r"{key}\shell\open\command"));
            let mut text = [0u16; 1024];
            let mut size = size_of_val(&text) as u32;
            let read = RegGetValueW(
                list,
                &key,
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(text.as_mut_ptr().cast()),
                Some(&mut size),
            );
            if read == ERROR_SUCCESS {
                let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
                all.push(String::from_utf16_lossy(&text[..end]).to_lowercase());
            }
        }
        let _ = RegCloseKey(list);
    }
    all
}
