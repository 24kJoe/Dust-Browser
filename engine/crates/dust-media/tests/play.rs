//! Plays two short films: the same one as a file, and in pieces.

use std::time::{Duration, Instant};

use dust_media::*;

const FILE: &[u8] = include_bytes!("files/clip.mp4");
const PIECES: &[u8] = include_bytes!("files/pieces.mp4");

struct Test {
    player: Player,
    file: &'static [u8],
    happened: Vec<Happened>,
    picture: Option<Picture>,
    asked: usize,
}

impl Test {
    fn new(player: Player, file: &'static [u8]) -> Self {
        let mut test = Self { player, file, happened: Vec::new(), picture: None, asked: 0 };
        test.player.set_volume(0.0);
        test
    }

    /// Looks after it until something is true.
    #[track_caller]
    fn until(&mut self, what: &str, mut done: impl FnMut(&Test) -> bool) {
        let begun = Instant::now();
        while !done(self) {
            assert!(begun.elapsed() < Duration::from_secs(8), "{what} did not happen, but {:?} at {}", self.happened, self.player.place());
            let news = self.player.poll();
            self.happened.extend(news.happened);
            self.picture = news.picture.or(self.picture.take());
            for (from, to) in news.wants {
                let end = (to as usize + 1).min(self.file.len());
                self.asked += 1;
                self.player.loaded(from, to, Some(self.file[from as usize..end].to_vec()), Some(self.file.len() as u64));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[track_caller]
    fn happens(&mut self, what: Happened) {
        self.until(&format!("{what:?}"), |t| t.happened.contains(&what));
    }

    /// Below the bar.
    fn color(&self) -> &'static str {
        let p = self.picture.as_ref().unwrap();
        let at = (p.width * (p.height - 10) + 20) as usize * 4;
        match p.pixels[at..at + 3] {
            [b, g, r] if r > 200 && g < 60 && b < 60 => "red",
            [b, g, r] if b > 200 && g < 60 && r < 60 => "blue",
            _ => "another",
        }
    }
}

#[test]
fn plays_a_file() {
    let mut t = Test::new(Player::file(), FILE);
    t.happens(Happened::Ready(4));
    let Happened::Known(info) = t.happened[0] else { panic!("{:?}", t.happened) };
    assert!(info.video && info.sound && (info.width, info.height) == (160, 120));
    assert!((info.duration.unwrap() - 20_000_000).abs() < 1_000_000, "{info:?}");
    t.until("a picture", |t| t.picture.is_some());
    let picture = t.picture.as_ref().unwrap();
    assert_eq!((picture.width, picture.height, picture.pixels.len(), t.color()), (160, 120, 160 * 120 * 4, "red"));
    // It waits until it is told to play.
    assert_eq!(t.player.place(), 0.0);
    t.until("quiet", |_| true);
    let begun = Instant::now();
    t.player.play(true);
    t.until("the second half", |t| t.player.place() > 1.3);
    assert_eq!(t.color(), "blue");
    t.happens(Happened::Ended);
    let took = begun.elapsed().as_secs_f64();
    assert!(took > 1.7 && took < 3.5, "{took}");
    assert!((t.player.place() - 2.0).abs() < 0.1, "{}", t.player.place());
    let (shown, skipped) = t.player.counts();
    assert!(shown + skipped > 45 && shown > 25, "{shown} {skipped}");
}

#[test]
fn seeks_and_stops() {
    let mut t = Test::new(Player::file(), FILE);
    t.happens(Happened::Ready(4));
    t.player.seek(1.5);
    t.happens(Happened::Sought);
    t.until("blue", |t| t.color() == "blue");
    assert_eq!(t.player.place(), 1.5);
    t.player.seek(0.5);
    t.until("red", |t| t.color() == "red");
    t.player.play(true);
    t.until("some time", |t| t.player.place() > 0.7);
    t.player.play(false);
    let mut stopped = Instant::now();
    t.until("a stop", |_| stopped.elapsed() > Duration::from_millis(60));
    let place = t.player.place();
    stopped = Instant::now();
    t.until("a rest", |_| stopped.elapsed() > Duration::from_millis(100));
    assert_eq!(t.player.place(), place);
    assert!(t.player.poll().again.is_none());
    // Twice as fast
    t.player.seek(0.0);
    t.player.set_speed(2.0, true);
    t.player.play(true);
    let begun = Instant::now();
    t.happens(Happened::Ended);
    assert!(begun.elapsed().as_secs_f64() < 1.7, "{:?}", begun.elapsed());
}

#[test]
fn plays_pieces() {
    let mut t = Test::new(Player::pieces(), PIECES);
    let source = t.player.add_source();
    // Cut anywhere
    let (a, b) = PIECES.split_at(PIECES.len() / 3);
    t.player.append(source, a.to_vec());
    t.player.append(source, b.to_vec());
    t.until("both", |t| t.happened.iter().filter(|h| **h == Happened::Added(0, true)).count() == 2);
    t.happens(Happened::Ready(4));
    let ranges = t.player.buffered(Some(source));
    assert!(ranges.len() == 1 && ranges[0].0 < 0.1 && ranges[0].1 > 1.9, "{ranges:?}");
    t.player.remove(source, 1.0, f64::INFINITY);
    t.happens(Happened::Removed(0));
    let ranges = t.player.buffered(None);
    assert!(ranges.len() == 1 && (ranges[0].1 - 1.0).abs() < 0.15, "{ranges:?}");
    // It waits where something is missing, and goes on when that comes.
    t.player.play(true);
    t.until("a wait", |t| t.player.place() > 0.6 && t.happened.last() == Some(&Happened::Ready(2)));
    t.player.append(source, PIECES.to_vec());
    t.player.end(true);
    t.happens(Happened::Ended);
    assert_eq!(t.color(), "blue");
}

#[test]
fn pieces_can_be_moved() {
    let mut t = Test::new(Player::pieces(), PIECES);
    let source = t.player.add_source();
    t.player.set_window(source, 10.0, 0.0, f64::INFINITY);
    t.player.append(source, PIECES.to_vec());
    t.happens(Happened::Added(0, true));
    let ranges = t.player.buffered(None);
    assert!(ranges.len() == 1 && (ranges[0].0 - 10.0).abs() < 0.1, "{ranges:?}");
    t.player.set_duration(20.0);
    t.player.seek(11.5);
    t.until("blue", |t| t.picture.is_some() && t.color() == "blue");
    t.player.append(source, b"<!DOCTYPE html><p>No film".to_vec());
    t.happens(Happened::Added(0, false));
}

#[test]
fn what_is_no_film_fails() {
    let mut t = Test::new(Player::file(), b"<!DOCTYPE html><p>Not found</p>");
    t.until("a failure", |t| matches!(t.happened.last(), Some(Happened::Failed(_))));
    // Half a file, and one with its middle broken: whatever comes of it, it must end.
    for file in [&FILE[..FILE.len() / 2], b"\0\0\0\x18ftypmp42\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x10moov\0\0\0\x08trak"] {
        let mut t = Test::new(Player::file(), file);
        t.player.play(true);
        t.until("an end", |t| t.happened.iter().any(|h| matches!(h, Happened::Failed(_) | Happened::Ended)));
    }
}

#[test]
fn knows_what_it_can_play() {
    for (kind, file, pieces) in [
        ("video/mp4", "maybe", "maybe"),
        ("video/mp4; codecs=\"avc1.42E01E, mp4a.40.2\"", "probably", "probably"),
        ("video/mp4;codecs=\"av01.0.05M.08\"", "", ""),
        ("video/webm; codecs=\"vp9\"", "", ""),
        ("audio/mp4; codecs=\"mp4a.40.2\"", "probably", "probably"),
        ("audio/mpeg", "maybe", ""),
        ("text/html", "", ""),
        ("", "", ""),
    ] {
        assert_eq!((can_play(kind, false), can_play(kind, true)), (file, pieces), "{kind}");
    }
}

#[test]
fn it_only_ends_when_it_is_said_to() {
    let mut t = Test::new(Player::pieces(), PIECES);
    let source = t.player.add_source();
    t.player.append(source, PIECES.to_vec());
    t.player.play(true);
    t.until("some time", |t| t.player.place() > 0.3);
    // A page puts another one in its place.
    t.player.remove_source(source);
    let since = Instant::now();
    t.until("a while", |_| since.elapsed() > Duration::from_millis(900));
    assert!(!t.happened.contains(&Happened::Ended), "{:?}", t.happened);
}
