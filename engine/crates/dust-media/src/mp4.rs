//! Reads MP4: whole files, and the pieces that pages put together themselves.
//!
//! It is made of boxes, each with its size, a name of four letters and its content. `moov` says
//! what is in it; in files, it also says where every sample is. In pieces, `moof` does.

use std::collections::HashMap;
use std::sync::Arc;

/// Times are in ten millionths of a second, as Windows has them.
pub const SECOND: i64 = 10_000_000;
/// More samples than any film has.
const MOST: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    H264,
    Aac,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Format {
    pub codec: Codec,
    /// What the decoder has to know first: parameter sets with start codes, or the bytes that
    /// describe the sound.
    pub setup: Vec<u8>,
    /// How many bytes tell the length of each part of a picture.
    pub prefix: usize,
    pub width: u32,
    pub height: u32,
    pub rate: u32,
    pub channels: u32,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub id: u32,
    pub format: Format,
    scale: i64,
    /// What is taken off all times, in units of `scale`.
    shift: i64,
    /// What samples of pieces are like if nothing else is said: duration, size and flags.
    usual: (u32, u32, u32),
    pub samples: Vec<Sample>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Data {
    /// At this place of the file, and so long.
    At(u64, u32),
    /// A part of these bytes.
    Here(Arc<Vec<u8>>, usize, usize),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Sample {
    /// When it is decoded, and when it is shown.
    pub decode: i64,
    pub show: i64,
    pub length: i64,
    /// Nothing before it is needed.
    pub key: bool,
    pub data: Data,
}

/// What `moov` says.
#[derive(Clone, Debug, Default)]
pub struct Movie {
    pub tracks: Vec<Track>,
    pub duration: Option<i64>,
    /// The samples are not in here, but come in pieces.
    pub in_pieces: bool,
}

fn u16_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// The name of the box that begins here, how long its beginning is, and how long all of it. The
/// last one of a file may have no length.
pub fn head(b: &[u8]) -> Option<([u8; 4], usize, Option<u64>)> {
    let name = b.get(4..8)?.try_into().ok()?;
    Some(match u32_at(b, 0)? {
        0 => (name, 8, None),
        1 => (name, 16, Some(u64_at(b, 8)?.max(16))),
        n => (name, 8, Some(n.max(8) as u64)),
    })
}

/// The boxes in a box.
fn boxes(mut b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (name, start, length) = head(b)?;
        let end = length.map_or(b.len(), |l| l.min(b.len() as u64) as usize);
        let inside = b.get(start..end)?;
        b = &b[end..];
        Some((name, inside))
    })
}

fn find<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(b, |b, name| boxes(b).find(|(n, _)| n == *name).map(|(_, b)| b))
}

/// Those with numbers of 32 or 64 bits: where they begin, by the version.
fn wide(b: &[u8]) -> bool {
    b.first() == Some(&1)
}

fn ticks(value: i64, scale: i64) -> i64 {
    (value as i128 * SECOND as i128 / scale.max(1) as i128) as i64
}

impl Movie {
    /// `b` is what is inside of `moov`.
    pub fn read(b: &[u8]) -> Option<Self> {
        let header = find(b, &[b"mvhd"])?;
        let (scale, length) = if wide(header) { (u32_at(header, 20)?, u64_at(header, 24)?) } else { (u32_at(header, 12)?, u32_at(header, 16)? as u64) };
        let mut movie = Movie { in_pieces: find(b, &[b"mvex"]).is_some(), ..Movie::default() };
        let long = |v: u64| v == 0 || v == u32::MAX as u64 || v == u64::MAX;
        movie.duration = Some(length).filter(|&l| !long(l)).map(|l| ticks(l as i64, scale as i64));
        if movie.duration.is_none()
            && let Some(whole) = find(b, &[b"mvex", b"mehd"])
        {
            let l = if wide(whole) { u64_at(whole, 4)? } else { u32_at(whole, 4)? as u64 };
            movie.duration = Some(l).filter(|&l| !long(l)).map(|l| ticks(l as i64, scale as i64));
        }
        for (_, inside) in boxes(b).filter(|(n, _)| n == b"trak") {
            let Some(mut track) = Track::read(inside, scale as i64) else { continue };
            for (_, usual) in find(b, &[b"mvex"]).into_iter().flat_map(boxes).filter(|(n, _)| n == b"trex") {
                if u32_at(usual, 4) == Some(track.id) {
                    track.usual = (u32_at(usual, 12)?, u32_at(usual, 16)?, u32_at(usual, 20)?);
                }
            }
            movie.tracks.push(track);
        }
        Some(movie)
    }
}

impl Track {
    fn read(b: &[u8], movie_scale: i64) -> Option<Self> {
        let header = find(b, &[b"tkhd"])?;
        let id = u32_at(header, if wide(header) { 20 } else { 12 })?;
        let media = find(b, &[b"mdia"])?;
        let times = find(media, &[b"mdhd"])?;
        let scale = u32_at(times, if wide(times) { 20 } else { 12 })?.max(1) as i64;
        let table = find(media, &[b"minf", b"stbl"])?;
        let format = boxes(find(table, &[b"stsd"])?.get(8..)?).find_map(|(name, b)| Format::read(&name, b))?;
        // Where it begins: some start with samples that are only there for the decoder.
        let mut shift = 0;
        if let Some(edits) = find(b, &[b"edts", b"elst"]) {
            let (size, mut at) = (if wide(edits) { 20 } else { 12 }, 8);
            let mut empty = 0;
            for _ in 0..u32_at(edits, 4)?.min(16) {
                let (length, start) = if wide(edits) { (u64_at(edits, at)? as i64, u64_at(edits, at + 8)? as i64) } else { (u32_at(edits, at)? as i64, u32_at(edits, at + 4)? as i32 as i64) };
                at += size;
                if start >= 0 {
                    shift = start - empty;
                    break;
                }
                empty += (length as i128 * scale as i128 / movie_scale.max(1) as i128) as i64;
            }
        }
        let mut track = Self { id, format, scale, shift, usual: (0, 0, 0), samples: Vec::new() };
        track.read_table(table);
        Some(track)
    }

    fn sample(&self, decode: i64, later: i64, length: u32, key: bool, data: Data) -> Sample {
        let at = |v: i64| ticks(v - self.shift, self.scale);
        Sample { decode: at(decode), show: at(decode.saturating_add(later)), length: ticks(length as i64, self.scale), key, data }
    }

    /// Where every sample of a file is.
    fn read_table(&mut self, table: &[u8]) -> Option<()> {
        let part = |name: &[u8; 4]| find(table, &[name]);
        let sizes = part(b"stsz")?;
        let (same, count) = (u32_at(sizes, 4)?, u32_at(sizes, 8)? as usize);
        let count = count.min(MOST);
        let size = |i: usize| if same > 0 { Some(same) } else { u32_at(sizes, 12 + i * 4) };
        let (short, long) = (part(b"stco"), part(b"co64"));
        let chunk = |i: usize| match (short, long) {
            (Some(b), _) => u32_at(b, 8 + i * 4).map(u64::from),
            (_, Some(b)) => u64_at(b, 8 + i * 8),
            _ => None,
        };
        let chunks = u32_at(short.or(long)?, 4)? as usize;
        let keys = part(b"stss").map(|b| (0..u32_at(b, 4).unwrap_or(0) as usize).map_while(|i| u32_at(b, 8 + i * 4)).collect::<Vec<_>>());
        // Both are lists of how many samples are alike.
        let mut lengths = Runs::new(part(b"stts")?);
        let mut later = part(b"ctts").map(Runs::new);
        let per_chunk = part(b"stsc")?;
        let mut run = 0;
        let (mut at, mut time) = (0usize, 0i64);
        let mut key_at = 0;
        'all: for c in 0..chunks {
            while u32_at(per_chunk, 8 + (run + 1) * 12).is_some_and(|first| first as usize <= c + 1) && run + 1 < u32_at(per_chunk, 4)? as usize {
                run += 1;
            }
            let mut place = chunk(c)?;
            for _ in 0..u32_at(per_chunk, 8 + run * 12 + 4)? {
                if at >= count {
                    break 'all;
                }
                let size = size(at)?;
                let length = lengths.next().unwrap_or(0);
                let later = later.as_mut().and_then(|l| l.next()).unwrap_or(0) as i32 as i64;
                let key = match &keys {
                    None => true,
                    Some(keys) => {
                        while keys.get(key_at).is_some_and(|k| (*k as usize) < at + 1) {
                            key_at += 1;
                        }
                        keys.get(key_at) == Some(&(at as u32 + 1))
                    }
                };
                let sample = self.sample(time, later, length, key, Data::At(place, size));
                self.samples.push(sample);
                place = place.checked_add(size as u64)?;
                time += length as i64;
                at += 1;
            }
        }
        Some(())
    }
}

struct Runs<'a> {
    list: &'a [u8],
    at: usize,
    left: u32,
}

impl<'a> Runs<'a> {
    fn new(list: &'a [u8]) -> Self {
        Self { list, at: 0, left: u32_at(list, 8).unwrap_or(0) }
    }

    fn next(&mut self) -> Option<u32> {
        while self.left == 0 {
            self.at += 1;
            self.left = u32_at(self.list, 8 + self.at * 8)?;
        }
        self.left -= 1;
        u32_at(self.list, 12 + self.at * 8)
    }
}

impl Format {
    fn read(name: &[u8; 4], b: &[u8]) -> Option<Self> {
        match name {
            b"avc1" | b"avc3" => {
                let setup = find(b.get(78..)?, &[b"avcC"])?;
                let mut sets = Vec::new();
                let mut at = 5;
                for mask in [31, 255] {
                    let count = setup.get(at)? & mask;
                    at += 1;
                    for _ in 0..count {
                        let size = u16_at(setup, at)? as usize;
                        sets.extend([0, 0, 0, 1]);
                        sets.extend(setup.get(at + 2..at + 2 + size)?);
                        at += 2 + size;
                    }
                }
                Some(Self { codec: Codec::H264, setup: sets, prefix: (setup.get(4)? & 3) as usize + 1, width: u16_at(b, 24)?, height: u16_at(b, 26)?, rate: 0, channels: 0 })
            }
            b"mp4a" => {
                // Those of QuickTime have more in front.
                let skip = match u16_at(b, 8)? {
                    1 => 28 + 16,
                    2 => 28 + 36,
                    _ => 28,
                };
                let inside = b.get(skip..)?;
                let describes = find(inside, &[b"esds"]).or_else(|| find(inside, &[b"wave", b"esds"]))?;
                let setup = description(describes.get(4..)?)?;
                let (rate, channels) = sound_of(&setup)?;
                Some(Self { codec: Codec::Aac, setup, prefix: 0, width: 0, height: 0, rate, channels: if channels > 0 { channels } else { u16_at(b, 16)? } })
            }
            _ => None,
        }
    }
}

/// Finds what describes AAC in a list of descriptors, each with a number and a length.
fn description(mut b: &[u8]) -> Option<Vec<u8>> {
    loop {
        let tag = *b.first()?;
        let (mut size, mut at) = (0usize, 1);
        loop {
            let byte = *b.get(at)?;
            at += 1;
            size = size << 7 | (byte & 127) as usize;
            if byte < 128 || at > 5 {
                break;
            }
        }
        b = b.get(at..)?;
        match tag {
            3 => {
                let flags = *b.get(2)?;
                let mut skip = 3;
                if flags & 128 > 0 { skip += 2 }
                if flags & 64 > 0 { skip += 1 + *b.get(skip)? as usize }
                if flags & 32 > 0 { skip += 2 }
                b = b.get(skip..)?;
            }
            4 => {
                // Only AAC, and not MP3, which can come the same way.
                if !matches!(*b.first()?, 0x40 | 0x66 | 0x67 | 0x68) {
                    return None;
                }
                b = b.get(13..)?;
            }
            5 => return b.get(..size).map(<[u8]>::to_vec),
            _ => b = b.get(size..)?,
        }
    }
}

/// How many samples a second, and how many channels.
fn sound_of(setup: &[u8]) -> Option<(u32, u32)> {
    const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
    let bits = setup.iter().take(8).fold(0u64, |all, &b| all << 8 | b as u64) << (8 * (8 - setup.len().min(8)));
    let take = |at: u32, count: u32| (bits << at >> (64 - count)) as u32;
    let mut at = if take(0, 5) == 31 { 11 } else { 5 };
    let index = take(at, 4);
    at += 4;
    let rate = if index == 15 { at += 24; take(at - 24, 24) } else { *RATES.get(index as usize)? };
    let channels = match take(at, 4) {
        7 => 8,
        n => n,
    };
    Some((rate, channels)).filter(|s| s.0 >= 4000 && s.0 <= 192_000)
}

/// Takes in pieces as they come, cut anywhere.
#[derive(Default)]
pub struct Pieces {
    waiting: Vec<u8>,
    pub movie: Option<Movie>,
    /// The last `moof`, for the samples that follow.
    head: Option<Vec<u8>>,
    /// Where the head was, counted from the beginning of the file.
    head_at: u64,
    /// How much of the file was taken in already.
    passed: u64,
    /// Where each track goes on if a piece does not say when it begins.
    next: HashMap<u32, i64>,
}

/// What a file or a piece of it is made of.
const KNOWN: [&[u8; 4]; 18] = [
    b"ftyp", b"styp", b"moov", b"moof", b"mdat", b"free", b"skip", b"wide", b"sidx", b"ssix", b"emsg", b"prft", b"pdin", b"uuid", b"mfra", b"meta", b"udta", b"bloc",
];

pub enum Piece {
    Movie(Movie),
    /// Of the track with this number.
    Samples(u32, Vec<Sample>),
}

impl Pieces {
    /// Forgets what has only come in part.
    pub fn drop_rest(&mut self) {
        self.waiting.clear();
        self.head = None;
    }

    /// None if this is no MP4.
    pub fn add(&mut self, bytes: &[u8]) -> Option<Vec<Piece>> {
        self.waiting.extend_from_slice(bytes);
        let all = std::mem::take(&mut self.waiting);
        let (mut at, mut out) = (0, Vec::new());
        while let Some((name, start, length)) = head(&all[at..]) {
            if !KNOWN.contains(&&name) {
                return None;
            }
            let length = length? as usize;
            let Some(inside) = at.checked_add(length).and_then(|end| all.get(at + start..end)) else { break };
            match &name {
                // A file begins.
                b"ftyp" => self.passed = (at as u64).wrapping_neg(),
                b"moov" => {
                    self.next.clear();
                    let movie = Movie::read(inside).filter(|m| !m.tracks.is_empty())?;
                    self.movie = Some(movie.clone());
                    out.push(Piece::Movie(movie));
                }
                b"moof" => {
                    self.head = Some(all[at..at + length].to_vec());
                    self.head_at = self.passed.wrapping_add(at as u64);
                }
                b"mdat" => {
                    if let (Some(movie), Some(head)) = (&self.movie, self.head.take()) {
                        let (_, skip, _) = crate::mp4::head(&head)?;
                        let data = Arc::new(inside.to_vec());
                        // Places are counted from where the head began.
                        let before = head.len() + start;
                        for (_, part) in boxes(&head[skip..]).filter(|(n, _)| n == b"traf") {
                            if let Some((id, samples)) = read_fragment(part, movie, &data, before, self.head_at, &mut self.next) {
                                out.push(Piece::Samples(id, samples));
                            }
                        }
                    }
                }
                _ => {}
            }
            at += length;
        }
        self.passed = self.passed.wrapping_add(at as u64);
        self.waiting = all[at..].to_vec();
        Some(out)
    }
}

fn read_fragment(b: &[u8], movie: &Movie, data: &Arc<Vec<u8>>, before: usize, head_at: u64, next: &mut HashMap<u32, i64>) -> Option<(u32, Vec<Sample>)> {
    let header = find(b, &[b"tfhd"])?;
    let (flags, id) = (u32_at(header, 0)? & 0xff_ffff, u32_at(header, 4)?);
    let track = movie.tracks.iter().find(|t| t.id == id)?;
    // Places are counted from the head, unless it says where in the file.
    let base = if flags & 1 > 0 { u64_at(header, 8)?.wrapping_sub(head_at) as i64 } else { 0 };
    let mut at = 8;
    let mut take = |mask: u32, size: usize, usual: u32| {
        if flags & mask == 0 {
            return Some(usual);
        }
        at += size;
        u32_at(header, at - 4)
    };
    take(1, 8, 0)?;
    take(2, 4, 0)?;
    let usual = (take(8, 4, track.usual.0)?, take(16, 4, track.usual.1)?, take(32, 4, track.usual.2)?);
    let mut time = find(b, &[b"tfdt"]).and_then(|t| if wide(t) { u64_at(t, 4).map(|t| t as i64) } else { u32_at(t, 4).map(i64::from) }).unwrap_or_else(|| next.get(&id).copied().unwrap_or(0));
    let mut samples = Vec::new();
    let mut place = 0usize;
    for (_, run) in boxes(b).filter(|(n, _)| n == b"trun") {
        let (version, flags, count) = (run.first()?, u32_at(run, 0)? & 0xff_ffff, u32_at(run, 4)?);
        let mut at = 8;
        let mut take = |mask: u32| {
            if flags & mask == 0 {
                return None;
            }
            at += 4;
            u32_at(run, at - 4)
        };
        if let Some(from) = take(1) {
            place = base.checked_add(from as i32 as i64 - before as i64)?.try_into().ok()?;
        }
        let first = take(4);
        for i in 0..count.min(MOST as u32) {
            let length = if flags & 0x100 > 0 { take(0x100)? } else { usual.0 };
            let size = if flags & 0x200 > 0 { take(0x200)? } else { usual.1 };
            let about = if flags & 0x400 > 0 { take(0x400)? } else { first.filter(|_| i == 0).unwrap_or(usual.2) };
            let later = if flags & 0x800 > 0 { take(0x800)? } else { 0 };
            let later = if *version == 0 { later as i64 } else { later as i32 as i64 };
            let end = place.checked_add(size as usize).filter(|&e| e <= data.len())?;
            // Every part of sound can begin; pictures say if they need others.
            let key = track.format.codec == Codec::Aac || about & 0x1_0000 == 0;
            samples.push(track.sample(time, later, length, key, Data::Here(data.clone(), place, size as usize)));
            time += length as i64;
            place = end;
        }
    }
    next.insert(id, time);
    Some((id, samples))
}
