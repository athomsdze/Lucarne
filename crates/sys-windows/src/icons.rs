//! Icônes fournies par Windows.

use crate::apps::Com;
use core_portable::paint::{Image, sanitize};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, HBITMAP,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};
use windows::core::{HSTRING, Result};

pub(crate) fn bitmap_info(w: usize, h: usize) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            // Hauteur négative : première ligne en haut.
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Icône carrée de l'élément désigné par `name` (`shell:AppsFolder\…` ou chemin de fichier).
pub fn load(_com: &Com, name: &str, size: usize) -> Result<Image> {
    // SAFETY: COM est actif ; le bitmap reçu nous appartient et est détruit après la copie.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None)?;
        let side = size as i32;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)?;
        let image = pixels(bitmap, size);
        let _ = DeleteObject(bitmap.into());
        image.ok_or_else(windows::core::Error::from_thread)
    }
}

fn pixels(bitmap: HBITMAP, size: usize) -> Option<Image> {
    let mut image = Image::new(size, size);
    let mut info = bitmap_info(size, size);
    // SAFETY: le tampon contient exactement `size` lignes de `size` pixels de 32 bits.
    let lines = unsafe {
        let dc = CreateCompatibleDC(None);
        let n = GetDIBits(
            dc,
            bitmap,
            0,
            size as u32,
            Some(image.px.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        n
    };
    sanitize(&mut image.px);
    (lines > 0).then_some(image)
}
