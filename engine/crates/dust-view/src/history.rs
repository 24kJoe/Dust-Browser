//! The pages a view has been on.

use std::rc::Rc;

use dust_net::Url;

#[derive(Clone, Debug)]
pub struct Entry {
    pub url: Url,
    pub scroll: (f32, f32),
    /// The page itself, when it was handed over and not loaded.
    pub html: Option<Rc<str>>,
    /// Which loaded page it is a place in. Between two of the same, nothing has to be loaded.
    pub page: u64,
    /// What a script wants to know when someone comes back here.
    pub state: Option<Rc<str>>,
}

/// Scripts can add places without end; the oldest are forgotten.
const MAX_ENTRIES: usize = 200;

/// What a page that arrives does to the history.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    New,
    Replace,
    Go(usize),
}

#[derive(Default, Debug)]
pub struct History {
    entries: Vec<Entry>,
    current: usize,
}

impl History {
    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.current)
    }

    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    pub fn back(&self) -> Option<usize> {
        self.current.checked_sub(1)
    }

    pub fn forward(&self) -> Option<usize> {
        Some(self.current + 1).filter(|&i| i < self.entries.len())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Where it is a number of steps from here.
    pub fn step(&self, by: i32) -> Option<usize> {
        self.current.checked_add_signed(by as isize).filter(|&i| i < self.entries.len())
    }

    /// A page was loaded anew; all places in it are places in the new one.
    pub fn renew(&mut self, old: u64, new: u64) {
        self.entries.iter_mut().filter(|e| e.page == old).for_each(|e| e.page = new);
    }

    pub fn save_scroll(&mut self, scroll: (f32, f32)) {
        if let Some(entry) = self.entries.get_mut(self.current) {
            entry.scroll = scroll;
        }
    }

    pub fn commit(&mut self, kind: Kind, entry: Entry) {
        match kind {
            Kind::Go(index) if index < self.entries.len() => {
                self.current = index;
                self.entries[index] = entry;
            }
            Kind::Replace if !self.entries.is_empty() => self.entries[self.current] = entry,
            _ => {
                self.entries.truncate(self.current + 1);
                self.entries.push(entry);
                if self.entries.len() > MAX_ENTRIES {
                    self.entries.remove(0);
                }
                self.current = self.entries.len() - 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(url: &str) -> Entry {
        Entry { url: Url::parse(url).unwrap(), scroll: (0.0, 0.0), html: None, page: 0, state: None }
    }

    #[test]
    fn going_back_and_elsewhere_forgets_what_lay_ahead() {
        let mut h = History::default();
        assert!(h.back().is_none() && h.forward().is_none() && h.current().is_none());
        for url in ["http://a/", "http://b/", "http://c/"] {
            h.commit(Kind::New, entry(url));
        }
        h.save_scroll((0.0, 50.0));
        let back = h.back().unwrap();
        h.commit(Kind::Go(back), entry("http://b/"));
        assert_eq!(h.forward(), Some(2));
        assert_eq!(h.get(2).unwrap().scroll, (0.0, 50.0));
        h.commit(Kind::Replace, entry("http://b2/"));
        assert_eq!((h.back(), h.forward()), (Some(0), Some(2)));
        h.commit(Kind::New, entry("http://d/"));
        assert_eq!((h.back(), h.forward()), (Some(1), None));
        assert_eq!(h.get(1).unwrap().url.to_string(), "http://b2/");
    }
}
