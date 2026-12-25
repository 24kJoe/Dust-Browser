//! When an open menu should go away, whatever Windows says about the keyboard.

/// How far beside the menu still counts as inside, and how long the mouse may be away.
const NEAR: i32 = 40;
const AWAY_MS: u64 = 800;

pub struct Watch {
    /// What is typed into waits for a press; a plain list also goes when the mouse has left it.
    leaves: bool,
    entered: bool,
    away_since: Option<u64>,
    held: bool,
}

impl Watch {
    pub fn new(leaves: bool) -> Self {
        // The press that opened it may still be held.
        Self { leaves, entered: false, away_since: None, held: true }
    }

    /// `distance` is how far the mouse is outside the menu. Says whether the menu should close.
    pub fn step(&mut self, now_ms: u64, distance: i32, pressed: bool, ours_in_front: bool) -> bool {
        let new_press = pressed && !self.held;
        self.held = pressed;
        if distance <= NEAR {
            self.entered |= distance <= 0;
            self.away_since = None;
        } else if self.entered && !pressed {
            self.away_since.get_or_insert(now_ms);
        }
        !ours_in_front || new_press && distance > 0 || self.leaves && self.away_since.is_some_and(|since| now_ms - since >= AWAY_MS)
    }
}
