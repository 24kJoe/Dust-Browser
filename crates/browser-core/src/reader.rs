//! The readable part of a page. It comes from the page itself, so it is only ever treated as plain text.

use serde::{Deserialize, Serialize};

const BLOCKS: usize = 3000;
const LETTERS: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Article {
    pub title: String,
    #[serde(default)]
    pub byline: String,
    #[serde(default)]
    pub rtl: bool,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub kind: Kind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Heading,
    Text,
    Item,
    Quote,
    Code,
}

impl Article {
    /// Gives nothing for pages that are not mainly something to read.
    pub fn parse(json: &str) -> Option<Self> {
        let mut article: Self = serde_json::from_str(json).ok()?;
        let mut left = LETTERS;
        article.blocks.truncate(BLOCKS);
        article.blocks.retain(|b| {
            let fits = b.text.len() <= left;
            left = left.saturating_sub(b.text.len());
            fits && !b.text.trim().is_empty()
        });
        article.title = article.title.chars().take(300).collect();
        article.byline = article.byline.chars().take(200).collect();
        let long: Vec<usize> = article.blocks.iter().filter(|b| b.kind == Kind::Text).map(|b| b.text.chars().count()).filter(|n| *n >= 60).collect();
        (long.len() >= 3 && long.iter().sum::<usize>() >= 600).then_some(article)
    }
}
