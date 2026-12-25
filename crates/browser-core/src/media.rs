//! What a page says it is playing. The page could answer anything, so only plain, sensible values are kept.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    pub paused: bool,
    #[serde(default)]
    pub at: f64,
    /// Zero for something live, which has no end.
    #[serde(default)]
    pub length: f64,
    #[serde(default = "full")]
    pub volume: f64,
    /// It can float above other windows.
    #[serde(default)]
    pub picture: bool,
}

fn full() -> f64 {
    1.0
}

impl Media {
    pub fn parse(answer: &str) -> Option<Self> {
        let mut m: Self = serde_json::from_str(answer).ok()?;
        for text in [&mut m.title, &mut m.artist] {
            *text = text.chars().filter(|c| !c.is_control()).take(200).collect();
            if text.len() > 200 {
                *text = text.chars().take(50).collect();
            }
        }
        m.length = m.length.clamp(0.0, 1e7);
        m.at = m.at.clamp(0.0, if m.length > 0.0 { m.length } else { 1e7 });
        m.volume = m.volume.clamp(0.0, 1.0);
        Some(m)
    }
}
