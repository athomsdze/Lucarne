//! Lecture et écriture d'images par Windows, directement à la taille voulue.

use core_portable::paint::Image;
use std::path::Path;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGR,
    GUID_WICPixelFormat32bppPBGRA, IWICBitmapDecoder, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Result};

fn factory() -> Result<IWICImagingFactory> {
    // SAFETY: COM est actif sur le fil appelant ; sinon Windows rend une erreur.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

pub fn from_file(path: &Path, w: usize, h: usize) -> Result<Image> {
    let wic = factory()?;
    // SAFETY: chaîne vivante pendant l'appel.
    let file = unsafe {
        wic.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?
    };
    cover(&wic, &file, w, h)
}

/// Image reçue en mémoire, dans un format reconnu par Windows.
pub fn from_bytes(bytes: &[u8], w: usize, h: usize) -> Result<Image> {
    // SAFETY: Windows copie les octets avant de rendre la main.
    let stream = unsafe { SHCreateMemStream(Some(bytes)) };
    from_stream(&stream.ok_or_else(windows::core::Error::from_thread)?, w, h)
}

pub fn from_stream(stream: &IStream, w: usize, h: usize) -> Result<Image> {
    let wic = factory()?;
    // SAFETY: le flux vit pendant l'appel ; aucun fournisseur n'est imposé.
    let file = unsafe {
        wic.CreateDecoderFromStream(stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
    };
    cover(&wic, &file, w, h)
}

/// Remplit `w` sur `h` sans déformer : le surplus est coupé de façon égale des deux côtés.
fn cover(wic: &IWICImagingFactory, file: &IWICBitmapDecoder, w: usize, h: usize) -> Result<Image> {
    // SAFETY: le tampon a exactement la taille du rectangle demandé, contenu dans l'image réduite.
    unsafe {
        let frame = file.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let k = (w as f64 / f64::from(iw.max(1))).max(h as f64 / f64::from(ih.max(1)));
        let size = |v: u32, min: usize| ((f64::from(v) * k).round() as u32).max(min as u32);
        let (tw, th) = (size(iw, w), size(ih, h));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?;
        let convert = wic.CreateFormatConverter()?;
        convert.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGR,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let part = WICRect {
            X: ((tw - w as u32) / 2) as i32,
            Y: ((th - h as u32) / 2) as i32,
            Width: w as i32,
            Height: h as i32,
        };
        let mut image = Image::new(w, h);
        let bytes = std::slice::from_raw_parts_mut(image.px.as_mut_ptr().cast::<u8>(), w * h * 4);
        convert.CopyPixels(&part, w as u32 * 4, bytes)?;
        image.px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        Ok(image)
    }
}

pub fn save_png(path: &Path, image: &Image) -> Result<()> {
    let wic = factory()?;
    // SAFETY: le tampon lu contient `h` lignes de `w` pixels de 4 octets.
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(None)?;
        frame.SetSize(image.w as u32, image.h as u32)?;
        let bytes = std::slice::from_raw_parts(image.px.as_ptr().cast::<u8>(), image.px.len() * 4);
        let source = wic.CreateBitmapFromMemory(
            image.w as u32,
            image.h as u32,
            &GUID_WICPixelFormat32bppPBGRA,
            image.w as u32 * 4,
            bytes,
        )?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}
