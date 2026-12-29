//! What a site says in its title: "(2) Instagram" means that two messages wait. Sites that count on a push service
//! have no other way to say it here.

use crate::Url;

/// A title that blinks between the number and other words is not read as all read.
const BLINK_MS: u64 = 5_000;

/// The number a title begins with, as in "(3) Chats" or "(99+) Home".
pub fn waiting(title: &str) -> Option<u32> {
    let title = title.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2068}' | '\u{2069}'));
    let (number, rest) = title.strip_prefix('(')?.split_once(')')?;
    let number = number.strip_suffix('+').unwrap_or(number);
    // Without a space it is more likely a part of a word.
    (number.len() <= 4 && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && (rest.is_empty() || rest.starts_with(char::is_whitespace)))
        .then(|| number.parse().ok()).flatten().filter(|n| *n > 0)
}

/// What the person knows already about one tab.
#[derive(Debug, Default, Clone)]
pub struct News {
    known: u32,
    without: Option<u64>,
}

impl News {
    /// Hears a title, and gives the number when there is something new to tell.
    pub fn hear(&mut self, title: &str, looked_at: bool, now_ms: u64) -> Option<u32> {
        let Some(number) = waiting(title) else {
            self.without.get_or_insert(now_ms);
            return None;
        };
        if self.without.take().is_some_and(|since| now_ms.saturating_sub(since) > BLINK_MS) {
            self.known = 0;
        }
        let new = number > self.known;
        self.known = number;
        (new && !looked_at).then_some(number)
    }
}

const SITES: [&str; 18] = ["instagram.com", "facebook.com", "messenger.com", "web.whatsapp.com", "web.telegram.org", "x.com", "twitter.com", "linkedin.com", "discord.com", "app.slack.com",
    "teams.microsoft.com", "teams.live.com", "mail.google.com", "chat.google.com", "outlook.live.com", "outlook.office.com", "threads.com", "tiktok.com"];

/// Places that only somebody who is signed in gets to.
const INBOXES: [(&str, &str); 12] = [("instagram.com", "/direct/"), ("facebook.com", "/messages"), ("messenger.com", "/t/"), ("messenger.com", "/e2ee/"), ("x.com", "/messages"), ("x.com", "/i/chat"),
    ("linkedin.com", "/messaging"), ("discord.com", "/channels/"), ("app.slack.com", "/client/"), ("mail.google.com", "/mail/"), ("chat.google.com", "/"), ("tiktok.com", "/messages")];

fn is_on(url: &Url, site: &str) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(|h| h == site || h.strip_suffix(site).is_some_and(|h| h.ends_with('.')))
}

/// Whether people write to each other on this site.
pub fn is_for_messages(url: &Url) -> bool {
    SITES.iter().any(|s| is_on(url, s))
}

/// Whether somebody who is signed in there would want to hear of messages: they are in the inbox, or something waits.
pub fn is_worth_asking(url: &Url, title: &str) -> bool {
    is_for_messages(url) && (waiting(title).is_some() || INBOXES.iter().any(|(site, path)| is_on(url, site) && url.path().starts_with(path)))
}
