//! Lets sound be heard, and says how far it has come: pictures go by that.

use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::Result;

pub struct Speaker {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: IAudioClock,
    volume: IAudioStreamVolume,
    pub rate: u32,
    pub channels: u32,
    room: u32,
    running: bool,
}

impl Speaker {
    pub fn new(rate: u32, channels: u32) -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            let block = channels as u16 * 4;
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16, nChannels: channels as u16, nSamplesPerSec: rate, nAvgBytesPerSec: rate * block as u32, nBlockAlign: block, wBitsPerSample: 32, cbSize: 0 };
            // Windows changes it into what the device wants.
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 3_000_000, 0, &format, None)?;
            let room = client.GetBufferSize()?;
            Ok(Self { render: client.GetService()?, clock: client.GetService()?, volume: client.GetService()?, client, rate, channels, room, running: false })
        }
    }

    /// Writes as much as there is room for, and says how many samples that were.
    pub fn write(&self, data: &[f32]) -> Result<usize> {
        unsafe {
            let frames = (self.room - self.client.GetCurrentPadding()?.min(self.room)).min((data.len() / self.channels as usize) as u32);
            if frames == 0 {
                return Ok(0);
            }
            let count = (frames * self.channels) as usize;
            let to = self.render.GetBuffer(frames)?;
            // SAFETY: Windows has made room for so many.
            std::ptr::copy_nonoverlapping(data.as_ptr(), to.cast::<f32>(), count);
            self.render.ReleaseBuffer(frames, 0)?;
            Ok(count)
        }
    }

    /// How many samples, for each channel, have yet to be heard.
    pub fn left(&self) -> u32 {
        unsafe { self.client.GetCurrentPadding().unwrap_or(0) }
    }

    /// How many seconds have been heard.
    pub fn heard(&self) -> Result<f64> {
        unsafe {
            let mut at = 0;
            self.clock.GetPosition(&mut at, None)?;
            Ok(at as f64 / self.clock.GetFrequency()?.max(1) as f64)
        }
    }

    pub fn run(&mut self, on: bool) {
        if self.running != on {
            self.running = on;
            unsafe {
                let _ = if on { self.client.Start() } else { self.client.Stop() };
            }
        }
    }

    /// Forgets what has yet to be heard, and counts from nothing.
    pub fn clear(&mut self) {
        self.run(false);
        unsafe {
            let _ = self.client.Reset();
        }
    }

    pub fn set_volume(&self, volume: f32) {
        unsafe {
            let _ = self.volume.SetAllVolumes(&vec![volume; self.channels as usize]);
        }
    }
}

/// Makes sound faster or slower, if wanted without making it higher or lower.
pub struct Stretch {
    pub speed: f64,
    pub keep_pitch: bool,
    channels: usize,
    waiting: Vec<f32>,
    /// Where in `waiting` it goes on, if the pitch changes along.
    at: f64,
    /// What the next piece is blended with.
    tail: Vec<f32>,
}

impl Stretch {
    pub fn new(speed: f64, keep_pitch: bool, channels: u32) -> Self {
        Self { speed, keep_pitch, channels: channels as usize, waiting: Vec::new(), at: 0.0, tail: Vec::new() }
    }

    pub fn add(&mut self, data: &[f32], rate: u32, out: &mut std::collections::VecDeque<f32>) {
        if self.speed == 1.0 {
            out.extend(data);
            return;
        }
        self.waiting.extend_from_slice(data);
        let n = self.channels;
        if !self.keep_pitch {
            loop {
                let i = self.at as usize;
                if (i + 2) * n > self.waiting.len() {
                    break;
                }
                let t = (self.at - i as f64) as f32;
                (0..n).for_each(|c| out.push_back(self.waiting[i * n + c] * (1.0 - t) + self.waiting[(i + 1) * n + c] * t));
                self.at += self.speed;
            }
            let done = (self.at as usize).min(self.waiting.len() / n);
            self.waiting.drain(..done * n);
            self.at -= done as f64;
            return;
        }
        // Pieces of a fiftieth of a second are taken at other distances than they are put at.
        // Each is moved a little, to where it fits best to the one before.
        let hop = (rate / 50) as usize;
        let reach = (rate / 200) as usize;
        while self.waiting.len() >= (2 * hop + reach + (hop as f64 * self.speed) as usize) * n {
            let mut best = 0;
            if self.tail.is_empty() {
                self.tail = self.waiting[..hop * n].to_vec();
            } else {
                let mut most = f32::MIN;
                for shift in (0..=reach).step_by(4) {
                    let like: f32 = (0..hop).step_by(8).map(|i| self.tail[i * n] * self.waiting[(shift + i) * n]).sum();
                    if like > most {
                        (most, best) = (like, shift);
                    }
                }
            }
            for i in 0..hop {
                let t = i as f32 / hop as f32;
                (0..n).for_each(|c| out.push_back(self.tail[i * n + c] * (1.0 - t) + self.waiting[(best + i) * n + c] * t));
            }
            self.tail = self.waiting[(best + hop) * n..(best + 2 * hop) * n].to_vec();
            self.waiting.drain(..(hop as f64 * self.speed) as usize * n);
        }
    }
}
