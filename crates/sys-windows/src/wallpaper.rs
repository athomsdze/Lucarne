//! Morceau du fond d'écran, lu directement à taille réduite.

use crate::apps::Com;
use crate::screen::Bounds;
use core_portable::paint::Image;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Gdi::{COLOR_DESKTOP, GetSysColor};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGR, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{HSTRING, Result};

/// Remplace le fond d'écran de Windows. Seulement sur demande explicite de l'utilisateur.
pub fn set(path: &str) -> bool {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // SAFETY: chaîne terminée par zéro, lue pendant l'appel.
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .is_ok()
}

pub fn path() -> Option<String> {
    let mut buffer = [0u16; 1024];
    // SAFETY: la taille annoncée est celle du tampon local.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buffer.len() as u32,
            Some(buffer.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    let end = buffer.iter().position(|c| *c == 0)?;
    (end > 0).then(|| String::from_utf16_lossy(&buffer[..end]))
}

/// Portion `area` de l'écran, réduite `div` fois. Une couleur unie remplace une image illisible.
/// L'image est supposée remplir l'écran, réglage habituel de Windows.
pub fn piece(_com: &Com, screen: Bounds, area: Bounds, div: i32) -> Image {
    read(screen, area, div)
}

/// Tout le fond d'écran, à la taille de l'écran. Pour un fil qui a démarré COM lui-même.
pub fn whole(screen: Bounds) -> Image {
    read(screen, screen, 1)
}

fn read(screen: Bounds, area: Bounds, div: i32) -> Image {
    let w = ((area[2] - area[0]) / div).max(1);
    let h = ((area[3] - area[1]) / div).max(1);
    let read = path().and_then(|p| decode(&p, screen, area, div, w, h).ok());
    read.unwrap_or_else(|| {
        // SAFETY: simple lecture d'une couleur système.
        let c = unsafe { GetSysColor(COLOR_DESKTOP) };
        let rgb = 0xFF00_0000 | (c & 255) << 16 | c & 0xFF00 | (c >> 16) & 255;
        Image {
            w: w as usize,
            h: h as usize,
            px: vec![rgb; (w * h) as usize],
        }
    })
}

fn decode(path: &str, screen: Bounds, area: Bounds, div: i32, w: i32, h: i32) -> Result<Image> {
    // SAFETY: sans COM actif, la création échoue ; le tampon a exactement la taille du rectangle demandé, lui-même
    // ramené à l'intérieur de l'image réduite.
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = wic.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = file.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let (sw, sh) = (
            (screen[2] - screen[0]) as f64,
            (screen[3] - screen[1]) as f64,
        );
        let k = (sw / f64::from(iw.max(1))).max(sh / f64::from(ih.max(1)));
        let (fw, fh) = (f64::from(iw) * k, f64::from(ih) * k);
        let d = f64::from(div);
        let tw = ((fw / d).round() as i32).max(w);
        let th = ((fh / d).round() as i32).max(h);
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, tw as u32, th as u32, WICBitmapInterpolationModeFant)?;
        let convert = wic.CreateFormatConverter()?;
        convert.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGR,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let x = ((f64::from(area[0] - screen[0]) + (fw - sw) / 2.0) / d) as i32;
        let y = ((f64::from(area[1] - screen[1]) + (fh - sh) / 2.0) / d) as i32;
        let part = WICRect {
            X: x.clamp(0, tw - w),
            Y: y.clamp(0, th - h),
            Width: w,
            Height: h,
        };
        let mut image = Image::new(w as usize, h as usize);
        let bytes =
            std::slice::from_raw_parts_mut(image.px.as_mut_ptr().cast::<u8>(), image.px.len() * 4);
        convert.CopyPixels(&part, w as u32 * 4, bytes)?;
        image.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        Ok(image)
    }
}
