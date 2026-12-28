//! Files that are not MP4, or that have something else in them. Windows reads those itself, as
//! soon as they are complete.

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{GUID, Result};

use crate::Got;
use crate::decode::{Frame, Layout, Sound, bytes_of, layout_of, set_type, sound_from, sound_of, start};

pub struct Reader {
    reader: IMFSourceReader,
    pub duration: Option<i64>,
    pub layout: Option<Layout>,
    sound: Option<(u32, u32, bool)>,
    from: i64,
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

impl Reader {
    pub fn new(bytes: &[u8]) -> Result<Self> {
        start()?;
        unsafe {
            let stream = SHCreateMemStream(Some(bytes)).ok_or_else(|| windows::core::Error::from(MF_E_INVALIDMEDIATYPE))?;
            let reader = MFCreateSourceReaderFromByteStream(&MFCreateMFByteStreamOnStream(&stream)?, None)?;
            let choose = |stream: u32, kind: GUID, format: GUID| -> Result<IMFMediaType> {
                reader.SetCurrentMediaType(stream, None, &set_type(kind, format)?)?;
                reader.SetStreamSelection(stream, true)?;
                reader.GetCurrentMediaType(stream)
            };
            let layout = choose(VIDEO, MFMediaType_Video, MFVideoFormat_NV12).and_then(|t| layout_of(&t)).ok();
            let sound = choose(SOUND, MFMediaType_Audio, MFAudioFormat_Float).and_then(|t| sound_of(&t)).ok();
            if layout.is_none() && sound.is_none() {
                return Err(MF_E_INVALIDMEDIATYPE.into());
            }
            let duration = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok();
            let duration = duration.and_then(|d| u64::try_from(&d).ok()).map(|d| d as i64).filter(|&d| d > 0);
            Ok(Self { reader, duration, layout, sound, from: 0 })
        }
    }

    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }

    pub fn seek(&mut self, to: i64) {
        self.from = to;
        unsafe {
            let _ = self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(to));
        }
    }

    fn read(&mut self, stream: u32) -> Option<(IMFSample, i64)> {
        loop {
            let (mut flags, mut at, mut sample) = (0, 0, None);
            unsafe { self.reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).ok()? };
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 > 0
                && let Ok(t) = unsafe { self.reader.GetCurrentMediaType(stream) }
            {
                if stream == VIDEO { self.layout = layout_of(&t).ok() } else { self.sound = sound_of(&t).ok() }
            }
            if let Some(sample) = sample {
                return Some((sample, at));
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 > 0 {
                return None;
            }
        }
    }

    pub fn frame(&mut self) -> Got<Frame> {
        while let Some((sample, show)) = self.read(VIDEO) {
            let length = unsafe { sample.GetSampleDuration().unwrap_or(333_333) };
            if show + length <= self.from {
                continue;
            }
            let (Some(layout), Ok(data)) = (self.layout, bytes_of(&sample)) else { return Got::End };
            return Got::It(Frame { show, length, layout, data });
        }
        Got::End
    }

    pub fn sound(&mut self) -> Got<Sound> {
        let Some((sample, show)) = self.read(SOUND) else { return Got::End };
        let (Some(sound), Ok(data)) = (self.sound, bytes_of(&sample)) else { return Got::End };
        Got::It(sound_from(&data, show, sound))
    }
}
