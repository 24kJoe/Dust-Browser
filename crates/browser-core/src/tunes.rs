//! The sounds a notification can have. They are worked out here from a few tones, so none of them has to come along as a file.

use std::f32::consts::TAU;

/// Besides these there are `WINDOWS`, `SILENT`, and for a site nothing at all: the one for every site.
pub const TUNES: [&str; 12] = ["Drop", "Chime", "Bell", "Marimba", "Bubble", "Harp", "Glass", "Knock", "Bird", "Pulse", "Echo", "Sunrise"];
/// What the person chose in Windows for notifications.
pub const WINDOWS: &str = "Windows";
pub const SILENT: &str = "None";
const RATE: u32 = 44_100;

/// The known name of a sound, or none for one that there isn't.
pub fn known(name: &str) -> Option<&'static str> {
    [WINDOWS, SILENT].into_iter().chain(TUNES).find(|t| *t == name)
}

/// What is heard: the site's own sound, or the one for every site. None means silence.
pub fn chosen(on: bool, usual: &str, own: &str) -> Option<&'static str> {
    if !on {
        return None;
    }
    known(own).or_else(|| known(usual)).or(Some(WINDOWS)).filter(|t| *t != SILENT)
}

/// One tone: when it begins, its height at the start and at the end, how long until it has faded, and how loud.
struct Tone(f32, f32, f32, f32, f32);

/// The overtones that make a tone sound like something: how many times as high, how loud, and how much sooner gone.
type Body = &'static [(f32, f32, f32)];
const SOFT: Body = &[(1.0, 1.0, 1.0), (2.0, 0.12, 1.6)];
const METAL: Body = &[(1.0, 1.0, 1.0), (2.76, 0.42, 1.7), (5.4, 0.2, 2.8), (8.93, 0.08, 4.5)];
const WOOD: Body = &[(1.0, 1.0, 1.0), (3.93, 0.32, 3.5), (9.2, 0.1, 7.0)];
const STRING: Body = &[(1.0, 1.0, 1.0), (2.0, 0.5, 1.5), (3.0, 0.28, 2.1), (4.0, 0.16, 2.8), (5.0, 0.09, 3.6)];

fn score(name: &str) -> Option<(Body, Vec<Tone>)> {
    let row = |notes: &[f32], step: f32, long: f32| notes.iter().enumerate().map(|(i, f)| Tone(i as f32 * step, *f, *f, long, 0.8)).collect::<Vec<_>>();
    Some(match name {
        "Drop" => (SOFT, vec![Tone(0.0, 1250.0, 620.0, 0.22, 1.0), Tone(0.11, 1700.0, 930.0, 0.3, 0.6)]),
        "Chime" => (METAL, row(&[783.99, 1174.66], 0.16, 0.9)),
        "Bell" => (METAL, vec![Tone(0.0, 659.25, 659.25, 1.6, 1.0)]),
        "Marimba" => (WOOD, row(&[523.25, 659.25, 783.99], 0.11, 0.42)),
        "Bubble" => (SOFT, vec![Tone(0.0, 360.0, 820.0, 0.12, 1.0), Tone(0.12, 480.0, 1180.0, 0.14, 0.9)]),
        "Harp" => (STRING, row(&[392.0, 493.88, 587.33, 783.99, 987.77], 0.07, 0.85)),
        "Glass" => (METAL, vec![Tone(0.0, 2093.0, 2093.0, 0.8, 0.7), Tone(0.09, 2637.0, 2637.0, 0.9, 0.5)]),
        "Knock" => (WOOD, vec![Tone(0.0, 210.0, 170.0, 0.13, 1.0), Tone(0.16, 210.0, 170.0, 0.15, 1.0)]),
        "Bird" => (SOFT, vec![Tone(0.0, 2100.0, 3000.0, 0.1, 0.7), Tone(0.13, 2500.0, 3300.0, 0.09, 0.7), Tone(0.25, 3100.0, 2300.0, 0.16, 0.6)]),
        "Pulse" => (SOFT, vec![Tone(0.0, 440.0, 440.0, 0.16, 0.9), Tone(0.17, 440.0, 440.0, 0.16, 0.9), Tone(0.34, 659.25, 659.25, 0.36, 1.0)]),
        "Echo" => (SOFT, vec![Tone(0.0, 880.0, 880.0, 0.35, 1.0), Tone(0.22, 880.0, 880.0, 0.35, 0.5), Tone(0.44, 880.0, 880.0, 0.35, 0.25), Tone(0.66, 880.0, 880.0, 0.35, 0.12)]),
        "Sunrise" => (STRING, row(&[261.63, 329.63, 392.0, 523.25], 0.13, 1.1)),
        _ => return None,
    })
}

/// A whole sound file for one of `TUNES`, as Windows can play it from memory.
pub fn wave(name: &str) -> Option<Vec<u8>> {
    let (body, tones) = score(name)?;
    let long = tones.iter().map(|t| t.0 + t.3).fold(0.0, f32::max);
    let mut sound = vec![0f32; (long * RATE as f32) as usize];
    for Tone(at, from, to, long, loud) in tones {
        for (times, share, sooner) in body {
            let (mut turn, first) = (0f32, (at * RATE as f32) as usize);
            for (i, sample) in sound.iter_mut().skip(first).take((long * RATE as f32) as usize).enumerate() {
                let (seconds, done) = (i as f32 / RATE as f32, i as f32 / (long * RATE as f32));
                turn = (turn + (from + (to - from) * done) * times / RATE as f32).fract();
                // It comes in within 4 ms and ends at nothing, so that neither end clicks.
                let shape = (seconds / 0.004).min(1.0) * (-5.0 * done * sooner).exp() * (1.0 - done);
                *sample += (turn * TAU).sin() * share * shape * loud;
            }
        }
    }
    // All of them equally loud, and none so loud that it frightens.
    let peak = sound.iter().fold(0.001f32, |m, s| m.max(s.abs()));
    let data: Vec<u8> = sound.iter().flat_map(|s| ((s / peak * 0.42 * f32::from(i16::MAX)) as i16).to_le_bytes()).collect();
    let mut file = Vec::with_capacity(44 + data.len());
    file.extend(b"RIFF");
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(2u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_a_short_file_that_is_neither_silent_nor_too_loud() {
        let mut seen = std::collections::HashSet::new();
        for name in TUNES {
            let file = wave(name).unwrap();
            assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize, file.len() - 8, "{name}");
            let samples: Vec<i16> = file[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let (seconds, peak) = (samples.len() as f32 / RATE as f32, samples.iter().map(|s| i32::from(*s).abs()).max().unwrap());
            assert!((0.1..2.0).contains(&seconds) && (12_000..15_000).contains(&peak), "{name}: {seconds} s, {peak}");
            assert!(samples[0].abs() < 200 && samples.last().unwrap().abs() < 200, "{name} clicks");
            assert!(seen.insert(file), "{name} is like another");
        }
        assert!(wave("Windows").is_none() && wave("x").is_none());
    }

    #[test]
    fn a_site_has_its_own_sound_or_the_usual_one() {
        assert_eq!(chosen(true, "", ""), Some("Windows"));
        assert_eq!(chosen(true, "Bell", ""), Some("Bell"));
        assert_eq!(chosen(true, "Bell", "Harp"), Some("Harp"));
        assert_eq!(chosen(true, "None", "Harp"), Some("Harp"));
        assert_eq!(chosen(true, "Bell", "None"), None);
        assert_eq!(chosen(false, "Bell", "Harp"), None);
        assert_eq!(chosen(true, "Bell", "../x"), Some("Bell"));
    }
}
