//! Pictures and sound out of compressed data, by the decoders of Windows.

use std::mem::ManuallyDrop;

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{GUID, Result};

use crate::mp4::{Codec, Format};

/// A picture as decoders give it: brightness first, then color for every four pixels.
pub struct Frame {
    pub show: i64,
    pub length: i64,
    pub layout: Layout,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    /// How many bytes a row has, and how many rows come before the colors.
    pub stride: u32,
    pub rows: u32,
    /// Where what is to be seen begins.
    pub left: u32,
    pub top: u32,
}

/// Sound, with the samples for all channels next to each other.
pub struct Sound {
    pub show: i64,
    pub rate: u32,
    pub channels: u32,
    pub data: Vec<f32>,
}

impl Sound {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels.max(1) as usize
    }
}

pub enum Decoded {
    Frame(Frame),
    Sound(Sound),
}

pub fn start() -> Result<()> {
    static ONCE: std::sync::OnceLock<Result<()>> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }).clone()
}

pub struct Decoder {
    transform: IMFTransform,
    format: Format,
    layout: Layout,
    sound: (u32, u32, bool),
}

pub fn set_type(kind: GUID, format: GUID) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &kind)?;
        t.SetGUID(&MF_MT_SUBTYPE, &format)?;
        Ok(t)
    }
}

fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

/// How the pictures of a type lie in memory.
pub fn layout_of(t: &IMFMediaType) -> Result<Layout> {
    unsafe {
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, rows) = ((size >> 32) as u32, size as u32);
        let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok().filter(|s| (*s as i32) > 0).unwrap_or(width);
        let mut layout = Layout { width, height: rows, stride, rows, left: 0, top: 0 };
        // Decoders round sizes up; this says what counts.
        let mut area = [0u8; 16];
        if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None).is_ok() {
            let short = |i: usize| i16::from_le_bytes([area[i], area[i + 1]]).max(0) as u32;
            let long = |i: usize| i32::from_le_bytes([area[i], area[i + 1], area[i + 2], area[i + 3]]).max(0) as u32;
            let (left, top, w, h) = (short(2), short(6), long(8), long(12));
            if w > 0 && h > 0 && left + w <= width && top + h <= rows {
                (layout.left, layout.top, layout.width, layout.height) = (left, top, w, h);
            }
        }
        Ok(layout)
    }
}

/// How fast, how many channels, and whether the samples are fractions.
pub fn sound_of(t: &IMFMediaType) -> Result<(u32, u32, bool)> {
    unsafe { Ok((t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?, t.GetGUID(&MF_MT_SUBTYPE)? == MFAudioFormat_Float)) }
}

pub fn bytes_of(sample: &IMFSample) -> Result<Vec<u8>> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut start, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut start, None, Some(&mut length))?;
        // SAFETY: Windows says that so many bytes are there while it is locked.
        let bytes = if start.is_null() { Vec::new() } else { std::slice::from_raw_parts(start, length as usize).to_vec() };
        buffer.Unlock()?;
        Ok(bytes)
    }
}

/// The samples as fractions, and in two channels if there are more.
pub fn sound_from(bytes: &[u8], show: i64, (rate, channels, fractions): (u32, u32, bool)) -> Sound {
    let all: Vec<f32> = if fractions {
        bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    } else {
        bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
    };
    if channels <= 2 {
        return Sound { show, rate, channels: channels.max(1), data: all };
    }
    // Left, right, center, low, and those behind.
    let mut data = Vec::with_capacity(all.len() / channels as usize * 2);
    for f in all.chunks_exact(channels as usize) {
        let center = f[2] * 0.707;
        let behind = |i: usize| f.get(i).copied().unwrap_or(0.0) * 0.707;
        data.extend([(f[0] + center + behind(4)) * 0.6, (f[1] + center + behind(5)) * 0.6]);
    }
    Sound { show, rate, channels: 2, data }
}

impl Decoder {
    pub fn new(format: &Format) -> Result<Self> {
        start()?;
        let class = match format.codec {
            Codec::H264 => &CMSH264DecoderMFT,
            Codec::Aac => &CMSAACDecMFT,
        };
        unsafe {
            let transform: IMFTransform = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER)?;
            let input = match format.codec {
                Codec::H264 => {
                    // Without waiting for more pictures than are needed to put them in order.
                    if let Ok(more) = transform.GetAttributes() {
                        let _ = more.SetUINT32(&CODECAPI_AVDecNumWorkerThreads, 0);
                    }
                    let t = set_type(MFMediaType_Video, MFVideoFormat_H264)?;
                    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(format.width, format.height))?;
                    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_MixedInterlaceOrProgressive.0 as u32)?;
                    t
                }
                Codec::Aac => {
                    let t = set_type(MFMediaType_Audio, MFAudioFormat_AAC)?;
                    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, format.rate)?;
                    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, format.channels)?;
                    t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
                    // The end of a structure for AAC, and then its own description.
                    let mut about = vec![0, 0, 0xfe, 0, 0, 0, 0, 0, 0, 0, 0, 0];
                    about.extend(&format.setup);
                    t.SetBlob(&MF_MT_USER_DATA, &about)?;
                    t
                }
            };
            transform.SetInputType(0, &input, 0)?;
            let mut decoder = Self { transform, format: format.clone(), layout: Layout::default(), sound: (0, 0, false) };
            decoder.choose()?;
            decoder.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            Ok(decoder)
        }
    }

    /// Takes the kind of output that is understood here.
    fn choose(&mut self) -> Result<()> {
        let mut last = Err(MF_E_INVALIDMEDIATYPE.into());
        for i in 0..64 {
            unsafe {
                let Ok(t) = self.transform.GetOutputAvailableType(0, i) else { break };
                let kind = t.GetGUID(&MF_MT_SUBTYPE)?;
                if kind != MFVideoFormat_NV12 && kind != MFAudioFormat_Float && kind != MFAudioFormat_PCM {
                    continue;
                }
                if kind == MFAudioFormat_PCM && t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE) != Ok(16) {
                    continue;
                }
                last = self.transform.SetOutputType(0, &t, 0);
                if last.is_ok() {
                    if self.format.codec == Codec::H264 {
                        self.layout = layout_of(&t)?;
                    } else {
                        self.sound = sound_of(&t)?;
                    }
                    break;
                }
            }
        }
        last
    }

    /// Begins anew, for what is somewhere else.
    pub fn flush(&mut self) {
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
        }
    }

    /// Nothing comes after this for now, so that everything that is still inside comes out.
    pub fn drain(&mut self, out: &mut Vec<Decoded>) {
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
        }
        let _ = self.collect(out);
        self.flush();
    }

    pub fn decode(&mut self, data: &[u8], show: i64, length: i64, key: bool, out: &mut Vec<Decoded>) -> Result<()> {
        let bytes = match self.format.codec {
            Codec::Aac => data.to_vec(),
            Codec::H264 => with_start_codes(data, self.format.prefix, if key { &self.format.setup } else { &[] }),
        };
        if bytes.is_empty() {
            return Ok(());
        }
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut start = std::ptr::null_mut();
            buffer.Lock(&mut start, None, None)?;
            // SAFETY: it was made as large as that.
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(show)?;
            sample.SetSampleDuration(length)?;
            for _ in 0..4 {
                match self.transform.ProcessInput(0, &sample, 0) {
                    Err(e) if e.code() == MF_E_NOTACCEPTING => self.collect(out)?,
                    other => {
                        other?;
                        break;
                    }
                }
            }
        }
        self.collect(out)
    }

    fn collect(&mut self, out: &mut Vec<Decoded>) -> Result<()> {
        loop {
            unsafe {
                let info = self.transform.GetOutputStreamInfo(0)?;
                let own = info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32 != 0;
                let sample = if own {
                    None
                } else {
                    let sample = MFCreateSample()?;
                    sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(4096))?)?;
                    Some(sample)
                };
                let mut output = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(sample), ..Default::default() }];
                let mut status = 0;
                let result = self.transform.ProcessOutput(0, &mut output, &mut status);
                let sample = ManuallyDrop::take(&mut output[0].pSample);
                drop(ManuallyDrop::take(&mut output[0].pEvents));
                match result {
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        self.choose()?;
                        continue;
                    }
                    other => other?,
                }
                let Some(sample) = sample else { continue };
                let show = sample.GetSampleTime().unwrap_or(0);
                let bytes = bytes_of(&sample)?;
                out.push(match self.format.codec {
                    Codec::H264 => Decoded::Frame(Frame { show, length: sample.GetSampleDuration().unwrap_or(0), layout: self.layout, data: bytes }),
                    Codec::Aac => Decoded::Sound(sound_from(&bytes, show, self.sound)),
                });
            }
        }
    }
}

/// In files, every part of a picture has its length in front; decoders want to see a mark.
fn with_start_codes(data: &[u8], prefix: usize, setup: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + setup.len() + 16);
    out.extend(setup);
    let mut at = 0;
    while let Some(length) = data.get(at..at + prefix) {
        let length = length.iter().fold(0usize, |all, &b| all << 8 | b as usize);
        at += prefix;
        let Some(part) = at.checked_add(length).and_then(|end| data.get(at..end)) else { break };
        out.extend([0, 0, 0, 1]);
        out.extend(part);
        at += length;
    }
    out
}

impl Frame {
    /// As pixels: blue, green, red and opacity.
    pub fn pixels(&self) -> Vec<u8> {
        let l = &self.layout;
        let (width, height, stride) = (l.width as usize, l.height as usize, l.stride as usize);
        let mut out = vec![255u8; width * height * 4];
        // Large pictures have their colors by another rule than those of old television.
        let (rv, gu, gv, bu) = if height >= 720 || width >= 1280 { (459, 55, 136, 541) } else { (409, 100, 208, 516) };
        let colors = stride * l.rows as usize;
        for y in 0..height {
            let from = (y + l.top as usize) * stride + l.left as usize;
            let across = colors + (y + l.top as usize) / 2 * stride + (l.left as usize & !1);
            let (Some(light), Some(color)) = (self.data.get(from..from + width), self.data.get(across..across + (width + 1) / 2 * 2)) else { break };
            let row = &mut out[y * width * 4..(y + 1) * width * 4];
            for ((to, light), color) in row.chunks_mut(8).zip(light.chunks(2)).zip(color.chunks_exact(2)) {
                let (u, v) = (color[0] as i32 - 128, color[1] as i32 - 128);
                let (r, g, b) = (rv * v + 128, -gu * u - gv * v + 128, bu * u + 128);
                for (to, light) in to.chunks_exact_mut(4).zip(light) {
                    let y = 298 * (*light as i32 - 16);
                    to[0] = ((y + b) >> 8).clamp(0, 255) as u8;
                    to[1] = ((y + g) >> 8).clamp(0, 255) as u8;
                    to[2] = ((y + r) >> 8).clamp(0, 255) as u8;
                }
            }
        }
        out
    }
}
