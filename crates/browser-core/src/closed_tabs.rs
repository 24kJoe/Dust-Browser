use std::collections::VecDeque;

const LIMIT: usize = 25;

#[derive(Default)]
pub struct ClosedTabs(VecDeque<String>);

impl ClosedTabs {
    pub fn push(&mut self, url: String) {
        if self.0.len() == LIMIT {
            self.0.pop_front();
        }
        self.0.push_back(url);
    }

    /// The one closed last comes first.
    pub fn newest(&self) -> impl Iterator<Item = &String> {
        self.0.iter().rev()
    }

    /// Forgets one that was opened again.
    pub fn take(&mut self, url: &str) {
        if let Some(at) = self.0.iter().rposition(|u| u == url) {
            self.0.remove(at);
        }
    }

    pub fn pop(&mut self) -> Option<String> {
        self.0.pop_back()
    }
}
