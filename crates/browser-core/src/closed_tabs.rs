use std::{collections::VecDeque, time::SystemTime};

const LIMIT: usize = 25;

/// A page that was closed, what it was called, and when that was.
pub struct Closed {
    pub url: String,
    pub title: String,
    pub at: SystemTime,
}

#[derive(Default)]
pub struct ClosedTabs(VecDeque<Closed>);

impl ClosedTabs {
    pub fn push(&mut self, url: String, title: String) {
        if self.0.len() == LIMIT {
            self.0.pop_front();
        }
        self.0.push_back(Closed { url, title, at: SystemTime::now() });
    }

    /// The one closed last comes first.
    pub fn newest(&self) -> impl Iterator<Item = &Closed> {
        self.0.iter().rev()
    }

    /// Forgets one that was opened again.
    pub fn take(&mut self, url: &str) {
        if let Some(at) = self.0.iter().rposition(|c| c.url == url) {
            self.0.remove(at);
        }
    }

    pub fn pop(&mut self) -> Option<String> {
        self.0.pop_back().map(|c| c.url)
    }
}
