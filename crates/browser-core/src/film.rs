//! What a player of films must not get to see: the places in YouTube's answers where the advertisements are.
//! They change now and then, so they are read from the public filter lists. Only the names of places are taken from there, never a program.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Film {
    /// Places in any answer, such as "playerResponse.adSlots".
    pub cut: BTreeSet<String>,
    /// The same, starting with the name of something that the page itself has.
    pub own: BTreeSet<String>,
}

const SITES: [&str; 3] = ["youtube.com", "youtube-nocookie.com", "youtubekids.com"];
const PARTS: [&str; 3] = ["adPlacements", "adSlots", "playerAds"];
const MOST: usize = 120;

impl Default for Film {
    /// Good enough until the lists have arrived.
    fn default() -> Self {
        let mut cut: BTreeSet<String> = PARTS.iter().flat_map(|p| [p.to_string(), format!("playerResponse.{p}"), format!("[].playerResponse.{p}")]).collect();
        cut.extend(["entries.[-].command.reelWatchEndpoint.adClientParams.isAd", "reelWatchSequenceResponse.entries.[-].command.reelWatchEndpoint.adClientParams.isAd"].map(str::to_owned));
        Self { cut, own: PARTS.iter().flat_map(|p| [format!("ytInitialPlayerResponse.{p}"), format!("playerResponse.{p}")]).collect() }
    }
}

impl Film {
    pub fn read(lists: &[String]) -> Self {
        let mut film = Self::default();
        for line in lists.iter().flat_map(|l| l.lines()) {
            let Some((sites, rule)) = line.split_once("##+js(") else { continue };
            let Some(rule) = rule.strip_suffix(')').filter(|_| !line.starts_with('!') && sites.split(',').any(is_film_site)) else { continue };
            let args: Vec<&str> = rule.split(", ").map(str::trim).collect();
            match args[..] {
                ["set" | "set-constant", place, "undefined"] => film.add_own(place),
                ["json-prune" | "json-prune-fetch-response" | "json-prune-xhr-response", places] => places.split_whitespace().for_each(|p| film.add(p)),
                // With a condition that Dust does not know, it is left out.
                ["json-prune-fetch-response" | "json-prune-xhr-response", places, "" | ",", ..] => places.split_whitespace().for_each(|p| film.add(p)),
                ["trusted-rpfr" | "trusted-replace-fetch-response" | "trusted-replace-xhr-response", from, "'\"no_ads\"'", ..] => {
                    if let Some(name) = from.strip_prefix("'\"").and_then(|n| n.strip_suffix("\"'")).filter(|n| !n.contains('.')) {
                        film.add(name);
                        film.add(&format!("playerResponse.{name}"));
                    }
                }
                _ => {}
            }
        }
        film
    }

    fn add(&mut self, place: &str) {
        if self.cut.len() < MOST && is_place(place) {
            self.cut.insert(place.to_owned());
        }
    }

    fn add_own(&mut self, place: &str) {
        // Only what has a name of its own and something in it. Anything shorter would take away a whole part of the page.
        if self.own.len() < MOST && is_place(place) && place.contains('.') && !place.starts_with(['[', '{', '*']) {
            self.own.insert(place.to_owned());
        }
    }
}

pub(crate) fn is_film_site(site: &str) -> bool {
    SITES.iter().any(|s| site.strip_suffix(s).is_some_and(|rest| rest.is_empty() || rest.ends_with('.') && !rest.starts_with('~')))
}

fn is_place(place: &str) -> bool {
    place.len() < 200 && !place.contains("__proto__") && place.split('.').all(|part| matches!(part, "[]" | "[-]" | "{}" | "*") || !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '-')))
}
