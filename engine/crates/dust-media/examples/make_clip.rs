//! Makes the short films that the tests play: a second of red and a second of blue with a white
//! bar that moves, and a quiet tone.
//!
//! `cargo run --example make_clip -- tests/files [width] [height] [seconds]`

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HSTRING, Result};

const RATE: u32 = 25;

fn kind(major: GUID, minor: GUID) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &major)?;
        t.SetGUID(&MF_MT_SUBTYPE, &minor)?;
        Ok(t)
    }
}

fn sample(bytes: &[u8], at: i64, length: i64) -> Result<IMFSample> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut to = std::ptr::null_mut();
        buffer.Lock(&mut to, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(at)?;
        sample.SetSampleDuration(length)?;
        Ok(sample)
    }
}

fn make(path: &str, pieces: bool, (width, height): (u32, u32), seconds: u32) -> Result<()> {
    unsafe {
        let mut about = None;
        MFCreateAttributes(&mut about, 1)?;
        let about = about.unwrap();
        about.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, if pieces { &MFTranscodeContainerType_FMPEG4 } else { &MFTranscodeContainerType_MPEG4 })?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &about)?;
        let size = (width as u64) << 32 | height as u64;
        let picture = |minor| -> Result<IMFMediaType> {
            let t = kind(MFMediaType_Video, minor)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            t.SetUINT64(&MF_MT_FRAME_RATE, (RATE as u64) << 32 | 1)?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            Ok(t)
        };
        let out = picture(MFVideoFormat_H264)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, width * height * 2)?;
        out.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, RATE)?;
        let video = writer.AddStream(&out)?;
        writer.SetInputMediaType(video, &picture(MFVideoFormat_NV12)?, None)?;
        let tone = |minor| -> Result<IMFMediaType> {
            let t = kind(MFMediaType_Audio, minor)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 44100)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            Ok(t)
        };
        let out = tone(MFAudioFormat_AAC)?;
        out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 12000)?;
        let sound = writer.AddStream(&out)?;
        let input = tone(MFAudioFormat_PCM)?;
        input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 44100 * 4)?;
        writer.SetInputMediaType(sound, &input, None)?;
        writer.BeginWriting()?;
        let length = 10_000_000 / RATE as i64;
        for i in 0..RATE * seconds {
            let (y, u, v) = if i / RATE % 2 == 0 { (81, 90, 240) } else { (41, 240, 110) };
            let (w, h) = (width as usize, height as usize);
            let mut frame = vec![y; w * h * 3 / 2];
            frame[w * h..].chunks_exact_mut(2).for_each(|c| (c[0], c[1]) = (u, v));
            let bar = i as usize * 4 % w;
            for row in 0..h / 4 {
                (bar..(bar + 8).min(w)).for_each(|x| frame[row * w + x] = 235);
            }
            writer.WriteSample(video, &sample(&frame, i as i64 * length, length)?)?;
            let first = i as usize * 1764;
            let wave: Vec<u8> = (first..first + 1764).flat_map(|n| {
                let v = ((n as f32 * 440.0 * std::f32::consts::TAU / 44100.0).sin() * 1000.0) as i16;
                let [a, b] = v.to_le_bytes();
                [a, b, a, b]
            }).collect();
            writer.WriteSample(sound, &sample(&wave, i as i64 * length, length)?)?;
        }
        writer.Finalize()
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = args.first().map_or("tests/files", String::as_str);
    let number = |i: usize, usual: u32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(usual);
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
    }
    let size = (number(1, 160), number(2, 120));
    make(&format!("{folder}/clip.mp4"), false, size, number(3, 2))?;
    make(&format!("{folder}/pieces.mp4"), true, size, number(3, 2))
}
