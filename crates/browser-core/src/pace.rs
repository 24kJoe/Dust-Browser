//! How much Dust moves on this computer. It begins with a guess from the parts of the computer, and then goes by what was seen:
//! how many of its own short animations came out smooth.

use serde::{Deserialize, Serialize};

/// The older the computer, the later in this list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    #[default]
    Full,
    /// Things fade, but nothing moves.
    Less,
    /// Everything changes at once, on plain surfaces.
    Bare,
}

/// So many rough animations more than smooth ones mean that the computer can't keep up.
const ROUGH: u8 = 5;
/// So many smooth ones in a row mean that it could do more.
const SMOOTH: u8 = 20;
/// What was too much is not tried again for a week. A computer that was only busy gets another chance then.
const AGAIN_AFTER: u64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pace {
    seen: Option<Motion>,
    /// When it last turned out to be too much, in seconds since 1970.
    slowed: u64,
    #[serde(skip)]
    rough: u8,
    #[serde(skip)]
    smooth: u8,
}

impl Pace {
    /// What fits, where `guess` is what the parts of the computer say.
    pub fn motion(&self, guess: Motion, now: u64) -> Motion {
        match self.seen {
            Some(seen) if seen < guess || !self.may_try(now) => seen,
            _ => guess,
        }
    }

    /// Hears how one animation came out. True when another motion fits from now on.
    pub fn hear(&mut self, smooth: bool, guess: Motion, now: u64) -> bool {
        let motion = self.motion(guess, now);
        if smooth {
            (self.smooth, self.rough) = (self.smooth.saturating_add(1), self.rough.saturating_sub(1));
        } else {
            (self.smooth, self.rough) = (0, self.rough.saturating_add(1));
        }
        let next = match motion {
            Motion::Full if self.rough >= ROUGH => Motion::Less,
            Motion::Less if self.rough >= ROUGH => Motion::Bare,
            // Bare has nothing to be measured by, so it ends only by the guess, after the week.
            Motion::Less if self.smooth >= SMOOTH && self.may_try(now) => Motion::Full,
            _ => return false,
        };
        if next > motion {
            self.slowed = now;
        }
        (self.seen, self.rough, self.smooth) = (Some(next), 0, 0);
        true
    }

    /// A clock that was set back must not keep Dust slow for years.
    fn may_try(&self, now: u64) -> bool {
        now < self.slowed || now - self.slowed >= AGAIN_AFTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn hear(pace: &mut Pace, smooth: bool, times: usize, guess: Motion, now: u64) -> usize {
        (0..times).filter(|_| pace.hear(smooth, guess, now)).count()
    }

    #[test]
    fn a_computer_that_cannot_keep_up_moves_less_and_then_not_at_all() {
        let mut pace = Pace::default();
        assert_eq!(hear(&mut pace, false, 4, Motion::Full, NOW), 0, "one bad moment says nothing");
        assert_eq!(hear(&mut pace, true, 4, Motion::Full, NOW), 0);
        assert_eq!(hear(&mut pace, false, 5, Motion::Full, NOW), 1);
        assert_eq!(pace.motion(Motion::Full, NOW), Motion::Less);
        assert_eq!(hear(&mut pace, false, 5, Motion::Full, NOW), 1);
        assert_eq!(pace.motion(Motion::Full, NOW), Motion::Bare);
        assert_eq!(hear(&mut pace, false, 300, Motion::Full, NOW), 0, "there is nothing below");
    }

    #[test]
    fn a_laptop_that_draws_well_gets_everything() {
        let mut pace = Pace::default();
        assert_eq!(hear(&mut pace, true, 19, Motion::Less, NOW), 0);
        assert!(pace.hear(true, Motion::Less, NOW));
        assert_eq!(pace.motion(Motion::Less, NOW), Motion::Full);
    }

    #[test]
    fn what_was_too_much_waits_a_week() {
        let mut pace = Pace::default();
        hear(&mut pace, false, 5, Motion::Full, NOW);
        assert_eq!(hear(&mut pace, true, 60, Motion::Full, NOW + 60), 0, "it doesn't swing between the two");
        assert_eq!(pace.motion(Motion::Full, NOW + AGAIN_AFTER - 1), Motion::Less);
        assert_eq!(pace.motion(Motion::Full, NOW + AGAIN_AFTER), Motion::Full);
        assert_eq!(pace.motion(Motion::Full, NOW - 9), Motion::Full, "a clock set back");
    }
}
