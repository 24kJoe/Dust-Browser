//! Images, read and written by the Windows Imaging Component.

use std::rc::Rc;

use dust_svg::Scene;
use windows::Win32::Foundation::{GENERIC_WRITE, HGLOBAL};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2};
use windows::Win32::System::Com::{STREAM_SEEK_END, STREAM_SEEK_SET, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Error, HSTRING, PWSTR, Result};

/// Pixels: blue, green, red, alpha, with the alpha already multiplied in.
#[derive(Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Something that can be shown where an image is asked for.
#[derive(Clone)]
pub enum Graphic {
    Pixels(Rc<Image>),
    /// Drawn anew for every size, so that it is always sharp.
    Vector(Rc<Scene>),
}

/// Larger pictures than this are not decoded: a small file can claim to be gigantic.
const MAX_PIXELS: u64 = 100_000_000;
/// The longest side Direct2D takes everywhere.
const MAX_SIDE: u32 = 16_384;

pub(crate) fn factory() -> Result<IWICImagingFactory> {
    unsafe {
        // Does nothing if this thread has COM already, in whichever way.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

/// Reads PNG, JPEG, GIF (its first picture), BMP, ICO, TIFF, and WebP where Windows can.
/// Works on any thread.
pub fn decode_image(bytes: &[u8]) -> Result<Image> {
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE || width as u64 * height as u64 > MAX_PIXELS {
            return Err(Error::from(windows::Win32::Foundation::E_INVALIDARG));
        }
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(Image { width, height, pixels })
    }
}

/// The bytes of a PNG file, or of a JPEG file as good as `quality` says, from 0 to 1.
pub fn encode_image(image: &Image, quality: Option<f32>) -> Result<Vec<u8>> {
    unsafe {
        let factory = factory()?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = factory.CreateEncoder(if quality.is_some() { &GUID_ContainerFormatJpeg } else { &GUID_ContainerFormatPng }, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(Error::empty)?;
        if let Some((quality, options)) = quality.zip(options.as_ref()) {
            let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let what = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            options.Write(1, &what, &VARIANT::from(quality.clamp(0.0, 1.0)))?;
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(image.width, image.height)?;
        // JPEG knows nothing of transparency; what is behind is black.
        let (mut format, wide) = if quality.is_some() { (GUID_WICPixelFormat24bppBGR, 3) } else { (GUID_WICPixelFormat32bppBGRA, 4) };
        frame.SetPixelFormat(&mut format)?;
        let plain = |v: u8, a: u8| if a == 0 || wide == 3 { v } else { ((v as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
        let mut rows = Vec::with_capacity(image.pixels.len());
        for p in image.pixels.chunks_exact(4) {
            rows.extend(&[plain(p[0], p[3]), plain(p[1], p[3]), plain(p[2], p[3]), p[3]][..wide]);
        }
        frame.WritePixels(image.height, image.width * wide as u32, &rows)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut length = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut length))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; length as usize];
        stream.Read(out.as_mut_ptr().cast(), out.len() as u32, None).ok()?;
        Ok(out)
    }
}

pub fn save_png(image: &Image, path: &std::path::Path) -> Result<()> {
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(Error::empty)?;
        frame.Initialize(options.as_ref())?;
        frame.SetSize(image.width, image.height)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(image.height, image.width * 4, &image.pixels)?;
        frame.Commit()?;
        encoder.Commit()
    }
}
