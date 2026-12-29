//! The conversations with the assistant from before. They stay on this computer, and the program seals them before they are written.
//! Of a page only its name and address are kept, never its text.

use crate::look::short;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use crate::assistant::{Turn, Who};

/// The oldest ones make room for new ones.
const MOST: usize = 200;
/// Questions and answers of one conversation.
const MOST_LINES: usize = 400;

/// A page that went along with a question, without its text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub title: String,
    pub words: usize,
    /// Whether the end was left out.
    pub cut: bool,
    /// Whether it had gone along before.
    pub known: bool,
    /// Whether a picture of it went along.
    pub seen: bool,
}

/// One question or one answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// Whether the person said it.
    pub mine: bool,
    pub text: String,
    #[serde(default)]
    pub page: Option<Note>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub id: u64,
    /// When something was last said, in seconds since 1970.
    pub at: u64,
    pub who: Who,
    pub lines: Vec<Line>,
}

impl Talk {
    /// The first question, as the name of the conversation.
    pub fn title(&self) -> String {
        short(self.lines.first().map_or("", |l| l.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("")), 100)
    }

    /// The first page that went along.
    pub fn page(&self) -> Option<&str> {
        self.lines.iter().find_map(|l| l.page.as_ref()).map(|p| p.title.as_str()).filter(|t| !t.is_empty())
    }

    /// What was said, to go on from there. The page goes along anew when the person wants it to.
    pub fn turns(&self) -> Vec<Turn> {
        self.lines.iter().map(|l| if l.mine { Turn::Asked { text: l.text.clone(), page: None } } else { Turn::Answered(l.text.clone()) }).collect()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Talks {
    /// The newest first.
    list: Vec<Talk>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Talks {
    /// Reads what `to_text` gave. Nothing for a text that isn't from there.
    pub fn from_text(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn all(&self) -> &[Talk] {
        &self.list
    }

    pub fn get(&self, id: u64) -> Option<&Talk> {
        self.list.iter().find(|t| t.id == id)
    }

    /// Adds a question and its answer to this conversation, or begins one with them. Gives its number.
    pub fn say(&mut self, id: Option<u64>, who: Who, question: Line, answer: Line) -> u64 {
        let mut talk = match id.and_then(|id| self.list.iter().position(|t| t.id == id)) {
            Some(at) => self.list.remove(at),
            None => Talk { id: self.list.iter().map(|t| t.id).max().unwrap_or(0) + 1, at: 0, who, lines: Vec::new() },
        };
        (talk.at, talk.who) = (now(), who);
        talk.lines.extend([question, answer]);
        // Always whole pairs, so that it goes on beginning with a question.
        let over = talk.lines.len().saturating_sub(MOST_LINES);
        talk.lines.drain(..over + over % 2);
        let id = talk.id;
        self.list.insert(0, talk);
        self.list.truncate(MOST);
        id
    }

    /// Forgets those in which something was said since then, as the history of pages does. Nothing is left with 0.
    pub fn clear_since(&mut self, since: u64) {
        self.list.retain(|t| t.at < since);
    }

    /// False if there is none with this number.
    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.list.len();
        self.list.retain(|t| t.id != id);
        self.list.len() < before
    }
}
