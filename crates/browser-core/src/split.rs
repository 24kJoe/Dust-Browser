//! Several tabs beside each other in one window.

use serde::{Deserialize, Serialize};

pub const MOST: usize = 4;
/// No part gets smaller than this share of the whole.
const LEAST: f64 = 0.12;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Split {
    /// The tabs in their order. In a session these are places in its list of addresses.
    pub tabs: Vec<usize>,
    /// One below the other, and not side by side.
    pub stacked: bool,
    pub shares: Vec<f64>,
}

impl Split {
    pub fn new(first: usize, second: usize) -> Self {
        Self { tabs: vec![first, second], stacked: false, shares: vec![0.5, 0.5] }
    }

    pub fn has(&self, tab: usize) -> bool {
        self.tabs.contains(&tab)
    }

    /// Makes the shares fit the tabs again. Without at least two tabs there is nothing to share.
    pub fn settle(&mut self, exists: impl Fn(usize) -> bool) -> bool {
        self.shares.resize(self.tabs.len(), 0.0);
        let mut kept: Vec<(usize, f64)> = Vec::new();
        for (tab, share) in self.tabs.drain(..).zip(self.shares.drain(..)) {
            if exists(tab) && !kept.iter().any(|(t, _)| *t == tab) && kept.len() < MOST {
                kept.push((tab, share));
            }
        }
        (self.tabs, self.shares) = kept.into_iter().unzip();
        self.share(self.shares.clone());
        self.tabs.len() > 1
    }

    /// Sets how much of the room each part has. Whatever comes in, all of them together are the whole.
    pub fn share(&mut self, wanted: Vec<f64>) {
        let n = self.tabs.len();
        if n == 0 {
            return;
        }
        let even = 1.0 / n as f64;
        let mut shares: Vec<f64> = (0..n).map(|i| wanted.get(i).copied().filter(|s| s.is_finite() && *s > 0.0).unwrap_or(even)).collect();
        let sum: f64 = shares.iter().sum();
        shares.iter_mut().for_each(|s| *s = (*s / sum).max(LEAST));
        // What the smallest ones were given is taken from those that have more.
        let over: f64 = shares.iter().sum::<f64>() - 1.0;
        let spare: f64 = shares.iter().map(|s| s - LEAST).sum();
        if over > 0.0 && spare > 0.0 {
            shares.iter_mut().for_each(|s| *s -= (*s - LEAST) / spare * over);
        }
        self.shares = shares;
    }

    /// Adds a tab before or after another one, with an even share for all.
    pub fn add(&mut self, tab: usize, beside: usize, before: bool) -> bool {
        if self.tabs.len() >= MOST || self.has(tab) {
            return false;
        }
        let at = self.tabs.iter().position(|t| *t == beside).map_or(self.tabs.len(), |i| i + usize::from(!before));
        self.tabs.insert(at, tab);
        self.shares.clear();
        self.share(Vec::new());
        true
    }

    /// Two tabs change places. The parts keep their sizes.
    pub fn swap(&mut self, tab: usize, to: usize) {
        if let Some(from) = self.tabs.iter().position(|t| *t == tab).filter(|_| to < self.tabs.len()) {
            self.tabs.swap(from, to);
        }
    }

    /// Where each part goes in this room, with a gap between them: left, top, right and bottom.
    pub fn places(&self, [left, top, right, bottom]: [i32; 4], gap: i32, from_right: bool) -> Vec<(usize, [i32; 4])> {
        let n = self.tabs.len() as i32;
        let whole = (if self.stacked { bottom - top } else { right - left } - gap * (n - 1)).max(0);
        let (mut used, mut found) = (0.0, Vec::new());
        for (i, (tab, share)) in self.tabs.iter().zip(&self.shares).enumerate() {
            let (from, until) = ((used * f64::from(whole)).round() as i32, ((used + share) * f64::from(whole)).round() as i32);
            used += share;
            let (from, until) = (from + gap * i as i32, until + gap * i as i32);
            found.push((*tab, match (self.stacked, from_right) {
                (true, _) => [left, top + from, right, top + until],
                (false, false) => [left + from, top, left + until, bottom],
                (false, true) => [right - until, top, right - from, bottom],
            }));
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_fill_the_room_without_touching() {
        let mut s = Split::new(7, 8);
        assert!(s.add(9, 7, false));
        assert_eq!(s.tabs, [7, 9, 8]);
        let places = s.places([0, 100, 1000, 700], 5, false);
        assert_eq!(places.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [7, 9, 8]);
        assert_eq!((places[0].1[0], places[2].1[2]), (0, 1000));
        assert!(places.windows(2).all(|w| w[1].1[0] - w[0].1[2] == 5));
        let arabic = s.places([0, 100, 1000, 700], 5, true);
        assert_eq!((arabic[0].1[2], arabic[2].1[0]), (1000, 0));
        s.stacked = true;
        assert_eq!(s.places([0, 100, 1000, 700], 5, true)[2].1[3], 700);
    }

    #[test]
    fn shares_are_always_the_whole_and_never_nothing() {
        let mut s = Split::new(1, 2);
        for wanted in [vec![0.99, 0.01], vec![f64::NAN, 1.0], vec![-4.0, 3.0], vec![], vec![0.0, 0.0], vec![1e300, 1e300, 5.0]] {
            s.share(wanted);
            assert!((s.shares.iter().sum::<f64>() - 1.0).abs() < 1e-9 && s.shares.iter().all(|x| *x >= LEAST - 1e-9), "{:?}", s.shares);
        }
    }

    #[test]
    fn closed_tabs_leave_and_one_alone_is_no_split() {
        let mut s = Split::new(1, 2);
        s.add(3, 2, true);
        assert!(s.settle(|t| t != 3));
        assert_eq!(s.tabs, [1, 2]);
        assert!(!s.add(1, 2, true));
        s.swap(1, 1);
        assert_eq!(s.tabs, [2, 1]);
        assert!(!s.settle(|t| t == 1));
    }
}
