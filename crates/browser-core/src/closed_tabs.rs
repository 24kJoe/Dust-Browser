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

    pub fn pop(&mut self) -> Option<String> {
        self.0.pop_back()
    }
}
