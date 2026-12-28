//! Video and sound for Dust View.
//!
//! A [`Player`] has a thread of its own that takes files apart, decodes, lets sound be heard and
//! picks the picture for each moment. Whoever has the player looks after it now and then with
//! [`Player::poll`], shows the pictures, and loads the parts of the file that it asks for.
//!
//! MP4 is read by [`mp4`]; H.264 and AAC, and everything in other files, is decoded by Windows.

mod decode;
mod feed;
mod mp4;
mod reader;
mod sound;

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use decode::{Frame, Sound};
pub use feed::Info;
use feed::Feed;
use mp4::SECOND;
use sound::{Speaker, Stretch};

/// What something that gives pictures or sound has.
pub(crate) enum Got<T> {
    It(T),
    /// It has yet to be loaded.
    Later,
    End,
    /// Nobody can make sense of it.
    Broken,
}

/// How well a player can play what is described so: `""`, `"maybe"` or `"probably"`, as pages
/// ask for it. `pieces` is for what they put together themselves.
pub fn can_play(kind: &str, pieces: bool) -> &'static str {
    let lower = kind.to_ascii_lowercase();
    let (kind, rest) = lower.split_once(';').unwrap_or((&lower, ""));
    let codecs = rest.split(';').find_map(|p| p.trim().strip_prefix("codecs=")).map(|c| c.trim_matches(['"', '\'', ' ']));
    let list = |known: &dyn Fn(&str) -> bool| match codecs {
        None | Some("") => "maybe",
        Some(all) if all.split(',').all(|c| known(c.trim())) => "probably",
        Some(_) => "",
    };
    // Baseline, main and high, with four bits for each part of a color.
    let h264 = |c: &str| {
        let profile = c.strip_prefix("avc1.").or_else(|| c.strip_prefix("avc3.")).and_then(|p| u32::from_str_radix(p.get(..6)?, 16).ok());
        c == "avc1" || profile.is_some_and(|p| matches!(p >> 16, 0x42 | 0x4d | 0x58 | 0x64) && p & 255 <= 52)
    };
    let aac = |c: &str| matches!(c, "mp4a.40" | "mp4a.40.2" | "mp4a.40.02" | "mp4a.40.5" | "mp4a.40.05" | "mp4a.40.29" | "mp4a.67" | "mp4a");
    match kind.trim() {
        "video/mp4" | "audio/mp4" | "video/x-m4v" | "audio/x-m4a" | "audio/m4a" => list(&|c| h264(c) || aac(c)),
        _ if pieces => "",
        "audio/mpeg" | "audio/mp3" => list(&|c| matches!(c, "mp3" | "mp4a.69" | "mp4a.6b")),
        "audio/wav" | "audio/wave" | "audio/x-wav" => list(&|c| c == "1"),
        "audio/aac" | "audio/aacp" | "audio/flac" | "audio/x-flac" => "maybe",
        _ => "",
    }
}

/// Something has happened, in the order it did.
#[derive(Clone, PartialEq, Debug)]
pub enum Happened {
    /// It is known what is in it.
    Known(Info),
    /// How much is there for this moment: 1 is nothing, 2 this picture, 3 some more, and 4 enough.
    Ready(u8),
    /// It is now at the place that was wanted.
    Sought,
    Ended,
    /// More has been loaded.
    Progress,
    /// What was handed over with this number has been taken in, or makes no sense.
    Added(usize, bool),
    /// Something was taken away from this source.
    Removed(usize),
    Failed(&'static str),
}

/// Blue, green, red and opacity for every pixel.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// What a player has to say since the last time.
#[derive(Default)]
pub struct News {
    pub happened: Vec<Happened>,
    pub picture: Option<Picture>,
    /// Parts of the file to load: the first and the last byte. Goes back by [`Player::loaded`].
    pub wants: Vec<(u64, u64)>,
    /// When to look again; if not at all, nothing will happen by itself.
    pub again: Option<Duration>,
}

enum Order {
    Play(bool),
    Seek(i64),
    Speed(f64, bool),
    Volume(f32),
    Loaded { from: u64, to: u64, bytes: Option<Vec<u8>>, size: Option<u64> },
    AddSource,
    RemoveSource(usize),
    ResetSource(usize),
    Window(usize, i64, i64, i64),
    Append(usize, Vec<u8>),
    Remove(usize, i64, i64),
    End(bool),
    Duration(i64),
}

#[derive(Default)]
struct Shared {
    news: News,
    place: i64,
    /// Since when it has been going on from there, and how fast.
    going: Option<(Instant, f64)>,
    buffered: Vec<(i64, i64)>,
    sources: Vec<Vec<(i64, i64)>>,
    /// So many orders have been carried out.
    done: u64,
    quiet: bool,
    shown: u64,
    skipped: u64,
}

pub struct Player {
    orders: Sender<Order>,
    shared: Arc<Mutex<Shared>>,
    sent: u64,
    sources: usize,
}

fn ticks(seconds: f64) -> i64 {
    // Infinity is at the end of all times.
    (seconds * SECOND as f64).round().clamp(-9e18, 9e18) as i64
}

fn seconds(ticks: i64) -> f64 {
    ticks as f64 / SECOND as f64
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

impl Player {
    /// For a file, of which it then asks for parts.
    pub fn file() -> Self {
        Self::start(Feed::file)
    }

    /// For pieces that are handed over with [`Player::append`].
    pub fn pieces() -> Self {
        Self::start(Feed::pieces)
    }

    fn start(feed: fn() -> Feed) -> Self {
        let (orders, inbox) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let theirs = shared.clone();
        let _ = std::thread::Builder::new().name("media".into()).spawn(move || {
            let begun = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Run::new(feed(), theirs, inbox).run();
            if begun.is_ok() {
                unsafe { CoUninitialize() };
            }
        });
        Self { orders, shared, sent: 0, sources: 0 }
    }

    fn order(&mut self, order: Order) {
        self.sent += 1;
        let _ = self.orders.send(order);
    }

    pub fn play(&mut self, on: bool) {
        self.order(Order::Play(on));
    }

    pub fn seek(&mut self, to: f64) {
        self.order(Order::Seek(ticks(to.max(0.0))));
    }

    pub fn set_speed(&mut self, speed: f64, keep_pitch: bool) {
        self.order(Order::Speed(speed.clamp(0.0625, 16.0), keep_pitch));
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.order(Order::Volume(volume.clamp(0.0, 1.0)));
    }

    /// Hands over a part of the file that was asked for, or says that it can't be had. `size` is
    /// that of the whole file.
    pub fn loaded(&mut self, from: u64, to: u64, bytes: Option<Vec<u8>>, size: Option<u64>) {
        self.order(Order::Loaded { from, to, bytes, size });
    }

    pub fn add_source(&mut self) -> usize {
        self.order(Order::AddSource);
        self.sources += 1;
        self.sources - 1
    }

    pub fn remove_source(&mut self, source: usize) {
        self.order(Order::RemoveSource(source));
    }

    /// What has only come in part is forgotten.
    pub fn reset_source(&mut self, source: usize) {
        self.order(Order::ResetSource(source));
    }

    /// `offset` is added to all times; what is then not within the others is left out.
    pub fn set_window(&mut self, source: usize, offset: f64, from: f64, to: f64) {
        self.order(Order::Window(source, ticks(offset), ticks(from), ticks(to)));
    }

    pub fn append(&mut self, source: usize, bytes: Vec<u8>) {
        self.order(Order::Append(source, bytes));
    }

    pub fn remove(&mut self, source: usize, from: f64, to: f64) {
        self.order(Order::Remove(source, ticks(from), ticks(to)));
    }

    /// Whether everything has been handed over.
    pub fn end(&mut self, on: bool) {
        self.order(Order::End(on));
    }

    pub fn set_duration(&mut self, duration: f64) {
        self.order(Order::Duration(ticks(duration)));
    }

    /// Where it is, in seconds.
    pub fn place(&self) -> f64 {
        let shared = lock(&self.shared);
        let more = shared.going.map_or(0.0, |(since, speed)| since.elapsed().as_secs_f64().min(0.25) * speed);
        seconds(shared.place) + more
    }

    /// From when to when it could play at once; of one source, or in all.
    pub fn buffered(&self, source: Option<usize>) -> Vec<(f64, f64)> {
        let shared = lock(&self.shared);
        let ranges = match source {
            None => &shared.buffered,
            Some(i) => match shared.sources.get(i) {
                Some(ranges) => ranges,
                None => return Vec::new(),
            },
        };
        ranges.iter().map(|r| (seconds(r.0), seconds(r.1))).collect()
    }

    /// How many pictures were shown, and how many came too late for that.
    pub fn counts(&self) -> (u64, u64) {
        let shared = lock(&self.shared);
        (shared.shown, shared.skipped)
    }

    pub fn poll(&mut self) -> News {
        let mut shared = lock(&self.shared);
        let mut news = std::mem::take(&mut shared.news);
        let quiet = shared.quiet && shared.done == self.sent;
        news.again = (!quiet).then(|| Duration::from_millis(if shared.going.is_some() { 8 } else { 12 }));
        news
    }
}

/// So many pictures are decoded ahead.
const FRAMES: usize = 4;

struct Run {
    feed: Feed,
    shared: Arc<Mutex<Shared>>,
    orders: Receiver<Order>,
    done: u64,
    known: Option<Info>,
    failed: bool,

    playing: bool,
    /// The time really goes on; it does not while something is missing.
    going: bool,
    speed: f64,
    keep_pitch: bool,
    volume: f32,
    ready: u8,
    seeking: bool,
    ended: bool,

    /// The place, and since when it goes on from there by the clock.
    place: i64,
    since: Instant,
    /// Where the sound was when the speaker began to count.
    heard_from: i64,

    frames: VecDeque<Frame>,
    frames_end: End,
    last_frame: i64,
    speaker: Option<Speaker>,
    no_speaker: bool,
    stretch: Option<Stretch>,
    sound: VecDeque<f32>,
    sound_end: End,
    /// When the next sound has to begin, so that there are no holes.
    sound_next: Option<i64>,
    /// How many samples have gone to the speaker since it began to count.
    written: u64,
    looked: Instant,
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    More,
    Later,
    Over,
}

impl Run {
    fn new(feed: Feed, shared: Arc<Mutex<Shared>>, orders: Receiver<Order>) -> Self {
        let now = Instant::now();
        Self {
            feed, shared, orders, done: 0, known: None, failed: false, playing: false, going: false, speed: 1.0, keep_pitch: true, volume: 1.0, ready: 0, seeking: false, ended: false,
            place: 0, since: now, heard_from: 0, frames: VecDeque::new(), frames_end: End::Later, last_frame: i64::MIN, speaker: None, no_speaker: false, stretch: None, sound: VecDeque::new(),
            sound_end: End::Later, sound_next: None, written: 0, looked: now,
        }
    }

    fn tell(&self, what: Happened) {
        lock(&self.shared).news.happened.push(what);
    }

    fn run(mut self) {
        let mut pause = Duration::ZERO;
        loop {
            // As long as nothing changes, only an order can bring something new.
            let order = if pause > Duration::from_secs(1) { self.orders.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { self.orders.recv_timeout(pause) };
            match order {
                Ok(order) => {
                    self.carry_out(order);
                    while let Ok(order) = self.orders.try_recv() {
                        self.carry_out(order);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            pause = if self.failed { Duration::MAX } else { self.step() };
            let place = self.now();
            let mut shared = lock(&self.shared);
            shared.news.wants.append(&mut self.feed.parts.wants);
            (shared.place, shared.done) = (place, self.done);
            shared.going = self.going.then(|| (Instant::now(), self.speed));
            shared.quiet = pause > Duration::from_secs(1);
        }
    }

    fn carry_out(&mut self, order: Order) {
        self.done += 1;
        match order {
            Order::Play(on) => {
                self.playing = on;
                if on && self.ended {
                    self.seek(0);
                }
                if !on {
                    self.go(false);
                }
            }
            Order::Seek(to) => {
                let end = self.known.and_then(|k| k.duration);
                self.seek(end.map_or(to, |e| to.min(e)));
                self.seeking = true;
            }
            Order::Speed(speed, keep_pitch) => {
                if (speed, keep_pitch) != (self.speed, self.keep_pitch) {
                    let at = self.now();
                    self.go(false);
                    (self.speed, self.keep_pitch) = (speed, keep_pitch);
                    if !self.feed.seek_sound(at) {
                        self.feed.seek(at);
                        self.drop_frames();
                    }
                    self.drop_sound(at);
                }
            }
            Order::Volume(volume) => {
                self.volume = volume;
                self.speaker.iter().for_each(|s| s.set_volume(volume));
            }
            Order::Loaded { from, to, bytes, size } => match bytes {
                Some(bytes) => self.feed.parts.receive(from, &bytes, size),
                None => {
                    self.feed.parts.lost(from, to);
                    if self.known.is_none() {
                        self.fail("The file could not be loaded.");
                    }
                }
            },
            Order::AddSource => { self.feed.add_source(); }
            Order::RemoveSource(n) => { self.feed.remove_source(n); self.look(); }
            Order::ResetSource(n) => self.feed.reset_source(n),
            Order::Window(n, offset, from, to) => self.feed.set_window(n, offset, from, to),
            Order::Append(n, bytes) => {
                let now = self.now();
                self.feed.place(now);
                let well = self.feed.append(n, &bytes);
                self.look();
                self.meet();
                self.tell(Happened::Added(n, well));
            }
            Order::Remove(n, from, to) => {
                self.feed.remove(n, from, to);
                self.look();
                self.tell(Happened::Removed(n));
            }
            Order::End(on) => {
                self.feed.ended = on;
                self.wait_again();
            }
            Order::Duration(d) => {
                if let Some(info) = &mut self.feed.info {
                    info.duration = Some(d);
                }
                if let Some(info) = &mut self.known {
                    info.duration = Some(d);
                }
            }
        }
        self.wait_again();
    }

    /// More may be there now.
    fn wait_again(&mut self) {
        for end in [&mut self.frames_end, &mut self.sound_end] {
            if *end == End::Later || *end == End::Over && !self.feed.is_file() && !self.ended {
                *end = End::More;
            }
        }
    }

    fn fail(&mut self, why: &'static str) {
        self.go(false);
        self.failed = true;
        self.tell(Happened::Failed(why));
    }

    fn drop_frames(&mut self) {
        self.frames.clear();
        self.frames_end = End::More;
    }

    fn drop_sound(&mut self, at: i64) {
        self.sound.clear();
        (self.stretch, self.sound_next, self.sound_end, self.written) = (None, None, End::More, 0);
        (self.place, self.heard_from, self.since) = (at, at, Instant::now());
        self.speaker.iter_mut().for_each(Speaker::clear);
    }

    fn seek(&mut self, to: i64) {
        self.go(false);
        self.feed.seek(to);
        self.drop_frames();
        self.drop_sound(to);
        (self.last_frame, self.ended) = (i64::MIN, false);
        self.ready = self.ready.min(1);
    }

    /// Whether the speaker says how far it is.
    fn by_ear(&self) -> bool {
        self.written > 0 && self.speaker.is_some()
    }

    fn now(&self) -> i64 {
        if !self.going {
            return self.place;
        }
        if self.by_ear()
            && let Some(heard) = self.speaker.as_ref().and_then(|s| s.heard().ok())
        {
            return self.heard_from + ticks(heard * self.speed);
        }
        self.place + ticks(self.since.elapsed().as_secs_f64() * self.speed)
    }

    fn go(&mut self, on: bool) {
        if self.going == on {
            return;
        }
        if on {
            self.since = Instant::now();
        } else {
            self.place = self.now();
        }
        self.going = on;
        if self.written > 0 || !on {
            self.speaker.iter_mut().for_each(|s| s.run(on));
        }
    }

    /// Notes what has been loaded.
    fn look(&mut self) {
        let all = self.feed.buffered(None);
        let sources = if self.feed.is_file() { Vec::new() } else { (0..16).map(|i| self.feed.buffered(Some(i))).collect() };
        let mut shared = lock(&self.shared);
        (shared.buffered, shared.sources) = (all, sources);
    }

    /// Tells what is in it, once that is known.
    fn meet(&mut self) {
        if let Some(info) = self.feed.info
            && self.known != Some(info)
        {
            let first = self.known.is_none();
            // With pieces, the second kind can come a little later.
            self.known = Some(info);
            self.tell(Happened::Known(info));
            if first {
                self.ready = 1;
                self.look();
            }
        }
    }

    /// Does what there is to do, and says for how long there will be nothing.
    fn step(&mut self) -> Duration {
        if self.known.is_none() && self.feed.is_file() {
            self.feed.open();
            if self.feed.broken {
                self.fail("The file can't be played.");
                return Duration::MAX;
            }
        }
        self.meet();
        let Some(info) = self.known else { return Duration::MAX };
        if self.feed.has_changed() && self.looked.elapsed() > Duration::from_millis(300) {
            self.looked = Instant::now();
            self.look();
            self.tell(Happened::Progress);
        }
        let now = self.now();
        self.feed.place(now);
        let begun = Instant::now();
        let mut busy = false;

        // Pictures
        while self.frames.len() < FRAMES && self.frames_end == End::More {
            match self.feed.frame() {
                Got::It(frame) => self.frames.push_back(frame),
                Got::Later => self.frames_end = End::Later,
                Got::End => self.frames_end = End::Over,
                Got::Broken => {
                    self.fail("The pictures can't be decoded.");
                    return Duration::MAX;
                }
            }
            // The sound must not wait for pictures.
            if begun.elapsed() > Duration::from_millis(15) {
                busy = true;
                break;
            }
        }

        // Sound, half a second ahead
        while self.sound_end == End::More && self.sound.len() < self.speaker.as_ref().map_or(48000, |s| (s.rate * s.channels) as usize / 2) {
            match self.feed.sound() {
                Got::It(sound) => self.hear(sound),
                Got::Later => self.sound_end = End::Later,
                Got::End => self.sound_end = End::Over,
                Got::Broken => {
                    self.fail("The sound can't be decoded.");
                    return Duration::MAX;
                }
            }
        }
        if let Some(speaker) = &self.speaker
            && !self.sound.is_empty()
        {
            self.sound.make_contiguous();
            match speaker.write(self.sound.as_slices().0) {
                Ok(count) => {
                    let first = self.written == 0 && count > 0;
                    self.sound.drain(..count);
                    if first {
                        // From here on, it goes by the speaker.
                        self.heard_from = self.sound_begin(now);
                        self.written = count as u64;
                        if self.going {
                            self.speaker.as_mut().unwrap().run(true);
                        }
                    }
                }
                // Somebody has pulled the plug.
                Err(_) => {
                    let at = self.now();
                    (self.speaker, self.no_speaker, self.written) = (None, true, 0);
                    (self.place, self.since) = (at, Instant::now());
                    self.sound.clear();
                }
            }
        }

        // Whether it can go on
        let pictures = match self.frames.len() {
            _ if !info.video || self.frames_end == End::Over => 4,
            0 => 2,
            1 => 3,
            _ => 4,
        };
        let left = self.speaker.as_ref().map_or(0, |s| s.left() as usize);
        let sounds = match self.sound.len() + left {
            _ if !info.sound || self.sound_end == End::Over || self.no_speaker => 4,
            0 => 2,
            _ if self.sound_end == End::Later && !self.going => 3,
            _ => 4,
        };
        let mut ready = pictures.min(sounds);
        // With the last picture still to be seen, nothing is missing yet.
        if self.going && ready == 2 && info.video && self.frames.is_empty() && sounds > 2 && now < self.last_frame + SECOND / 5 {
            ready = 3;
        }

        // The picture for this moment
        let mut chosen = None;
        while self.frames.front().is_some_and(|f| f.show <= now || self.last_frame == i64::MIN) {
            if chosen.is_some() {
                lock(&self.shared).skipped += 1;
            }
            let frame = self.frames.pop_front().unwrap();
            self.last_frame = frame.show;
            chosen = Some(frame);
        }
        if let Some(frame) = chosen {
            let picture = Picture { width: frame.layout.width, height: frame.layout.height, pixels: frame.pixels() };
            let mut shared = lock(&self.shared);
            shared.shown += 1;
            shared.news.picture = Some(picture);
            drop(shared);
            ready = ready.max(2);
            busy = true;
        }
        if self.last_frame == i64::MIN && info.video && self.frames_end != End::Over {
            ready = 1;
        }

        if ready != self.ready {
            self.ready = ready;
            self.tell(Happened::Ready(ready));
        }
        if self.seeking && ready >= 2 {
            self.seeking = false;
            self.tell(Happened::Sought);
        }

        // Sound can end before the pictures do; from then on, it goes by the clock.
        if self.by_ear() && self.sound_end == End::Over && self.sound.is_empty() && left == 0 {
            (self.place, self.since, self.written) = (now, Instant::now(), 0);
        }

        // The end
        let whole = self.feed.is_file() || self.feed.ended;
        let nothing = whole && self.frames.is_empty() && self.frames_end == End::Over && self.sound.is_empty() && self.sound_end == End::Over && left == 0;
        if nothing && !self.ended && self.playing {
            // After the sound, the last picture is there for a while.
            let end = info.duration.unwrap_or(now);
            if now + SECOND / 50 >= end || now > self.last_frame.saturating_add(SECOND / 2) {
                self.go(false);
                (self.place, self.ended, self.playing) = (end.max(now), true, false);
                self.tell(Happened::Ended);
                return Duration::MAX;
            }
        }
        if self.playing && !self.ended {
            if ready >= 3 {
                self.go(true);
            } else if self.going {
                self.go(false);
            }
        }
        if busy {
            return Duration::ZERO;
        }
        if !self.going {
            // It goes on when more is loaded, which comes as an order.
            let later = self.frames_end != End::More && self.sound_end != End::More;
            let full = self.frames.len() >= FRAMES || later;
            return if full && !(self.playing && ready >= 3) { Duration::MAX } else { Duration::from_millis(20) };
        }
        let next = self.frames.front().map_or(10.0, |f| seconds(f.show - now) * 1000.0 / self.speed).clamp(1.0, 10.0);
        Duration::from_secs_f64(next / 1000.0)
    }

    fn sound_begin(&self, now: i64) -> i64 {
        if self.sound_next.is_some() { self.heard_from } else { now }
    }

    /// Puts sound after what is there already.
    fn hear(&mut self, sound: Sound) {
        if self.no_speaker {
            return;
        }
        if self.speaker.as_ref().is_none_or(|s| (s.rate, s.channels) != (sound.rate, sound.channels)) {
            let at = self.now();
            let going = self.going;
            self.go(false);
            self.speaker = Speaker::new(sound.rate, sound.channels).ok();
            self.no_speaker = self.speaker.is_none();
            self.sound.clear();
            (self.stretch, self.sound_next, self.written) = (None, None, 0);
            (self.place, self.heard_from) = (at, at);
            self.speaker.iter().for_each(|s| s.set_volume(self.volume));
            self.go(going);
            if self.no_speaker {
                return;
            }
        }
        let (rate, channels) = (sound.rate as i64, sound.channels as usize);
        let next = *self.sound_next.get_or_insert(self.heard_from);
        let mut data = &sound.data[..];
        let off = sound.show - next;
        // Small differences only come from rounding.
        if off > SECOND / 50 {
            let hole = (off.min(20 * SECOND) * rate / SECOND) as usize * channels;
            self.sound.extend(std::iter::repeat_n(0.0, (hole as f64 / self.speed) as usize / channels * channels));
        } else if off < -SECOND / 50 {
            let skip = (-off * rate / SECOND) as usize * channels;
            data = data.get(skip..).unwrap_or(&[]);
        }
        let begin = if off.abs() > SECOND / 50 { sound.show.max(next) } else { next };
        self.sound_next = Some(begin + (data.len() / channels) as i64 * SECOND / rate);
        let (speed, keep_pitch) = (self.speed, self.keep_pitch);
        self.stretch.get_or_insert_with(|| Stretch::new(speed, keep_pitch, channels as u32)).add(data, rate as u32, &mut self.sound);
    }
}
