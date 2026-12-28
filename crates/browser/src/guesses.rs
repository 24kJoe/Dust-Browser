//! Asks the search engine what someone may be looking for, beside the program and one question at a time.

use crate::{events::{Distant, tell_from_afar}, store::test_store, web::{Place, Web}};
use browser_core::{address::{in_language, with_words}, words::Language, stores::DEFAULT_SEARCH, suggest};
use std::{sync::{Condvar, Mutex, Once, PoisonError}, time::Duration};

/// A question waits this long for the next letter, so a word typed quickly is asked about once.
const PAUSE: Duration = Duration::from_millis(110);
const LARGEST: usize = 64 * 1024;
const MOST: usize = 8;

pub struct Question {
    /// The language its ideas should be in, for engines that take one.
    pub language: Option<Language>,
    /// The start of the engine's address for searches, which says which engine it is.
    pub prefix: String,
    pub text: String,
    /// The window that is told about the answer.
    pub window: isize,
}

static WAITING: Mutex<Option<Question>> = Mutex::new(None);
static BELL: Condvar = Condvar::new();
static STARTED: Once = Once::new();

/// Where each engine answers, and how its question starts. All of them answer in the same form.
/// Brave Search refuses questions from programs like this one, so it is not asked.
fn place(prefix: &str) -> Option<(&'static str, &'static str)> {
    Some(match prefix {
        DEFAULT_SEARCH => ("www.google.com", "/complete/search?client=firefox&ie=utf-8&oe=utf-8&q="),
        "https://www.bing.com/search?q=" => ("www.bing.com", "/osjson.aspx?query="),
        "https://duckduckgo.com/?q=" => ("duckduckgo.com", "/ac/?type=list&q="),
        _ => return None,
    })
}

/// Whether this engine has ideas for us at all.
pub fn knows(prefix: &str) -> bool {
    place(prefix).is_some()
}

/// Only the newest question matters: it takes the place of one that was not asked yet.
pub fn ask(question: Question) {
    *WAITING.lock().unwrap_or_else(PoisonError::into_inner) = Some(question);
    BELL.notify_one();
    STARTED.call_once(|| {
        std::thread::spawn(work);
    });
}

fn work() {
    let mut web = None;
    loop {
        let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        while waiting.is_none() {
            waiting = BELL.wait(waiting).unwrap_or_else(PoisonError::into_inner);
        }
        loop {
            let (still, pause) = BELL.wait_timeout(waiting, PAUSE).unwrap_or_else(PoisonError::into_inner);
            waiting = still;
            if pause.timed_out() {
                break;
            }
        }
        let Some(question) = waiting.take() else { continue };
        drop(waiting);
        if web.is_none() {
            web = Web::new(3000).ok();
        }
        let answer = web.as_ref().and_then(|web| load(web, &question));
        // A connection that broke is opened anew for the next question. Without an answer the list stays as it was.
        let Some(answer) = answer else {
            web = None;
            continue;
        };
        let words = suggest::guesses(&answer, &question.text, MOST);
        tell_from_afar(question.window, Distant::Guessed { prefix: question.prefix, text: question.text, words });
    }
}

fn load(web: &Web, question: &Question) -> Option<Vec<u8>> {
    if crate::window::in_background() {
        // Automated tests ask nobody but themselves.
        let own = test_store()?;
        return web.get(&Place { host: "127.0.0.1", port: own.port()?, secure: false }, &with_words("/complete?q=", question.text.trim()), LARGEST).ok();
    }
    let (host, path) = place(&question.prefix)?;
    let path = question.language.map_or_else(|| path.to_owned(), |l| in_language(&format!("https://{host}{path}"), l)["https://".len() + host.len()..].to_owned());
    web.get(&Place { host, port: 443, secure: true }, &with_words(&path, question.text.trim()), LARGEST).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the internet, so it only runs when asked for: cargo test -- --ignored engines_answer
    #[test]
    #[ignore]
    fn engines_answer() {
        let web = Web::new(5000).unwrap();
        for prefix in [DEFAULT_SEARCH, "https://www.bing.com/search?q=", "https://duckduckgo.com/?q="] {
            for text in ["weath", "طقس"] {
                let question = Question { language: None, prefix: prefix.into(), text: text.into(), window: 0 };
                let words = suggest::guesses(&load(&web, &question).expect(prefix), text, MOST);
                assert!(words.len() > 2, "{prefix}: {words:?}");
            }
        }
    }
}
