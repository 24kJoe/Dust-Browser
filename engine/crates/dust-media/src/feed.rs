//! Where pictures and sound come from: a file that is loaded bit by bit, or the pieces that a
//! page hands over.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::Got;
use crate::decode::{Decoded, Decoder, Frame, Sound};
use crate::mp4::{Codec, Data, Format, Movie, Piece, Pieces, SECOND, Sample, Track, head};
use crate::reader::Reader;

/// Files are loaded in blocks of this size.
const BLOCK: u64 = 256 << 10;
/// So many of them ahead of where it plays, and so many in one go.
const AHEAD: u64 = 48;
const AT_ONCE: u64 = 8;
/// More of a file is not kept.
const KEPT: usize = 1000;
/// Files that Windows reads itself have to be here as a whole.
const WHOLE: u64 = 512 << 20;
/// Pieces beyond this make room for new ones.
const PIECES: usize = 160 << 20;
/// Holes that nobody sees or hears.
const HOLE: i64 = SECOND / 8;

/// A file of which only parts are there.
#[derive(Default)]
pub struct Parts {
    pub size: Option<u64>,
    blocks: HashMap<u64, Vec<u8>>,
    asked: HashSet<u64>,
    /// From where to where, for whoever loads it.
    pub wants: Vec<(u64, u64)>,
    changed: bool,
}

impl Parts {
    pub fn receive(&mut self, from: u64, bytes: &[u8], size: Option<u64>) {
        self.size = size.or(self.size);
        for (i, part) in bytes.chunks(BLOCK as usize).enumerate() {
            let number = from / BLOCK + i as u64;
            self.asked.remove(&number);
            let end = self.size.is_some_and(|s| number * BLOCK + part.len() as u64 >= s);
            if part.len() as u64 == BLOCK || end {
                self.blocks.insert(number, part.to_vec());
            }
        }
        self.changed = true;
    }

    /// It did not come.
    pub fn lost(&mut self, from: u64, to: u64) {
        (from / BLOCK..=to / BLOCK).for_each(|n| { self.asked.remove(&n); });
    }

    fn ask(&mut self, from: u64, count: u64) {
        let last = self.size.map_or(u64::MAX, |s| s.div_ceil(BLOCK));
        let mut begin = None;
        for n in from..from.saturating_add(count).min(last) {
            if self.blocks.contains_key(&n) || !self.asked.insert(n) {
                if let Some(b) = begin.take() {
                    self.wants.push((b * BLOCK, n * BLOCK - 1));
                }
            } else {
                let b = *begin.get_or_insert(n);
                if n + 1 - b >= AT_ONCE {
                    self.wants.push((b * BLOCK, (n + 1) * BLOCK - 1));
                    begin = None;
                }
            }
        }
        if let Some(b) = begin {
            self.wants.push((b * BLOCK, from.saturating_add(count).min(last) * BLOCK - 1));
        }
    }

    fn has(&self, at: u64, length: u64) -> bool {
        (at / BLOCK..=(at + length.max(1) - 1) / BLOCK).all(|n| self.blocks.contains_key(&n))
    }

    /// None if it has yet to come; it has been asked for then.
    fn read(&mut self, at: u64, length: u64) -> Option<Vec<u8>> {
        let (first, last) = (at / BLOCK, (at + length.max(1) - 1) / BLOCK);
        if !self.has(at, length) {
            self.ask(first, last - first + 1);
            return None;
        }
        let mut out = Vec::with_capacity(length as usize);
        for n in first..=last {
            let block = &self.blocks[&n];
            let (from, to) = (at.max(n * BLOCK) - n * BLOCK, (at + length).min((n + 1) * BLOCK) - n * BLOCK);
            out.extend(block.get(from as usize..(to as usize).min(block.len()))?);
        }
        Some(out)
    }

    /// Loads what comes soon, and forgets what is far away.
    fn look_ahead(&mut self, at: u64) {
        let here = at / BLOCK;
        self.ask(here, AHEAD);
        if self.blocks.len() > KEPT {
            self.blocks.retain(|&n, _| n + 100 > here && n < here + 2 * AHEAD || n < 4);
            self.changed = true;
        }
    }
}

/// The samples of one kind, and how far they have been decoded.
struct Stream {
    formats: Vec<Format>,
    samples: BTreeMap<i64, (usize, Sample)>,
    /// From when to when there is something, without holes.
    ranges: Vec<(i64, i64)>,
    /// The pieces' source that it belongs to.
    owner: usize,
    /// Where to begin, if that has yet to be found.
    seeking: Option<i64>,
    /// What ends before this is not shown.
    from: i64,
    next: i64,
    end: i64,
    decoder: Option<(usize, Decoder)>,
    out: VecDeque<Decoded>,
    drained: bool,
    mistakes: u32,
}

impl Stream {
    fn new(owner: usize) -> Self {
        Self { formats: Vec::new(), samples: BTreeMap::new(), ranges: Vec::new(), owner, seeking: Some(0), from: 0, next: 0, end: 0, decoder: None, out: VecDeque::new(), drained: false, mistakes: 0 }
    }

    fn format(&mut self, format: &Format) -> usize {
        match self.formats.iter().position(|f| f == format) {
            Some(i) => i,
            None => {
                self.formats.push(format.clone());
                self.formats.len() - 1
            }
        }
    }

    fn find_ranges(&mut self) {
        let mut times: Vec<(i64, i64)> = self.samples.values().map(|(_, s)| (s.show, s.show + s.length)).collect();
        times.sort_unstable();
        self.ranges = joined(times);
    }

    fn seek(&mut self, to: i64) {
        (self.seeking, self.from, self.drained) = (Some(to), to, false);
        self.out.clear();
        if let Some((_, decoder)) = &mut self.decoder {
            decoder.flush();
        }
    }

    /// Finds the last sample to begin with before a time.
    fn begin(&mut self, at: i64, all_there: bool) -> Option<()> {
        let there = self.ranges.iter().any(|r| r.0 <= at + HOLE * 2 && r.1 > at);
        if !there && !all_there {
            return None;
        }
        // Samples are in the order they are decoded, so some that are shown later come before.
        let before = self.samples.range(..=at + SECOND).rev().find(|(_, (_, s))| s.key && s.show <= at);
        let first = before.or_else(|| self.samples.iter().find(|(_, (_, s))| s.key && s.show > at));
        let (&next, _) = first?;
        (self.next, self.end, self.seeking) = (next, next, None);
        Some(())
    }

    /// `all_there` is whether nothing will be added any more.
    fn pull(&mut self, mut parts: Option<&mut Parts>, all_there: bool) -> Got<Decoded> {
        loop {
            while let Some(it) = self.out.pop_front() {
                let end = match &it {
                    Decoded::Frame(f) => f.show + f.length.max(1),
                    Decoded::Sound(s) => s.show + s.frames() as i64 * SECOND / s.rate.max(1) as i64,
                };
                if end > self.from {
                    return Got::It(it);
                }
            }
            if let Some(at) = self.seeking
                && self.begin(at, all_there).is_none()
            {
                return if all_there { Got::End } else { Got::Later };
            }
            let next = self.samples.range(self.next..).next();
            let next = next.filter(|(_, (_, s))| all_there || s.decode <= self.end + 4 * HOLE);
            let Some((&at, (format, sample))) = next else {
                if !all_there {
                    return Got::Later;
                }
                if !std::mem::replace(&mut self.drained, true)
                    && let Some((_, decoder)) = &mut self.decoder
                {
                    let mut out = Vec::new();
                    decoder.drain(&mut out);
                    self.out.extend(out);
                    continue;
                }
                return Got::End;
            };
            let loaded;
            let data: &[u8] = match &sample.data {
                Data::Here(all, from, length) => &all[*from..*from + *length],
                Data::At(from, length) => {
                    let Some(parts) = parts.as_deref_mut() else { return Got::End };
                    let Some(data) = parts.read(*from, *length as u64) else { return Got::Later };
                    parts.look_ahead(*from);
                    loaded = data;
                    &loaded
                }
            };
            let mut out = Vec::new();
            if self.decoder.as_ref().is_none_or(|d| d.0 != *format) {
                // Another quality has taken the place of what was here; that begins earlier.
                if !sample.key && self.samples.range(..at).next_back().is_some_and(|(_, (f, _))| f == format) {
                    let show = sample.show;
                    (self.seeking, self.from) = (Some(show), self.from.max(show));
                    continue;
                }
                if let Some((_, mut old)) = self.decoder.take() {
                    old.drain(&mut out);
                }
                match Decoder::new(&self.formats[*format]) {
                    Ok(new) => self.decoder = Some((*format, new)),
                    Err(_) => return Got::Broken,
                }
            }
            let decoder = &mut self.decoder.as_mut().unwrap().1;
            match decoder.decode(data, sample.show, sample.length, sample.key, &mut out) {
                Ok(()) => self.mistakes = 0,
                Err(_) => self.mistakes += 1,
            }
            if self.mistakes > 50 {
                return Got::Broken;
            }
            self.out.extend(out);
            (self.next, self.end) = (at + 1, sample.decode + sample.length);
        }
    }
}

/// Puts ranges together that touch, or nearly.
fn joined(times: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    let mut all: Vec<(i64, i64)> = Vec::new();
    for (from, to) in times {
        match all.last_mut() {
            Some(last) if from <= last.1 + HOLE => last.1 = last.1.max(to),
            _ => all.push((from, to)),
        }
    }
    all
}

/// Where both have something.
fn shared(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let pairs = a.iter().flat_map(|x| b.iter().map(move |y| (x.0.max(y.0), x.1.min(y.1))));
    pairs.filter(|r| r.0 < r.1).collect()
}

/// What is known once it has begun to load.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Info {
    pub duration: Option<i64>,
    pub width: u32,
    pub height: u32,
    pub video: bool,
    pub sound: bool,
}

/// What a page puts together itself, for one of its buffers.
#[derive(Default)]
struct Source {
    pieces: Pieces,
    offset: i64,
    window: (i64, i64),
}

enum Kind {
    /// Looking at the boxes of a file, one after the other.
    Opening(u64),
    /// Waiting for all of it.
    Whole,
    File,
    Read(Reader),
    Pieces(Vec<Option<Source>>),
}

pub struct Feed {
    kind: Kind,
    pub parts: Parts,
    pub info: Option<Info>,
    video: Option<Stream>,
    sound: Option<Stream>,
    /// Nothing more will come.
    pub ended: bool,
    pub broken: bool,
    place: i64,
}

impl Feed {
    pub fn file() -> Self {
        let mut parts = Parts::default();
        parts.ask(0, AT_ONCE);
        Self { kind: Kind::Opening(0), parts, info: None, video: None, sound: None, ended: true, broken: false, place: 0 }
    }

    pub fn pieces() -> Self {
        Self { kind: Kind::Pieces(Vec::new()), parts: Parts::default(), info: None, video: None, sound: None, ended: false, broken: false, place: 0 }
    }

    /// Goes on with finding out what is in the file.
    pub fn open(&mut self) {
        if let Kind::Opening(mut at) = self.kind {
            loop {
                if self.parts.size.is_some_and(|s| at + 8 > s) {
                    self.kind = Kind::Whole;
                    break;
                }
                let some = self.parts.size.map_or(16, |s| (s - at).min(16));
                let Some(start) = self.parts.read(at, some) else { return };
                let Some((name, skip, length)) = head(&start) else { self.kind = Kind::Whole; break };
                if at == 0 && !matches!(&name, b"ftyp" | b"moov" | b"styp" | b"free" | b"mdat" | b"skip" | b"wide") {
                    self.kind = Kind::Whole;
                    break;
                }
                let end = length.map(|l| at.saturating_add(l));
                if &name == b"moov" {
                    let Some(length) = length.filter(|l| *l < 256 << 20) else { self.kind = Kind::Whole; break };
                    let Some(all) = self.parts.read(at + skip as u64, length - skip as u64) else { return };
                    let movie = Movie::read(&all).filter(|m| !m.in_pieces && m.tracks.iter().any(|t| !t.samples.is_empty()));
                    match movie {
                        Some(movie) => {
                            self.take(movie);
                            self.kind = Kind::File;
                        }
                        None => self.kind = Kind::Whole,
                    }
                    break;
                }
                let Some(end) = end else { self.kind = Kind::Whole; break };
                at = end;
                self.kind = Kind::Opening(at);
            }
        }
        if let Kind::Whole = self.kind {
            let size = self.parts.size;
            if size.is_some_and(|s| s > WHOLE) {
                self.broken = true;
                return;
            }
            let Some(size) = size else { return self.parts.ask(0, AT_ONCE) };
            let Some(all) = self.parts.read(0, size) else { return };
            self.parts = Parts::default();
            // An MP4 file can be made of pieces, too.
            if all.get(4..8) == Some(b"ftyp") {
                self.kind = Kind::Pieces(vec![Some(Source { window: (i64::MIN, i64::MAX), ..Source::default() })]);
                if self.append(0, &all) && self.info.is_some() {
                    return;
                }
                (self.info, self.video, self.sound) = (None, None, None);
            }
            match Reader::new(&all) {
                Ok(reader) => {
                    let l = reader.layout.unwrap_or_default();
                    self.info = Some(Info { duration: reader.duration, width: l.width, height: l.height, video: reader.layout.is_some(), sound: reader.has_sound() });
                    self.kind = Kind::Read(reader);
                }
                Err(_) => self.broken = true,
            }
        }
    }

    fn take(&mut self, movie: Movie) {
        let mut info = Info { duration: movie.duration, ..Info::default() };
        for Track { format, samples, .. } in movie.tracks {
            let to = if format.codec == Codec::H264 { &mut self.video } else { &mut self.sound };
            // The first of each kind is the usual one.
            if to.is_some() || samples.is_empty() {
                continue;
            }
            if format.codec == Codec::H264 {
                (info.video, info.width, info.height) = (true, format.width, format.height);
            } else {
                info.sound = true;
            }
            let mut stream = Stream::new(0);
            stream.formats.push(format);
            stream.samples = samples.into_iter().map(|s| (s.decode, (0, s))).collect();
            stream.find_ranges();
            *to = Some(stream);
        }
        let end = [&self.video, &self.sound].into_iter().flatten().filter_map(|s| s.ranges.last()).map(|r| r.1).max();
        info.duration = info.duration.or(end);
        self.info = Some(info);
    }

    // Pieces

    pub fn add_source(&mut self) -> usize {
        let Kind::Pieces(all) = &mut self.kind else { return 0 };
        all.push(Some(Source { window: (0, i64::MAX), ..Source::default() }));
        all.len() - 1
    }

    pub fn remove_source(&mut self, number: usize) {
        let Kind::Pieces(all) = &mut self.kind else { return };
        if let Some(source) = all.get_mut(number) {
            *source = None;
        }
        for stream in [&mut self.video, &mut self.sound] {
            if stream.as_ref().is_some_and(|s| s.owner == number) {
                *stream = None;
            }
        }
    }

    pub fn reset_source(&mut self, number: usize) {
        if let Kind::Pieces(all) = &mut self.kind
            && let Some(Some(source)) = all.get_mut(number)
        {
            source.pieces.drop_rest();
        }
    }

    pub fn set_window(&mut self, number: usize, offset: i64, from: i64, to: i64) {
        if let Kind::Pieces(all) = &mut self.kind
            && let Some(Some(source)) = all.get_mut(number)
        {
            (source.offset, source.window) = (offset, (from, to));
        }
    }

    /// Takes in what a page has loaded. Says whether that made sense.
    pub fn append(&mut self, number: usize, bytes: &[u8]) -> bool {
        let Kind::Pieces(all) = &mut self.kind else { return false };
        let Some(Some(source)) = all.get_mut(number) else { return false };
        let Some(found) = source.pieces.add(bytes) else { return false };
        let (offset, window, movie) = (source.offset, source.window, source.pieces.movie.clone());
        for piece in found {
            match piece {
                Piece::Movie(movie) => {
                    let mut info = self.info.unwrap_or_default();
                    info.duration = info.duration.or(movie.duration);
                    for t in &movie.tracks {
                        let video = t.format.codec == Codec::H264;
                        let to = if video { &mut self.video } else { &mut self.sound };
                        if to.as_ref().is_some_and(|s| s.owner != number) {
                            continue;
                        }
                        if video {
                            if !info.video {
                                (info.width, info.height) = (t.format.width, t.format.height);
                            }
                            info.video = true;
                        } else {
                            info.sound = true;
                        }
                        let place = self.place;
                        to.get_or_insert_with(|| Stream { seeking: Some(place), from: place, ..Stream::new(number) }).format(&t.format);
                    }
                    self.info = Some(info);
                }
                Piece::Samples(id, samples) => {
                    let Some(track) = movie.as_ref().and_then(|m| m.tracks.iter().find(|t| t.id == id)) else { continue };
                    let to = if track.format.codec == Codec::H264 { &mut self.video } else { &mut self.sound };
                    let Some(stream) = to.as_mut().filter(|s| s.owner == number) else { continue };
                    let format = stream.format(&track.format);
                    let moved = samples.into_iter().map(|s| Sample { decode: s.decode + offset, show: s.show + offset, ..s });
                    let new: Vec<Sample> = moved.filter(|s| s.show + HOLE >= window.0 && s.show + s.length <= window.1.saturating_add(HOLE)).collect();
                    let (Some(first), Some(last)) = (new.first(), new.last()) else { continue };
                    // They take the place of what was there.
                    cut(stream, first.decode, last.decode + last.length.max(1));
                    stream.samples.extend(new.into_iter().map(|s| (s.decode, (format, s))));
                    stream.find_ranges();
                }
            }
        }
        self.make_room();
        true
    }

    fn make_room(&mut self) {
        let place = self.place;
        let size = |s: &Stream| s.samples.values().map(|(_, s)| if let Data::Here(_, _, n) = s.data { n } else { 0 }).sum::<usize>();
        for stream in [&mut self.video, &mut self.sound].into_iter().flatten() {
            if size(stream) > PIECES {
                cut(stream, i64::MIN, place - 20 * SECOND);
                if size(stream) > PIECES * 2 {
                    cut(stream, place + 120 * SECOND, i64::MAX);
                }
                stream.find_ranges();
            }
        }
    }

    pub fn remove(&mut self, number: usize, from: i64, to: i64) {
        for stream in [&mut self.video, &mut self.sound].into_iter().flatten().filter(|s| s.owner == number) {
            cut(stream, from, to);
            stream.find_ranges();
        }
    }

    /// What is there of one source, or of all of it.
    pub fn buffered(&self, number: Option<usize>) -> Vec<(i64, i64)> {
        match &self.kind {
            Kind::Pieces(_) => {
                let mut all = [&self.video, &self.sound].into_iter().flatten().filter(|s| number.is_none_or(|n| s.owner == n)).map(|s| s.ranges.clone());
                let first = all.next().unwrap_or_default();
                all.fold(first, |a, b| shared(&a, &b))
            }
            Kind::File => {
                let there = |s: &Stream| {
                    let mut times: Vec<_> = s.samples.values().filter(|(_, s)| if let Data::At(at, size) = s.data { self.parts.has(at, size as u64) } else { true }).map(|(_, s)| (s.show, s.show + s.length)).collect();
                    times.sort_unstable();
                    joined(times)
                };
                match (&self.video, &self.sound) {
                    (Some(a), Some(b)) => shared(&there(a), &there(b)),
                    (Some(a), None) | (None, Some(a)) => there(a),
                    _ => Vec::new(),
                }
            }
            Kind::Read(reader) => vec![(0, reader.duration.unwrap_or(0))],
            _ => Vec::new(),
        }
    }

    /// Whether [`Self::buffered`] may be another one than the last time this was asked.
    pub fn has_changed(&mut self) -> bool {
        std::mem::take(&mut self.parts.changed)
    }

    pub fn is_file(&self) -> bool {
        !matches!(self.kind, Kind::Pieces(_))
    }

    // Taking out

    pub fn place(&mut self, at: i64) {
        self.place = at;
    }

    pub fn seek(&mut self, to: i64) {
        self.place = to;
        if let Kind::Read(reader) = &mut self.kind {
            reader.seek(to);
        }
        [&mut self.video, &mut self.sound].into_iter().flatten().for_each(|s| s.seek(to));
    }

    /// Only the sound begins again. Says whether that is possible.
    pub fn seek_sound(&mut self, to: i64) -> bool {
        match (&self.kind, &mut self.sound) {
            (Kind::Read(_), _) => false,
            (_, sound) => {
                sound.iter_mut().for_each(|s| s.seek(to));
                true
            }
        }
    }

    pub fn frame(&mut self) -> Got<Frame> {
        if let Kind::Read(reader) = &mut self.kind {
            return if reader.layout.is_some() { reader.frame() } else { Got::End };
        }
        let Some(stream) = &mut self.video else { return Got::End };
        match stream.pull(Some(&mut self.parts), self.ended) {
            Got::It(Decoded::Frame(f)) => Got::It(f),
            Got::It(_) | Got::End => Got::End,
            Got::Later => Got::Later,
            Got::Broken => Got::Broken,
        }
    }

    pub fn sound(&mut self) -> Got<Sound> {
        if let Kind::Read(reader) = &mut self.kind {
            return if reader.has_sound() { reader.sound() } else { Got::End };
        }
        let Some(stream) = &mut self.sound else { return Got::End };
        match stream.pull(Some(&mut self.parts), self.ended) {
            Got::It(Decoded::Sound(s)) => Got::It(s),
            Got::It(_) | Got::End => Got::End,
            Got::Later => Got::Later,
            Got::Broken => Got::Broken,
        }
    }
}

/// Takes samples away, and those after them that can't be shown without.
fn cut(stream: &mut Stream, from: i64, to: i64) {
    if from >= to {
        return;
    }
    let after = stream.samples.range(to..).take_while(|(_, (_, s))| !s.key).map(|(&k, _)| k).last();
    let gone: Vec<i64> = stream.samples.range(from..to).map(|(&k, _)| k).collect();
    if gone.is_empty() {
        return;
    }
    gone.iter().for_each(|k| { stream.samples.remove(k); });
    if let Some(last) = after {
        let rest: Vec<i64> = stream.samples.range(to..=last).map(|(&k, _)| k).collect();
        rest.iter().for_each(|k| { stream.samples.remove(k); });
    }
}
